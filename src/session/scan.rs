//! Parallel transcript discovery and metadata extraction for the Session Explorer.

use super::{account_from_path, clean_user_text, sanitize_summary, SessionInfo};
use chrono::{DateTime, Local};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Physical transcript group; hardlinked paths share one parsed result.
struct TranscriptGroup {
    paths: Vec<PathBuf>,
    modified_ts: u64,
    size_bytes: u64,
}

/// Prompt metadata extracted once per unique physical transcript.
struct ParsedTranscript {
    line_count: usize,
    summary: String,
    full_prompt: String,
}

/// Scans standard Antigravity CLI and profile brain directories for session transcripts.
pub fn scan_sessions() -> Vec<SessionInfo> {
    let groups = collect_transcript_groups();
    let parsed = parse_groups(&groups);
    let mut session_map = HashMap::new();
    for (group, parsed) in groups.iter().zip(parsed) {
        insert_group_sessions(group, parsed, &mut session_map);
    }

    let mut sessions: Vec<SessionInfo> = session_map.into_values().collect();
    sessions.sort_by_key(|s| std::cmp::Reverse(s.timestamp));
    sessions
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

/// Discovers transcripts and groups hardlinked duplicates by device and inode.
fn collect_transcript_groups() -> Vec<TranscriptGroup> {
    let mut groups: HashMap<(u64, u64), TranscriptGroup> = HashMap::new();
    for root in transcript_roots() {
        collect_root_transcripts(&root, &mut groups);
    }
    groups.into_values().collect()
}

/// Collects the standard `<brain>/<cid>/.system_generated/logs/transcript.jsonl` layout.
fn collect_root_transcripts(root: &Path, groups: &mut HashMap<(u64, u64), TranscriptGroup>) {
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
        insert_transcript(path, &meta, groups);
    }
}

/// Adds a transcript path to its physical inode group, creating the group if needed.
fn insert_transcript(
    path: PathBuf,
    meta: &Metadata,
    groups: &mut HashMap<(u64, u64), TranscriptGroup>,
) {
    let key = (meta.dev(), meta.ino());
    if let Some(group) = groups.get_mut(&key) {
        group.paths.push(path);
        return;
    }
    groups.insert(
        key,
        TranscriptGroup {
            paths: vec![path],
            modified_ts: modified_timestamp(meta),
            size_bytes: meta.len(),
        },
    );
}

/// Extracts the modification timestamp in seconds, defaulting to zero on errors.
fn modified_timestamp(meta: &Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// Parses each unique physical transcript using up to eight background workers.
fn parse_groups(groups: &[TranscriptGroup]) -> Vec<Option<ParsedTranscript>> {
    let workers = worker_count(groups.len());
    if workers <= 1 {
        return parse_batch(groups);
    }
    let chunk_size = groups.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = groups
            .chunks(chunk_size)
            .map(|batch| (batch.len(), scope.spawn(move || parse_batch(batch))))
            .collect();
        let mut parsed = Vec::with_capacity(groups.len());
        for (len, handle) in handles {
            match handle.join() {
                Ok(batch) => parsed.extend(batch),
                Err(_) => parsed.extend((0..len).map(|_| None)),
            }
        }
        parsed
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

/// Parses a batch of transcript groups in order.
fn parse_batch(batch: &[TranscriptGroup]) -> Vec<Option<ParsedTranscript>> {
    batch
        .iter()
        .map(|group| group.paths.first().and_then(|path| parse_transcript(path)))
        .collect()
}

/// Reads and parses one transcript file, returning `None` when unreadable.
fn parse_transcript(path: &Path) -> Option<ParsedTranscript> {
    let content = fs::read_to_string(path).ok()?;
    Some(parse_transcript_content(&content))
}

/// Extracts line count and first meaningful user prompt from transcript JSONL.
fn parse_transcript_content(content: &str) -> ParsedTranscript {
    let line_count = content.lines().count();
    let raw_prompt = find_raw_prompt(content);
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

/// Finds the first user prompt with meaningful text after cleaning.
fn find_raw_prompt(content: &str) -> String {
    content
        .lines()
        .filter(|line| line.contains("\"USER_INPUT\"") || line.contains("\"type\":\"USER_INPUT\""))
        .find_map(extract_prompt_from_line)
        .unwrap_or_else(|| "New Conversation".to_string())
}

/// Parses a candidate JSONL line and returns its cleaned-eligible prompt content.
fn extract_prompt_from_line(line: &str) -> Option<String> {
    let json: Value = serde_json::from_str(line).ok()?;
    let text = json.get("content").and_then(Value::as_str)?;
    if sanitize_summary(text) == "New Conversation" {
        None
    } else {
        Some(text.to_string())
    }
}

/// Creates sessions for every path in a hardlinked group and keeps the newest duplicate.
fn insert_group_sessions(
    group: &TranscriptGroup,
    parsed: Option<ParsedTranscript>,
    session_map: &mut HashMap<String, SessionInfo>,
) {
    let Some(parsed) = parsed else {
        return;
    };
    let datetime = format_datetime(group.modified_ts);
    for path in &group.paths {
        let Some(session) = build_session(path, group, &parsed, &datetime) else {
            continue;
        };
        let key = format!("{}/{}", session.account, session.cid);
        let is_newer = session_map
            .get(&key)
            .is_none_or(|existing| session.timestamp > existing.timestamp);
        if is_newer {
            session_map.insert(key, session);
        }
    }
}

/// Formats a Unix timestamp as a local `YYYY-MM-DD HH:MM` string.
fn format_datetime(modified_ts: u64) -> String {
    DateTime::from_timestamp(modified_ts as i64, 0)
        .map(|t| t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "Unknown".to_string())
}

/// Builds a session record for one transcript path within a physical group.
fn build_session(
    path: &Path,
    group: &TranscriptGroup,
    parsed: &ParsedTranscript,
    datetime: &str,
) -> Option<SessionInfo> {
    let cid = extract_cid(path);
    if cid == "unknown" || cid == "scratch" {
        return None;
    }
    let short_cid = cid.get(..8).unwrap_or(&cid).to_string();
    Some(SessionInfo {
        cid,
        short_cid,
        datetime: datetime.to_string(),
        timestamp: group.modified_ts,
        size_bytes: group.size_bytes,
        line_count: parsed.line_count,
        summary: parsed.summary.clone(),
        full_prompt: parsed.full_prompt.clone(),
        account: account_from_path(path),
    })
}

/// Extracts the 36-character conversation UUID from a transcript path.
fn extract_cid(path: &Path) -> String {
    path.ancestors()
        .find_map(|ancestor| {
            let name = ancestor.file_name()?.to_str()?;
            if name.len() == 36 && name.contains('-') {
                Some(name.to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn test_collect_root_transcripts_standard_layout() {
        let root = std::env::temp_dir().join(format!("agym_scan_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let logs = root.join("4e83d68b-7901-4753-ad37-34ff215a3297/.system_generated/logs");
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("transcript.jsonl"), b"{}\n").unwrap();

        let mut groups = HashMap::new();
        collect_root_transcripts(&root, &mut groups);
        assert_eq!(groups.len(), 1);
        let group = groups.values().next().unwrap();
        assert_eq!(group.paths.len(), 1);
        assert!(group.paths[0].ends_with("transcript.jsonl"));

        let _ = fs::remove_dir_all(&root);
    }
}
