//! Lazy transcript discovery and metadata extraction for the Session Explorer.

use super::search::{search_entries, MatchTier};
use super::{account_from_path, clean_user_text, sanitize_summary, SessionInfo};
use chrono::{DateTime, Local};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::time::UNIX_EPOCH;

/// One deduplicated transcript entry discovered without reading its contents.
pub(super) struct TranscriptEntry {
    pub(super) cid: String,
    pub(super) path: PathBuf,
    pub(super) extra_paths: Vec<PathBuf>,
    file_ids: Vec<(u64, u64)>,
    timestamp: u64,
    size_bytes: u64,
    account: String,
    has_db: bool,
}

impl TranscriptEntry {
    /// Iterates over the primary transcript path and any continuation segments.
    pub(super) fn all_paths(&self) -> impl Iterator<Item = &Path> {
        std::iter::once(self.path.as_path()).chain(self.extra_paths.iter().map(PathBuf::as_path))
    }

    #[cfg(test)]
    pub(super) fn for_test(cid: &str, path: PathBuf) -> Self {
        Self {
            cid: cid.to_string(),
            path,
            extra_paths: Vec::new(),
            file_ids: Vec::new(),
            timestamp: 0,
            size_bytes: 0,
            account: "default".to_string(),
            has_db: true,
        }
    }

    #[cfg(test)]
    pub(super) fn with_extra_paths(mut self, paths: Vec<PathBuf>) -> Self {
        self.extra_paths = paths;
        self
    }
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

    /// Searches all discovered transcript files for `query`.
    pub fn search_transcripts(
        &self,
        query: &str,
        cancel_gen: &AtomicU64,
        generation: u64,
    ) -> HashMap<String, MatchTier> {
        search_entries(&self.entries, query, cancel_gen, generation)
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

/// Builds the list of brain roots across named profile and default directories.
fn transcript_roots() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    transcript_roots_for(&home)
}

/// Builds brain roots for `home`, preferring named profiles over `~/.gemini`.
fn transcript_roots_for(home: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let profiles_dir = home.join(".gemini-profiles");
    let mut profile_paths: Vec<PathBuf> = fs::read_dir(&profiles_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    profile_paths.sort();

    for path in &profile_paths {
        roots.push(path.join("antigravity-cli/brain"));
        roots.push(path.join("gemini/antigravity-cli/brain"));
    }

    let gemini_dir = home.join(".gemini");
    if !points_to_profile(&gemini_dir, &profiles_dir) {
        roots.push(gemini_dir.join("antigravity-cli/brain"));
    }
    roots.push(home.join(".antigravity-agent/brain"));
    roots
}

/// Returns whether `gemini_dir` resolves to a directory inside `profiles_dir`.
fn points_to_profile(gemini_dir: &Path, profiles_dir: &Path) -> bool {
    let (Ok(gemini_real), Ok(profiles_real)) =
        (fs::canonicalize(gemini_dir), fs::canonicalize(profiles_dir))
    else {
        return false;
    };
    gemini_real != profiles_real && gemini_real.starts_with(&profiles_real)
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

/// Keeps the DB-owning profile as primary and retains distinct continuation segments.
fn insert_entry(path: PathBuf, meta: &fs::Metadata, by_cid: &mut HashMap<String, TranscriptEntry>) {
    let cid = extract_cid(&path);
    if cid == "unknown" || cid == "scratch" {
        return;
    }
    let file_id = (meta.dev(), meta.ino());
    let candidate = TranscriptEntry {
        account: account_from_path(&path),
        has_db: conversation_db_exists(&path, &cid),
        timestamp: modified_timestamp(meta),
        size_bytes: meta.len(),
        extra_paths: Vec::new(),
        file_ids: vec![file_id],
        cid,
        path,
    };
    let Some(existing) = by_cid.get_mut(&candidate.cid) else {
        by_cid.insert(candidate.cid.clone(), candidate);
        return;
    };
    merge_entry(existing, candidate, file_id);
}

/// Merges a duplicate-CID transcript without double-counting hardlinks or losing segments.
fn merge_entry(existing: &mut TranscriptEntry, candidate: TranscriptEntry, file_id: (u64, u64)) {
    let is_new_file = !existing.file_ids.contains(&file_id);
    let replace_primary = should_replace_entry(existing, &candidate);
    if is_new_file {
        existing.file_ids.push(file_id);
        existing.size_bytes = existing.size_bytes.saturating_add(candidate.size_bytes);
        existing.timestamp = existing.timestamp.max(candidate.timestamp);
    }
    if replace_primary {
        let old_path = std::mem::replace(&mut existing.path, candidate.path);
        existing.account = candidate.account;
        existing.has_db = candidate.has_db;
        if is_new_file {
            existing.extra_paths.push(old_path);
        }
    } else if is_new_file {
        existing.extra_paths.push(candidate.path);
    }
}

/// Returns whether `candidate` should replace `existing` for the same conversation ID.
fn should_replace_entry(existing: &TranscriptEntry, candidate: &TranscriptEntry) -> bool {
    let existing_named = existing.account != "default";
    let candidate_named = candidate.account != "default";
    (candidate.has_db, candidate.timestamp, candidate_named)
        > (existing.has_db, existing.timestamp, existing_named)
}

/// Returns whether `<app_data_dir>/conversations/<cid>.db` exists beside `transcript_path`.
fn conversation_db_exists(transcript_path: &Path, cid: &str) -> bool {
    let Some(brain_dir) = transcript_path
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "brain"))
    else {
        return false;
    };
    let Some(app_data_dir) = brain_dir.parent() else {
        return false;
    };
    app_data_dir
        .join("conversations")
        .join(format!("{cid}.db"))
        .is_file()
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
pub(super) fn worker_count(item_count: usize) -> usize {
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

/// Builds a `SessionInfo` for one discovered entry, summing distinct segment line counts.
fn parse_entry(entry: &TranscriptEntry) -> Option<SessionInfo> {
    let mut parsed = parse_transcript(&entry.path)?;
    for extra in &entry.extra_paths {
        let Some(other) = parse_transcript(extra) else {
            continue;
        };
        parsed.line_count = parsed.line_count.saturating_add(other.line_count);
        if parsed.summary == "New Conversation" && other.summary != "New Conversation" {
            parsed.summary = other.summary;
            parsed.full_prompt = other.full_prompt;
        }
    }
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

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;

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
