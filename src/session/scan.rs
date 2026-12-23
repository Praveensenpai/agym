//! Lazy transcript discovery and metadata extraction for the Session Explorer.

use super::{account_from_path, clean_user_text, sanitize_summary, SessionInfo};
use chrono::{DateTime, Local};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// One deduplicated transcript entry discovered without reading its contents.
struct TranscriptEntry {
    cid: String,
    path: PathBuf,
    timestamp: u64,
    size_bytes: u64,
    account: String,
}

/// Prompt metadata extracted from one transcript file.
struct ParsedTranscript {
    line_count: usize,
    summary: String,
    full_prompt: String,
}

/// Sorted metadata index supporting lazy page parsing.
pub struct SessionIndex {
    entries: Vec<TranscriptEntry>,
}

impl SessionIndex {
    /// Returns the number of unique conversations discovered.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Parses `count` entries starting at `start`, returning `(entries_loaded, sessions)`.
    pub fn load_range(&self, start: usize, count: usize) -> (usize, Vec<SessionInfo>) {
        if count == 0 || start >= self.entries.len() {
            return (0, Vec::new());
        }
        let end = start.saturating_add(count).min(self.entries.len());
        let slice = &self.entries[start..end];
        (slice.len(), parse_entries(slice))
    }
}

/// Discovers all transcripts and returns a metadata-only sorted index.
pub fn discover_sessions() -> SessionIndex {
    discover_from_roots(transcript_roots())
}

/// Builds a metadata index from the supplied brain roots (testable helper).
pub(super) fn discover_from_roots(roots: Vec<PathBuf>) -> SessionIndex {
    let mut by_cid = HashMap::new();
    for root in roots {
        collect_root_entries(&root, &mut by_cid);
    }
    let mut entries: Vec<TranscriptEntry> = by_cid.into_values().collect();
    entries.sort_by(|a, b| {
        b.timestamp
            .cmp(&a.timestamp)
            .then_with(|| a.cid.cmp(&b.cid))
    });
    SessionIndex { entries }
}

/// Builds the list of brain roots across default and named profile directories.
fn transcript_roots() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let mut roots = vec![
        home.join(".gemini/antigravity-cli/brain"),
        home.join(".antigravity-agent/brain"),
    ];

    let profiles_dir = home.join(".gemini-profiles");
    if let Ok(entries) = fs::read_dir(&profiles_dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                roots.push(path.join("antigravity-cli/brain"));
                roots.push(path.join("gemini/antigravity-cli/brain"));
            }
        }
    }
    roots
}

/// Collects the standard `<brain>/<cid>/.system_generated/logs/transcript.jsonl` entries.
fn collect_root_entries(root: &Path, by_cid: &mut HashMap<String, TranscriptEntry>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !is_dir {
            continue;
        }
        let path = entry.path().join(".system_generated/logs/transcript.jsonl");
        let Ok(meta) = path.metadata() else {
            continue;
        };
        insert_entry(path, &meta, by_cid);
    }
}

/// Keeps the newest discovery record for each conversation ID.
fn insert_entry(path: PathBuf, meta: &fs::Metadata, by_cid: &mut HashMap<String, TranscriptEntry>) {
    let cid = extract_cid(&path);
    if cid == "unknown" || cid == "scratch" {
        return;
    }
    let timestamp = modified_timestamp(meta);
    let should_insert = by_cid
        .get(&cid)
        .is_none_or(|existing| timestamp > existing.timestamp);
    if !should_insert {
        return;
    }
    let account = account_from_path(&path);
    by_cid.insert(
        cid.clone(),
        TranscriptEntry {
            cid,
            path,
            timestamp,
            size_bytes: meta.len(),
            account,
        },
    );
}

/// Extracts the modification timestamp in seconds, defaulting to zero on errors.
fn modified_timestamp(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// Parses a range of transcript entries using up to eight background workers.
fn parse_entries(entries: &[TranscriptEntry]) -> Vec<SessionInfo> {
    let workers = worker_count(entries.len());
    if workers <= 1 {
        return parse_entry_batch(entries);
    }
    let chunk_size = entries.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = entries
            .chunks(chunk_size)
            .map(|batch| scope.spawn(move || parse_entry_batch(batch)))
            .collect();
        let mut sessions = Vec::new();
        for handle in handles {
            if let Ok(mut batch) = handle.join() {
                sessions.append(&mut batch);
            }
        }
        sessions
    })
}

/// Chooses a bounded worker count for the available CPU cores and workload.
fn worker_count(item_count: usize) -> usize {
    if item_count <= 1 {
        return 1;
    }
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(8)
        .min(item_count)
}

/// Parses one batch of transcript entries in order.
fn parse_entry_batch(batch: &[TranscriptEntry]) -> Vec<SessionInfo> {
    batch.iter().filter_map(parse_entry).collect()
}

/// Builds a `SessionInfo` for one discovered entry.
fn parse_entry(entry: &TranscriptEntry) -> Option<SessionInfo> {
    let parsed = parse_transcript(&entry.path)?;
    let short_cid = entry.cid.get(..8).unwrap_or(&entry.cid).to_string();
    Some(SessionInfo {
        cid: entry.cid.clone(),
        short_cid,
        datetime: format_datetime(entry.timestamp),
        timestamp: entry.timestamp,
        size_bytes: entry.size_bytes,
        line_count: parsed.line_count,
        summary: parsed.summary,
        full_prompt: parsed.full_prompt,
        account: entry.account.clone(),
    })
}

/// Streams one transcript file, counting lines and extracting the first prompt.
fn parse_transcript(path: &Path) -> Option<ParsedTranscript> {
    let file = fs::File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut line_count = 0;
    let mut raw_prompt = None;
    for line in reader.lines() {
        let Ok(line) = line else {
            return None;
        };
        line_count += 1;
        if raw_prompt.is_none() && is_prompt_line(&line) {
            raw_prompt = extract_prompt_from_line(&line);
        }
    }
    Some(build_parsed(line_count, raw_prompt))
}

/// Parses transcript JSONL content already held in memory (used by unit tests).
#[cfg(test)]
fn parse_transcript_content(content: &str) -> ParsedTranscript {
    let mut line_count = 0;
    let mut raw_prompt = None;
    for line in content.lines() {
        line_count += 1;
        if raw_prompt.is_none() && is_prompt_line(line) {
            raw_prompt = extract_prompt_from_line(line);
        }
    }
    build_parsed(line_count, raw_prompt)
}

/// Returns whether a JSONL line may contain a user prompt.
fn is_prompt_line(line: &str) -> bool {
    line.contains("\"USER_INPUT\"") || line.contains("\"type\":\"USER_INPUT\"")
}

/// Builds parsed metadata from line count and optional raw prompt.
fn build_parsed(line_count: usize, raw_prompt: Option<String>) -> ParsedTranscript {
    let raw_prompt = raw_prompt.unwrap_or_else(|| "New Conversation".to_string());
    let full_prompt = clean_user_text(&raw_prompt);
    ParsedTranscript {
        line_count,
        summary: sanitize_summary(&raw_prompt),
        full_prompt: if full_prompt.is_empty() {
            "New Conversation".to_string()
        } else {
            full_prompt
        },
    }
}

/// Parses a candidate JSONL line and returns its prompt content when meaningful.
fn extract_prompt_from_line(line: &str) -> Option<String> {
    let json: Value = serde_json::from_str(line).ok()?;
    let text = json.get("content").and_then(Value::as_str)?;
    if sanitize_summary(text) == "New Conversation" {
        None
    } else {
        Some(text.to_string())
    }
}

/// Formats a Unix timestamp as a local `YYYY-MM-DD HH:MM` string.
fn format_datetime(modified_ts: u64) -> String {
    DateTime::from_timestamp(modified_ts as i64, 0)
        .map(|t| t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "Unknown".to_string())
}

/// Returns whether `name` matches canonical `8-4-4-4-12` UUID formatting.
fn is_uuid(name: &str) -> bool {
    if name.len() != 36 {
        return false;
    }
    name.bytes().enumerate().all(|(i, b)| match i {
        8 | 13 | 18 | 23 => b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}

/// Extracts the 36-character conversation UUID from a transcript path.
fn extract_cid(path: &Path) -> String {
    path.ancestors()
        .find_map(|ancestor| {
            let name = ancestor.file_name()?.to_str()?;
            is_uuid(name).then(|| name.to_string())
        })
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_transcript(root: &Path, cid: &str, prompt: &str) -> PathBuf {
        let logs = root.join(cid).join(".system_generated/logs");
        fs::create_dir_all(&logs).unwrap();
        let path = logs.join("transcript.jsonl");
        let line = format!("{{\"type\":\"USER_INPUT\",\"content\":\"{prompt}\"}}\n");
        fs::write(&path, line).unwrap();
        path
    }

    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("agym_scan_{tag}_{}", std::process::id()))
    }

    #[test]
    fn test_parse_transcript_content_uses_first_meaningful_prompt() {
        let content = concat!(
            "{\"type\":\"USER_INPUT\",\"content\":\"<USER_REQUEST>\\nFirst prompt\\n</USER_REQUEST>\"}\n",
            "{\"type\":\"PLANNER_RESPONSE\",\"content\":\"ignored\"}\n",
            "{\"type\":\"USER_INPUT\",\"content\":\"Second prompt\"}\n",
        );
        let parsed = parse_transcript_content(content);
        assert_eq!(parsed.line_count, 3);
        assert_eq!(parsed.summary, "First prompt");
        assert_eq!(parsed.full_prompt, "First prompt");
    }

    #[test]
    fn test_parse_transcript_content_defaults_to_new_conversation() {
        let parsed = parse_transcript_content("{\"type\":\"PLANNER_RESPONSE\"}\n");
        assert_eq!(parsed.line_count, 1);
        assert_eq!(parsed.summary, "New Conversation");
        assert_eq!(parsed.full_prompt, "New Conversation");
    }

    #[test]
    fn test_extract_cid_from_transcript_path() {
        let path = Path::new(
            "/home/user/.gemini-profiles/gtandel285/antigravity-cli/brain/4e83d68b-7901-4753-ad37-34ff215a3297/.system_generated/logs/transcript.jsonl",
        );
        assert_eq!(extract_cid(path), "4e83d68b-7901-4753-ad37-34ff215a3297");

        let bogus = Path::new(
            "/home/user/.gemini/brain/not-a-uuid-at-all-just-36-chars-long/.system_generated/logs/transcript.jsonl",
        );
        assert_eq!(extract_cid(bogus), "unknown");
    }

    #[test]
    fn test_collect_root_entries_standard_layout() {
        let root = temp_root("layout");
        let _ = fs::remove_dir_all(&root);
        let cid = "4e83d68b-7901-4753-ad37-34ff215a3297";
        write_transcript(&root, cid, "Hello");

        let mut entries = HashMap::new();
        collect_root_entries(&root, &mut entries);
        assert_eq!(entries.len(), 1);
        let entry = entries.values().next().unwrap();
        assert!(entry.path.ends_with("transcript.jsonl"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_discover_dedupes_by_cid_and_loads_pages_lazily() {
        let root_a = temp_root("dedupe_a");
        let root_b = temp_root("dedupe_b");
        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
        let cid_one = "4e83d68b-7901-4753-ad37-34ff215a3297";
        let cid_two = "6f94e79c-8a12-4864-be48-450326b43a08";
        let first = write_transcript(&root_a, cid_one, "First prompt");
        let second = write_transcript(&root_a, cid_two, "Second prompt");
        let dup_logs = root_b.join(cid_one).join(".system_generated/logs");
        fs::create_dir_all(&dup_logs).unwrap();
        fs::hard_link(&first, dup_logs.join("transcript.jsonl")).unwrap();
        let _ = second;

        let index = discover_from_roots(vec![root_a.clone(), root_b.clone()]);
        assert_eq!(index.len(), 2);
        let (loaded, page) = index.load_range(0, 1);
        assert_eq!(loaded, 1);
        assert_eq!(page.len(), 1);
        let (loaded, page) = index.load_range(1, 1);
        assert_eq!(loaded, 1);
        assert_eq!(page.len(), 1);
        assert!(page[0].summary == "First prompt" || page[0].summary == "Second prompt");

        let (loaded, page) = index.load_range(5, 10);
        assert_eq!(loaded, 0);
        assert!(page.is_empty());
        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }
}
