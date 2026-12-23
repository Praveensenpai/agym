//! Background task coordination for lazy session loading and refresh.

use crate::session::{PageRequest, PageResult, SessionStore};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    Initial,
    Refresh,
    Page,
    All,
}

/// State change produced by polling one background load result.
pub enum LoadUpdate {
    None,
    StoreReplaced { refresh: bool },
    PageAppended,
}

enum LoadEvent {
    Store(SessionStore),
    Page(PageResult),
}

/// Manages at most one background loading task for the Sessions view.
pub struct SessionLoader {
    rx: Option<Receiver<LoadEvent>>,
    phase: Phase,
    want_all: bool,
}

impl SessionLoader {
    /// Starts the initial discovery plus first-page background load.
    pub fn new() -> Self {
        let mut loader = Self {
            rx: None,
            phase: Phase::Idle,
            want_all: false,
        };
        loader.start_store_load(Phase::Initial, crate::session::store::SESSION_PAGE_SIZE);
        loader
    }

    /// Whether the initial scan is still running.
    pub fn is_initial(&self) -> bool {
        self.phase == Phase::Initial
    }

    /// Whether a stale store is being refreshed in the background.
    pub fn is_refreshing(&self) -> bool {
        self.phase == Phase::Refresh
    }

    /// Whether one additional 50-item page is loading.
    pub fn is_loading_page(&self) -> bool {
        self.phase == Phase::Page
    }

    /// Whether the full index is being loaded for search.
    pub fn is_loading_all(&self) -> bool {
        self.phase == Phase::All || self.want_all
    }

    /// Starts a silent refresh when the cached store is stale, preserving loaded depth
    /// (or loading the full index when a search filter is active).
    pub fn refresh_if_stale(&mut self, store: &Option<SessionStore>, load_all: bool) {
        if self.phase != Phase::Idle {
            return;
        }
        let Some(current) = store else {
            return;
        };
        if current.is_stale() {
            let target = if load_all {
                usize::MAX
            } else {
                current.loaded_entry_count()
            };
            self.start_store_load(Phase::Refresh, target);
        }
    }

    /// Loads the next 50 sessions when the user scrolls below loaded rows.
    /// Returns `true` if a new background page load was started.
    pub fn request_next_page(&mut self, store: &Option<SessionStore>) -> bool {
        if self.phase != Phase::Idle {
            return false;
        }
        let Some(request) = store.as_ref().and_then(SessionStore::next_page_request) else {
            return false;
        };
        self.start_page_load(Phase::Page, request);
        true
    }

    /// Clears any queued full-index search load (e.g. when the user cancels search).
    pub fn cancel_waiting_all(&mut self) {
        self.want_all = false;
    }

    /// Loads all remaining sessions for search, queueing after active work.
    pub fn request_load_all(&mut self, store: &Option<SessionStore>) {
        if self.phase == Phase::All {
            return;
        }
        if self.phase != Phase::Idle {
            self.want_all = true;
            return;
        }
        let Some(current) = store.as_ref() else {
            self.want_all = true;
            self.start_store_load(Phase::Initial, crate::session::store::SESSION_PAGE_SIZE);
            return;
        };
        if let Some(request) = current.load_all_request() {
            self.start_page_load(Phase::All, request);
        }
    }

    /// Polls the active background task and applies its result to `store`.
    pub fn poll(&mut self, store: &mut Option<SessionStore>) -> LoadUpdate {
        let Some(rx) = self.rx.as_ref() else {
            return LoadUpdate::None;
        };
        match rx.try_recv() {
            Ok(event) => {
                let phase = self.phase;
                self.rx = None;
                self.phase = Phase::Idle;
                let update = apply_event(phase, event, store);
                self.continue_waiting_all(store);
                update
            }
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                self.phase = Phase::Idle;
                self.want_all = false;
                LoadUpdate::None
            }
            Err(TryRecvError::Empty) => LoadUpdate::None,
        }
    }

    /// Starts a background discovery plus initial load up to `limit` entries.
    fn start_store_load(&mut self, phase: Phase, limit: usize) {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.phase = phase;
        std::thread::spawn(move || {
            let _ = tx.send(LoadEvent::Store(SessionStore::load_with_limit(limit)));
        });
    }

    /// Starts a background parse of one page range.
    fn start_page_load(&mut self, phase: Phase, request: PageRequest) {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.phase = phase;
        std::thread::spawn(move || {
            let _ = tx.send(LoadEvent::Page(request.load()));
        });
    }

    /// Starts a queued full-index load once the active task finishes.
    fn continue_waiting_all(&mut self, store: &Option<SessionStore>) {
        if !self.want_all {
            return;
        }
        self.want_all = false;
        if let Some(request) = store.as_ref().and_then(SessionStore::load_all_request) {
            self.start_page_load(Phase::All, request);
        }
    }
}

/// Applies one background event to the store and reports the UI update kind.
fn apply_event(phase: Phase, event: LoadEvent, store: &mut Option<SessionStore>) -> LoadUpdate {
    match event {
        LoadEvent::Store(new_store) => {
            *store = Some(new_store);
            LoadUpdate::StoreReplaced {
                refresh: phase == Phase::Refresh,
            }
        }
        LoadEvent::Page(result) => {
            if let Some(current) = store.as_mut() {
                current.apply_page(result);
            }
            LoadUpdate::PageAppended
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle_loader() -> SessionLoader {
        SessionLoader {
            rx: None,
            phase: Phase::Idle,
            want_all: false,
        }
    }

    #[test]
    fn test_cancel_waiting_all_clears_queued_flag() {
        let mut loader = idle_loader();
        loader.phase = Phase::Initial;
        loader.request_load_all(&None);
        assert!(loader.is_loading_all());

        loader.cancel_waiting_all();
        assert!(!loader.is_loading_all());
    }

    #[test]
    fn test_request_next_page_returns_false_when_busy_or_empty() {
        let mut loader = idle_loader();
        assert!(!loader.request_next_page(&None));

        loader.phase = Phase::Refresh;
        assert!(!loader.request_next_page(&None));
    }
}
