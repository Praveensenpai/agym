//! Debounced background worker for full-conversation transcript searches.

use crate::session::{MatchTier, SearchResult, SessionStore};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Wait time after the last keystroke before starting a transcript scan.
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(180);

/// Coordinates cancellable background transcript searches for the Sessions view.
pub struct SessionSearchWorker {
    cancel_gen: Arc<AtomicU64>,
    rx: Option<Receiver<SearchResult>>,
    in_flight_query: Option<String>,
    pending_query: Option<String>,
    pending_at: Option<Instant>,
    completed_query: Option<String>,
    hits: HashMap<String, MatchTier>,
}

impl SessionSearchWorker {
    /// Creates an idle search worker with no cached results.
    pub fn new() -> Self {
        Self {
            cancel_gen: Arc::new(AtomicU64::new(0)),
            rx: None,
            in_flight_query: None,
            pending_query: None,
            pending_at: None,
            completed_query: None,
            hits: HashMap::new(),
        }
    }

    /// Schedules a debounced search after typing; clears state when `query` is empty.
    pub fn schedule(&mut self, query: &str) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            self.clear();
            return;
        }
        if self.completed_query.as_deref() == Some(trimmed)
            || self.in_flight_query.as_deref() == Some(trimmed)
        {
            self.pending_query = None;
            self.pending_at = None;
            return;
        }
        self.pending_query = Some(trimmed.to_string());
        self.pending_at = Some(Instant::now());
    }

    /// Starts a full-conversation search immediately when `query` is non-empty.
    pub fn trigger_now(&mut self, query: &str, store: &Option<SessionStore>) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            self.clear();
            return;
        }
        if self.completed_query.as_deref() == Some(trimmed)
            || self.in_flight_query.as_deref() == Some(trimmed)
        {
            self.pending_query = None;
            self.pending_at = None;
            return;
        }
        let Some(current) = store.as_ref() else {
            self.pending_query = Some(trimmed.to_string());
            self.pending_at = Some(Instant::now());
            return;
        };
        self.spawn_search(current, trimmed.to_string());
    }

    /// Cancels any active or queued search and clears cached hits.
    pub fn clear(&mut self) {
        self.cancel_gen.fetch_add(1, Ordering::Relaxed);
        self.rx = None;
        self.in_flight_query = None;
        self.pending_query = None;
        self.pending_at = None;
        self.completed_query = None;
        self.hits.clear();
    }

    /// Whether a transcript scan is currently running or waiting for debounce.
    pub fn is_searching(&self) -> bool {
        self.in_flight_query.is_some() || self.pending_query.is_some()
    }

    /// Returns whether `query` has not yet completed or started scanning.
    pub fn needs_query(&self, query: &str) -> bool {
        let trimmed = query.trim();
        !trimmed.is_empty()
            && self.completed_query.as_deref() != Some(trimmed)
            && self.in_flight_query.as_deref() != Some(trimmed)
    }

    /// Returns cached body-match hits when they belong to `query`.
    pub fn hits_for(&self, query: &str) -> Option<&HashMap<String, MatchTier>> {
        let trimmed = query.trim();
        if trimmed.is_empty() || self.completed_query.as_deref() != Some(trimmed) {
            return None;
        }
        Some(&self.hits)
    }

    /// Polls completed background searches and starts debounced queries when due.
    pub fn poll(&mut self, store: &Option<SessionStore>) {
        self.poll_receiver();
        self.start_pending_if_due(store);
    }

    /// Invalidates cached hits after a store refresh and restarts search for `query`.
    pub fn on_store_replaced(&mut self, query: &str, store: &Option<SessionStore>) {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return;
        }
        self.completed_query = None;
        self.hits.clear();
        self.trigger_now(trimmed, store);
    }

    /// Checks whether the active worker thread finished with the latest generation.
    fn poll_receiver(&mut self) {
        let Some(rx) = self.rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => {
                self.rx = None;
                self.in_flight_query = None;
                if result.generation == self.cancel_gen.load(Ordering::Relaxed) {
                    self.completed_query = Some(result.query);
                    self.hits = result.hits;
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.rx = None;
                self.in_flight_query = None;
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    /// Launches a pending search once its debounce window has elapsed and a store exists.
    fn start_pending_if_due(&mut self, store: &Option<SessionStore>) {
        let Some(since) = self.pending_at else {
            return;
        };
        if since.elapsed() < SEARCH_DEBOUNCE {
            return;
        }
        let Some(current) = store.as_ref() else {
            return;
        };
        if let Some(query) = self.pending_query.take() {
            self.pending_at = None;
            self.spawn_search(current, query);
        }
    }

    /// Cancels any previous generation and spawns a new background transcript scan.
    fn spawn_search(&mut self, store: &SessionStore, query: String) {
        let generation = self.cancel_gen.fetch_add(1, Ordering::Relaxed) + 1;
        let request = store.search_request(&query, generation, Arc::clone(&self.cancel_gen));
        let (tx, rx) = channel();
        self.pending_query = None;
        self.pending_at = None;
        self.in_flight_query = Some(query);
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(request.run());
        });
    }
}

impl Default for SessionSearchWorker {
    fn default() -> Self {
        Self::new()
    }
}
