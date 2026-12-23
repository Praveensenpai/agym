//! Lazy session store with 50-item pages and a 30-second refresh TTL.

use super::scan::SessionIndex;
use super::SessionInfo;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Number of session transcripts parsed for each lazy page.
pub const SESSION_PAGE_SIZE: usize = 50;
/// How long a loaded session store stays fresh before a silent refresh.
pub const SESSION_CACHE_TTL: Duration = Duration::from_secs(30);

/// Holds the full metadata index plus only the pages parsed so far.
pub struct SessionStore {
    index: Arc<SessionIndex>,
    sessions: Vec<SessionInfo>,
    next_entry: usize,
    refreshed_at: Instant,
}

/// Background request to parse a contiguous range of discovered entries.
pub struct PageRequest {
    index: Arc<SessionIndex>,
    start: usize,
    count: usize,
}

/// Parsed sessions returned by a background page request.
pub struct PageResult {
    start: usize,
    entries_loaded: usize,
    sessions: Vec<SessionInfo>,
}

impl SessionStore {
    /// Discovers all transcript metadata and parses up to `min_entries` (at least one page).
    pub fn load_with_limit(min_entries: usize) -> Self {
        let index = Arc::new(super::scan::discover_sessions());
        let count = index.len().min(min_entries.max(SESSION_PAGE_SIZE));
        let (entries_loaded, sessions) = index.load_range(0, count);
        Self {
            index,
            sessions,
            next_entry: entries_loaded,
            refreshed_at: Instant::now(),
        }
    }

    /// Returns the number of discovered index entries already loaded into this store.
    pub fn loaded_entry_count(&self) -> usize {
        self.next_entry
    }

    /// Returns the sessions parsed so far, newest first.
    pub fn sessions(&self) -> &[SessionInfo] {
        &self.sessions
    }

    /// Returns whether the metadata index has entries not yet parsed.
    pub fn has_more(&self) -> bool {
        self.next_entry < self.index.len()
    }

    /// Returns whether the cached store has exceeded its refresh TTL.
    pub fn is_stale(&self) -> bool {
        self.refreshed_at.elapsed() > SESSION_CACHE_TTL
    }

    /// Builds a request for the next 50-session page.
    pub fn next_page_request(&self) -> Option<PageRequest> {
        self.make_request(SESSION_PAGE_SIZE)
    }

    /// Builds a request for all remaining entries, used by search.
    pub fn load_all_request(&self) -> Option<PageRequest> {
        self.make_request(usize::MAX)
    }

    /// Creates a page request when entries remain after `next_entry`.
    fn make_request(&self, max_count: usize) -> Option<PageRequest> {
        let remaining = self.index.len().saturating_sub(self.next_entry);
        if remaining == 0 {
            return None;
        }
        Some(PageRequest {
            index: Arc::clone(&self.index),
            start: self.next_entry,
            count: remaining.min(max_count),
        })
    }

    /// Appends a completed page, ignoring results from an outdated request.
    pub fn apply_page(&mut self, result: PageResult) {
        if result.start != self.next_entry {
            return;
        }
        self.next_entry = result.start.saturating_add(result.entries_loaded);
        self.sessions.extend(result.sessions);
        self.sessions.sort_by(|a, b| {
            b.timestamp
                .cmp(&a.timestamp)
                .then_with(|| a.cid.cmp(&b.cid))
        });
    }

    #[cfg(test)]
    fn from_index_for_test(index: SessionIndex) -> Self {
        let mut store = Self {
            index: Arc::new(index),
            sessions: Vec::new(),
            next_entry: 0,
            refreshed_at: Instant::now(),
        };
        if let Some(request) = store.next_page_request() {
            store.apply_page(request.load());
        }
        store
    }
}

impl PageRequest {
    /// Parses the requested entry range on the calling background worker.
    pub fn load(self) -> PageResult {
        let (entries_loaded, sessions) = self.index.load_range(self.start, self.count);
        PageResult {
            start: self.start,
            entries_loaded,
            sessions,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::scan::discover_from_roots;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn write_fake_transcript(root: &Path, cid: &str) {
        let logs = root.join(cid).join(".system_generated/logs");
        fs::create_dir_all(&logs).unwrap();
        let line = "{\"type\":\"USER_INPUT\",\"content\":\"Tiny prompt\"}\n";
        fs::write(logs.join("transcript.jsonl"), line).unwrap();
    }

    fn temp_index(count: usize) -> SessionIndex {
        let root: PathBuf = std::env::temp_dir().join(format!("agym_store_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for i in 0..count {
            let cid = format!("{:08x}-0000-0000-0000-000000000000", i);
            write_fake_transcript(&root, &cid);
        }
        discover_from_roots(vec![root])
    }

    #[test]
    fn test_lazy_store_loads_pages_and_marks_stale() {
        let index = temp_index(SESSION_PAGE_SIZE + 5);
        let mut store = SessionStore::from_index_for_test(index);
        assert_eq!(store.sessions().len(), SESSION_PAGE_SIZE);
        assert!(store.has_more());
        assert!(!store.is_stale());

        let request = store.next_page_request().expect("next page request");
        store.apply_page(request.load());
        assert_eq!(store.sessions().len(), SESSION_PAGE_SIZE + 5);
        assert!(!store.has_more());
        assert!(store.next_page_request().is_none());

        let stale_marker = Instant::now()
            .checked_sub(SESSION_CACHE_TTL + Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        store.refreshed_at = stale_marker;
        assert!(store.is_stale());

        let root: PathBuf = std::env::temp_dir().join(format!("agym_store_{}", std::process::id()));
        let _ = fs::remove_dir_all(root);
    }
}
