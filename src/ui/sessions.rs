//! Interactive Session history explorer and AGY conversation launcher.
//!
//! Provides the split-screen TUI for inspecting past Antigravity transcripts,
//! full-prompt previews, and resuming sessions via external `agy --conversation <cid>`.

mod confirm;
mod launch;
mod loader;
mod search_worker;
mod table;

pub(super) use launch::{copy_and_resume, launch_agy_conversation};
use loader::{LoadUpdate, SessionLoader};
use search_worker::SessionSearchWorker;

use crate::account::{current_active_email, email_prefix};
use crate::session::{rank_session_indices, RankInput, SessionInfo, SessionSortMode, SessionStore};
use crate::ui::widgets::{filter_session_indices, next_index, prev_index, EVENT_POLL_TIMEOUT};
use crate::ui::TerminalGuard;
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::{widgets::TableState, Frame};

/// Action to execute after exiting the Sessions TUI event loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionsOutcome {
    /// Exit the application cleanly.
    Quit,
    /// Transition into the Accounts management TUI.
    SwitchToAccounts,
    /// Launch external `agy` CLI to resume the specified conversation ID.
    ResumeSession(String),
    /// Switch to the owning account, then resume the conversation.
    SwitchAndResume { account: String, cid: String },
    /// Copy the conversation into the active account, then resume the copy.
    CopyAndResume { account: String, cid: String },
}

/// State for the account-switch confirmation overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmState {
    /// Index into loaded sessions for the session to resume.
    pub session_idx: usize,
    /// Focused button index (`0` = Switch, `1` = Copy, `2` = Cancel).
    pub focused: usize,
}

/// State machine for the interactive Sessions TUI view.
pub struct SessionsApp {
    /// Lazy store of discovered metadata and already parsed session pages.
    store: Option<SessionStore>,
    /// Background loader coordinating page scans, search loads, and refreshes.
    loader: SessionLoader,
    /// Background worker for full-conversation transcript search.
    search: SessionSearchWorker,
    /// Active sort order for table rows (tie-breaker when filtering).
    pub sort_mode: SessionSortMode,
    /// Whether the next appended page should advance selection to its first row.
    select_next_on_load: bool,
    /// Selection state for the Ratatui Table widget.
    pub state: TableState,
    /// Search filter query string.
    pub filter: String,
    /// Whether user is currently typing into search filter mode.
    pub searching: bool,
    /// Whether the detail preview pane is currently expanded.
    pub show_detail: bool,
    /// Pending switch confirmation overlay state, if visible.
    pub pending_switch: Option<ConfirmState>,
}

impl SessionsApp {
    /// Creates the view and starts discovering/session first page in the background.
    pub fn new() -> Self {
        Self {
            store: None,
            loader: SessionLoader::new(),
            search: SessionSearchWorker::new(),
            sort_mode: SessionSortMode::default(),
            select_next_on_load: false,
            state: TableState::default(),
            filter: String::new(),
            searching: false,
            show_detail: false,
            pending_switch: None,
        }
    }

    /// Refreshes stale cached sessions silently when re-entering History.
    pub fn on_enter(&mut self) {
        self.poll_background();
        let has_filter = !self.filter.trim().is_empty();
        self.loader.refresh_if_stale(&self.store, has_filter);
    }

    /// Returns the currently loaded sessions, newest first.
    pub fn sessions(&self) -> &[SessionInfo] {
        self.store.as_ref().map_or(&[], SessionStore::sessions)
    }

    /// Returns filtered and relevance-ranked session indices.
    pub fn filtered_indices(&self) -> Vec<usize> {
        let sessions = self.sessions();
        let meta_indices = filter_session_indices(sessions, &self.filter);
        let input = RankInput {
            query: &self.filter,
            meta_indices: &meta_indices,
            body_hits: self.search.hits_for(&self.filter),
            sort_mode: self.sort_mode,
        };
        rank_session_indices(sessions, &input)
    }

    /// Applies background load and transcript-search results to view state.
    pub fn poll_background(&mut self) {
        let old_count = self.sessions().len();
        let update = self.loader.poll(&mut self.store);
        match update {
            LoadUpdate::None => {}
            LoadUpdate::StoreReplaced { refresh } => {
                self.after_store_replaced(refresh);
                if refresh || self.search.needs_query(&self.filter) {
                    self.search.on_store_replaced(&self.filter, &self.store);
                }
            }
            LoadUpdate::PageAppended => self.after_page_appended(old_count),
        }
        self.search.poll(&self.store);
    }

    /// Selects the first row after initial store replacement when needed.
    fn after_store_replaced(&mut self, refresh: bool) {
        if !refresh && self.state.selected().is_none() && !self.sessions().is_empty() {
            self.state.select(Some(0));
        }
    }

    /// Advances selection to the first newly appended page row when requested.
    fn after_page_appended(&mut self, old_count: usize) {
        if !self.select_next_on_load {
            return;
        }
        if self.sessions().len() > old_count {
            self.state.select(Some(old_count));
        }
        self.select_next_on_load = false;
    }

    /// Clamps the table selection to the currently filtered row count.
    pub fn normalize_selection(&mut self, total: usize) {
        if total == 0 {
            self.state.select(None);
            return;
        }
        match self.state.selected() {
            Some(index) if index >= total => self.state.select(Some(total - 1)),
            None => self.state.select(Some(0)),
            Some(_) => {}
        }
    }

    /// Whether the initial empty history scan is still in progress.
    pub fn is_initial_loading(&self) -> bool {
        self.loader.is_initial()
    }

    /// Whether a stale cached list is refreshing silently in the background.
    pub fn is_refreshing(&self) -> bool {
        self.loader.is_refreshing()
    }

    /// Whether one additional page is currently loading.
    pub fn is_loading_more(&self) -> bool {
        self.loader.is_loading_page()
    }

    /// Whether the full index is loading for search.
    pub fn is_loading_all(&self) -> bool {
        self.loader.is_loading_all()
    }

    /// Whether a background full-conversation search is running or queued.
    pub fn is_searching_transcripts(&self) -> bool {
        self.search.is_searching()
    }

    /// Returns the currently active account prefix (email local-part), or empty if unknown.
    pub fn active_account() -> String {
        current_active_email()
            .map(|e| email_prefix(&e).to_string())
            .unwrap_or_default()
    }

    /// Determines whether the selected session needs an account switch before resuming.
    fn request_resume(&mut self, filtered_indices: &[usize]) -> Option<SessionsOutcome> {
        let real_idx = self
            .state
            .selected()
            .and_then(|i| filtered_indices.get(i))
            .copied()?;
        let session = self.sessions().get(real_idx)?;
        let cid = session.cid.clone();
        let account = session.account.clone();
        if account == "default" || account == Self::active_account() {
            return Some(SessionsOutcome::ResumeSession(cid));
        }
        self.pending_switch = Some(ConfirmState {
            session_idx: real_idx,
            focused: 0,
        });
        None
    }

    /// Handles keyboard events, returning a `SessionsOutcome` when exiting the view.
    pub fn handle_key(
        &mut self,
        key: KeyEvent,
        filtered_indices: &[usize],
    ) -> Option<SessionsOutcome> {
        if self.pending_switch.is_some() {
            return self.handle_confirm_key(key);
        }
        if self.searching {
            self.handle_search_key(key);
            return None;
        }
        self.handle_browse_key(key, filtered_indices)
    }

    /// Handles keys while the search filter input is active.
    fn handle_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.filter.clear();
                self.searching = false;
                self.loader.cancel_waiting_all();
                self.search.clear();
            }
            KeyCode::Enter => {
                self.searching = false;
                if !self.filter.trim().is_empty() {
                    self.loader.request_load_all(&self.store);
                    self.search.trigger_now(&self.filter, &self.store);
                } else {
                    self.search.clear();
                }
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.search.schedule(&self.filter);
            }
            KeyCode::Char(c) => {
                self.filter.push(c);
                self.search.schedule(&self.filter);
            }
            _ => {}
        }
    }

    /// Handles hotkeys while browsing the session table.
    fn handle_browse_key(
        &mut self,
        key: KeyEvent,
        filtered_indices: &[usize],
    ) -> Option<SessionsOutcome> {
        match key.code {
            KeyCode::Char('q') => Some(SessionsOutcome::Quit),
            KeyCode::Esc => {
                if !self.filter.is_empty() || self.search.is_searching() {
                    self.filter.clear();
                    self.loader.cancel_waiting_all();
                    self.search.clear();
                    None
                } else {
                    Some(SessionsOutcome::Quit)
                }
            }
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(SessionsOutcome::Quit)
            }
            KeyCode::Char('/') => {
                self.searching = true;
                self.loader.request_load_all(&self.store);
                None
            }
            KeyCode::Char(' ') | KeyCode::Char('v') => {
                self.show_detail = !self.show_detail;
                None
            }
            KeyCode::Char('o') => {
                self.sort_mode = self.sort_mode.next();
                None
            }
            KeyCode::Char('a') | KeyCode::Tab => Some(SessionsOutcome::SwitchToAccounts),
            KeyCode::Enter => self.request_resume(filtered_indices),
            KeyCode::Down | KeyCode::Char('j') => {
                self.move_down(filtered_indices.len());
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                let index = prev_index(self.state.selected(), filtered_indices.len());
                self.state.select(Some(index));
                None
            }
            _ => None,
        }
    }

    /// Moves down, lazily loading the next page when reaching the loaded bottom.
    fn move_down(&mut self, total: usize) {
        if total == 0 {
            return;
        }
        let current = self.state.selected();
        match current {
            None => self.state.select(Some(0)),
            Some(index) if index + 1 < total => self.state.select(Some(index + 1)),
            Some(_) if self.filter.trim().is_empty() && self.has_more_sessions() => {
                if self.loader.request_next_page(&self.store) {
                    self.select_next_on_load = true;
                }
            }
            Some(index) => self.state.select(Some(next_index(Some(index), total))),
        }
    }

    /// Whether unparsed session entries remain in the metadata index.
    fn has_more_sessions(&self) -> bool {
        self.store.as_ref().is_some_and(SessionStore::has_more)
    }

    /// Renders header, session table, optional detail preview pane, and footer into the frame.
    pub fn render(&mut self, frame: &mut Frame, filtered_indices: &[usize]) {
        let chunks = table::layout_chunks(frame, self.show_detail);
        table::render_table(self, frame, &chunks, filtered_indices);
        let footer_idx = table::render_detail_pane(self, frame, &chunks, filtered_indices);
        table::render_footer(self, frame, chunks[footer_idx]);
        if let Some(state) = &self.pending_switch {
            if let Some(session) = self.sessions().get(state.session_idx) {
                confirm::render_confirm_overlay(frame, session, &Self::active_account(), state);
            }
        }
    }
}

impl Default for SessionsApp {
    fn default() -> Self {
        Self::new()
    }
}

/// Runs the interactive Sessions Explorer event loop with an existing app.
pub(super) fn run_sessions_tui(app: &mut SessionsApp) -> Result<SessionsOutcome> {
    let mut guard = TerminalGuard::new()?;
    let outcome = loop {
        app.poll_background();
        let filtered_indices = app.filtered_indices();
        app.normalize_selection(filtered_indices.len());
        guard
            .terminal_mut()
            .draw(|f| app.render(f, &filtered_indices))?;
        if let Some(outcome) = poll_outcome(app, &filtered_indices)? {
            break outcome;
        }
    };
    drop(guard);
    Ok(outcome)
}

/// Polls one terminal event and forwards key presses into the Sessions state machine.
fn poll_outcome(
    app: &mut SessionsApp,
    filtered_indices: &[usize],
) -> Result<Option<SessionsOutcome>> {
    if !event::poll(EVENT_POLL_TIMEOUT)? {
        return Ok(None);
    }
    let Event::Key(key) = event::read()? else {
        return Ok(None);
    };
    Ok(app.handle_key(key, filtered_indices))
}
