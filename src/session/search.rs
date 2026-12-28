//! Full-conversation transcript search, match relevance ranking, and session sort modes.

use super::scan::{worker_count, TranscriptEntry};
use super::SessionInfo;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

/// Priority tier for a session matching a search query (lower variant sorts first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchTier {
    /// Exact match on full `cid` or `short_cid`.
    CidExact,
    /// Prefix match on `cid` or `short_cid`.
    CidPrefix,
    /// Substring match on `cid` or `short_cid`.
    CidContains,
    /// Match on `account`, `summary`, or `full_prompt`.
    Metadata,
    /// Match inside a `USER_INPUT` message in the transcript file.
    UserMessage,
    /// Match inside assistant reply, thinking, or tool call/output in the transcript file.
    TranscriptBody,
}

/// Manual sort order for the Session Explorer table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionSortMode {
    /// Newest modification time first, ties broken by CID ascending.
    #[default]
    Date,
    /// Conversation ID ascending.
    Id,
    /// Owning profile name ascending, ties broken by newest first.
    Account,
    /// Largest transcript file first, ties broken by newest first.
    Size,
    /// Most transcript lines first, ties broken by newest first.
    Lines,
}

impl SessionSortMode {
    /// Cycles to the next sort order.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Date => Self::Id,
            Self::Id => Self::Account,
            Self::Account => Self::Size,
            Self::Size => Self::Lines,
            Self::Lines => Self::Date,
        }
    }

    /// Short display label for the header banner.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Date => "Date",
            Self::Id => "ID",
            Self::Account => "Account",
            Self::Size => "Size",
            Self::Lines => "Lines",
        }
    }

    /// Compares two sessions according to this sort order.
    #[must_use]
    pub fn compare(self, a: &SessionInfo, b: &SessionInfo) -> Ordering {
        match self {
            Self::Date => b
                .timestamp
                .cmp(&a.timestamp)
                .then_with(|| a.cid.cmp(&b.cid)),
            Self::Id => a.cid.cmp(&b.cid),
            Self::Account => a
                .account
                .cmp(&b.account)
                .then_with(|| b.timestamp.cmp(&a.timestamp))
                .then_with(|| a.cid.cmp(&b.cid)),
            Self::Size => b
                .size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| b.timestamp.cmp(&a.timestamp))
                .then_with(|| a.cid.cmp(&b.cid)),
            Self::Lines => b
                .line_count
                .cmp(&a.line_count)
                .then_with(|| b.timestamp.cmp(&a.timestamp))
                .then_with(|| a.cid.cmp(&b.cid)),
        }
    }
}

/// Scans transcript files in parallel for `query`, stopping early if `cancel_gen` changes.
pub(super) fn search_entries(
    entries: &[TranscriptEntry],
    query: &str,
    cancel_gen: &AtomicU64,
    generation: u64,
) -> HashMap<String, MatchTier> {
    let trimmed = query.trim();
    if trimmed.is_empty() || entries.is_empty() {
        return HashMap::new();
    }
    let needle_lower = trimmed.to_lowercase();
    let workers = worker_count(entries.len());
    if workers <= 1 {
        return search_batch(entries, &needle_lower, cancel_gen, generation);
    }
    let chunk_size = entries.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let handles: Vec<_> = entries
            .chunks(chunk_size)
            .map(|batch| {
                let needle = needle_lower.as_str();
                scope.spawn(move || search_batch(batch, needle, cancel_gen, generation))
            })
            .collect();
        let mut merged = HashMap::new();
        for handle in handles {
            if let Ok(part) = handle.join() {
                merge_hits(&mut merged, part);
            }
        }
        merged
    })
}

/// Inputs for merging metadata and full-conversation search hits.
pub struct RankInput<'a> {
    /// Trimmed or raw filter query string.
    pub query: &'a str,
    /// Indices already matched by metadata filtering.
    pub meta_indices: &'a [usize],
    /// Optional transcript-body hits keyed by conversation ID.
    pub body_hits: Option<&'a HashMap<String, MatchTier>>,
    /// Active sort order (used directly when unfiltered, or as tie-breaker).
    pub sort_mode: SessionSortMode,
}

/// Filters and ranks session indices by match tier (ID first) and `input.sort_mode`.
#[must_use]
pub fn rank_session_indices(sessions: &[SessionInfo], input: &RankInput<'_>) -> Vec<usize> {
    let trimmed = input.query.trim();
    if trimmed.is_empty() {
        let mut indices: Vec<usize> = (0..sessions.len()).collect();
        indices.sort_by(|&a, &b| input.sort_mode.compare(&sessions[a], &sessions[b]));
        return indices;
    }
    let needle_lower = trimmed.to_lowercase();
    let mut ranked = collect_ranked_matches(sessions, &needle_lower, input);
    ranked.sort_by(|&(ta, ia), &(tb, ib)| {
        ta.cmp(&tb)
            .then_with(|| input.sort_mode.compare(&sessions[ia], &sessions[ib]))
    });
    ranked.into_iter().map(|(_, idx)| idx).collect()
}

/// Combines pre-matched metadata indices with optional transcript-body hits.
fn collect_ranked_matches(
    sessions: &[SessionInfo],
    needle_lower: &str,
    input: &RankInput<'_>,
) -> Vec<(MatchTier, usize)> {
    let mut seen = vec![false; sessions.len()];
    let mut ranked = Vec::new();
    for &idx in input.meta_indices {
        let Some(session) = sessions.get(idx) else {
            continue;
        };
        seen[idx] = true;
        let meta = metadata_tier(session, needle_lower).unwrap_or(MatchTier::Metadata);
        let body = input
            .body_hits
            .and_then(|hits| hits.get(&session.cid).copied());
        ranked.push((best_tier(Some(meta), body).unwrap_or(meta), idx));
    }
    let Some(hits) = input.body_hits else {
        return ranked;
    };
    for (idx, session) in sessions.iter().enumerate() {
        if seen[idx] {
            continue;
        }
        if let Some(&tier) = hits.get(&session.cid) {
            ranked.push((tier, idx));
        }
    }
    ranked
}

/// Returns the best metadata match tier for `session`, if any.
fn metadata_tier(session: &SessionInfo, needle_lower: &str) -> Option<MatchTier> {
    let cid_tier = id_match_tier(&session.cid, needle_lower)
        .into_iter()
        .chain(id_match_tier(&session.short_cid, needle_lower))
        .min();
    if cid_tier.is_some() {
        return cid_tier;
    }
    let matches_meta = contains_ignore_case(&session.account, needle_lower)
        || contains_ignore_case(&session.summary, needle_lower)
        || contains_ignore_case(&session.full_prompt, needle_lower);
    matches_meta.then_some(MatchTier::Metadata)
}

/// Classifies an ID match as exact, prefix, or substring.
fn id_match_tier(id: &str, needle_lower: &str) -> Option<MatchTier> {
    let id_lower = id.to_lowercase();
    if id_lower == needle_lower {
        Some(MatchTier::CidExact)
    } else if id_lower.starts_with(needle_lower) {
        Some(MatchTier::CidPrefix)
    } else if id_lower.contains(needle_lower) {
        Some(MatchTier::CidContains)
    } else {
        None
    }
}

/// Returns the highest-priority (smallest) tier between two optional tiers.
fn best_tier(a: Option<MatchTier>, b: Option<MatchTier>) -> Option<MatchTier> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

/// Merges partial search results into `target`, preserving the best tier per CID.
fn merge_hits(target: &mut HashMap<String, MatchTier>, part: HashMap<String, MatchTier>) {
    for (cid, tier) in part {
        target
            .entry(cid)
            .and_modify(|existing| *existing = (*existing).min(tier))
            .or_insert(tier);
    }
}

/// Scans one worker batch of transcript entries, checking cancellation between files.
fn search_batch(
    batch: &[TranscriptEntry],
    needle_lower: &str,
    cancel_gen: &AtomicU64,
    generation: u64,
) -> HashMap<String, MatchTier> {
    let mut hits = HashMap::new();
    for entry in batch {
        if cancel_gen.load(AtomicOrdering::Relaxed) != generation {
            break;
        }
        if let Some(tier) = search_entry_paths(entry, needle_lower, cancel_gen, generation) {
            hits.insert(entry.cid.clone(), tier);
        }
    }
    hits
}

/// Scans every transcript segment belonging to `entry`, keeping the best match tier.
fn search_entry_paths(
    entry: &TranscriptEntry,
    needle_lower: &str,
    cancel_gen: &AtomicU64,
    generation: u64,
) -> Option<MatchTier> {
    let mut best = None;
    for path in entry.all_paths() {
        if cancel_gen.load(AtomicOrdering::Relaxed) != generation {
            return None;
        }
        let found = search_transcript_file(path, needle_lower, cancel_gen, generation);
        best = best_tier(best, found);
        if best == Some(MatchTier::UserMessage) {
            return best;
        }
    }
    best
}

/// Streams a single transcript JSONL file and returns its best conversation match tier.
fn search_transcript_file(
    path: &Path,
    needle_lower: &str,
    cancel_gen: &AtomicU64,
    generation: u64,
) -> Option<MatchTier> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let mut best: Option<MatchTier> = None;
    let mut idx = 0usize;
    loop {
        if idx.is_multiple_of(256) && cancel_gen.load(AtomicOrdering::Relaxed) != generation {
            return None;
        }
        line.clear();
        let Ok(bytes_read) = reader.read_line(&mut line) else {
            break;
        };
        if bytes_read == 0 {
            break;
        }
        idx += 1;
        if !contains_ignore_case(&line, needle_lower) {
            continue;
        }
        let Some(tier) = classify_json_line(&line, needle_lower) else {
            continue;
        };
        if tier == MatchTier::UserMessage {
            return Some(tier);
        }
        best = best_tier(best, Some(tier));
    }
    best
}

/// Parses a pre-matched JSONL line and verifies the query appears in conversation fields.
fn classify_json_line(line: &str, needle_lower: &str) -> Option<MatchTier> {
    let value: Value = serde_json::from_str(line).ok()?;
    let is_user = value.get("type").and_then(Value::as_str) == Some("USER_INPUT");
    if let Some(content) = value.get("content") {
        if value_contains_ignore_case(content, needle_lower) {
            return Some(if is_user {
                MatchTier::UserMessage
            } else {
                MatchTier::TranscriptBody
            });
        }
    }
    let matches_extra = value
        .get("thinking")
        .is_some_and(|v| value_contains_ignore_case(v, needle_lower))
        || value
            .get("tool_calls")
            .is_some_and(|v| value_contains_ignore_case(v, needle_lower));
    matches_extra.then_some(MatchTier::TranscriptBody)
}

/// Recursively checks string leaves inside a JSON value without matching object keys.
fn value_contains_ignore_case(value: &Value, needle_lower: &str) -> bool {
    match value {
        Value::String(s) => contains_ignore_case(s, needle_lower),
        Value::Array(items) => items
            .iter()
            .any(|item| value_contains_ignore_case(item, needle_lower)),
        Value::Object(map) => map
            .values()
            .any(|val| value_contains_ignore_case(val, needle_lower)),
        _ => false,
    }
}

/// Case-insensitive substring check that avoids allocation for ASCII queries.
pub(super) fn contains_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if needle_lower.is_ascii() {
        return contains_ascii_ignore_case(haystack.as_bytes(), needle_lower.as_bytes());
    }
    haystack.to_lowercase().contains(needle_lower)
}

/// Fast first-byte scan for ASCII case-insensitive substring search.
fn contains_ascii_ignore_case(hay: &[u8], needle_lower: &[u8]) -> bool {
    let Some(&first_lower) = needle_lower.first() else {
        return true;
    };
    if hay.len() < needle_lower.len() {
        return false;
    }
    let first_upper = first_lower.to_ascii_uppercase();
    let last_start = hay.len() - needle_lower.len();
    for i in 0..=last_start {
        let b = hay[i];
        if (b == first_lower || b == first_upper)
            && hay[i..i + needle_lower.len()].eq_ignore_ascii_case(needle_lower)
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
