//! Interactive Accounts table management view and background quota worker.
//!
//! Provides the primary TUI table listing saved Antigravity profiles, active status badges,
//! live quota meters, and asynchronous background quota refresh worker thread communication.

mod runner;
mod table;
mod transfer_modal;
mod update_modal;

use crate::account::select::{select_best_account, sort_accounts, SelectCriteria, SortMode};
use crate::account::{
    has_active_keyring_token, list_account_infos, list_account_infos_cached, AccountInfo,
};
use crate::ui::widgets::{
    format_refresh_cooldown, next_index, prev_index, COOLDOWN_DISPLAY_DURATION,
    HELP_ACCOUNTS_ALREADY_RUNNING, REFRESH_COOLDOWN, REFRESH_COOLDOWN_SECS,
};
use crate::update::{check_update_if_due, ReleaseInfo};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{widgets::TableState, Frame};
pub(super) use runner::run_accounts_tui;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use table::render_accounts_layout;
pub(super) use transfer_modal::parse_ssh_target;
use transfer_modal::{
    render_transfer_overlay, resolve_transfer_outcome, TransferModalState, TransferMode,
};
use update_modal::{render_update_overlay, resolve_update_outcome, UpdateModalState};

/// Result payload from background quota refreshes: `(accounts_list, is_fresh_data)`.
pub type AccountsRefreshResult = (Vec<AccountInfo>, bool);

/// Sender half for background quota refresh worker updates.
pub type QuotaSender = Sender<AccountsRefreshResult>;

/// Receiver half for background quota refresh worker updates.
pub type QuotaReceiver = Receiver<AccountsRefreshResult>;

/// Action to execute after exiting the Accounts TUI event loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountsOutcome {
    /// Exit the application cleanly.
    Quit,
    /// Transition into the Session Explorer TUI.
    SwitchToSessions,
    /// Prepare a new login session by wiping current keyring token.
    PrepareNewSession,
    /// Prompt interactively to remove a saved account.
    InteractiveRemove,
    /// Switch active Antigravity profile to the specified account email.
    SwitchAccount(String),
    /// Download and install a newer release of agym.
    PerformUpdate(ReleaseInfo),
    /// Export accounts to a file path or push directly to an SSH target.
    ExportTransfer(String),
    /// Import accounts from a file path or pull directly from an SSH target.
    ImportTransfer(String),
}

/// Determines whether `AccountsApp` should spawn a background refresh on startup.
fn should_refresh_accounts(
    accounts: &[AccountInfo],
    has_keyring_token: impl FnOnce() -> bool,
) -> bool {
    let has_valid_cache = !accounts.is_empty()
        && accounts
            .iter()
            .all(|a| a.quota.as_ref().is_some_and(|q| !q.is_expired()));
    !has_valid_cache || (accounts.iter().all(|a| !a.is_active) && has_keyring_token())
}

/// State machine for the interactive Accounts TUI view.
pub struct AccountsApp {
    /// Selection state for the Ratatui Table widget.
    pub state: TableState,
    /// List of saved Antigravity accounts.
    pub accounts: Vec<AccountInfo>,
    /// Search filter query string.
    pub filter: String,
    /// Whether user is currently typing into search filter mode.
    pub searching: bool,
    /// Whether a background quota refresh thread is actively running.
    pub is_refreshing: bool,
    /// Timestamp of last initiated quota refresh for cooldown enforcement.
    pub last_refresh_time: Option<Instant>,
    /// Transient message banner with expiration timestamp.
    pub cooldown_msg: Option<(String, Instant)>,
    /// Channel sender to dispatch fresh account quota results.
    pub tx: QuotaSender,
    /// Channel receiver to collect fresh account quota results from worker thread.
    pub rx: QuotaReceiver,
    /// Channel receiver for background 24-hour release update notifications.
    pub update_rx: Receiver<ReleaseInfo>,
    /// Active update confirmation popup modal, when a newer release was found.
    pub pending_update: Option<UpdateModalState>,
    /// Active export/import target input modal, when opened via `[e]` or `[i]`.
    pub pending_transfer: Option<TransferModalState>,
    /// Current account list sort mode (`Quota` or `SoonestReset`).
    pub sort_mode: SortMode,
}

impl AccountsApp {
    /// Initializes application state, loading cached accounts and initiating a background
    /// refresh worker thread if the local cache is absent or expired.
    pub fn new() -> Self {
        let mut state = TableState::default();
        let accounts = list_account_infos_cached();
        let should_refresh = should_refresh_accounts(&accounts, has_active_keyring_token);

        let (tx, rx): (QuotaSender, QuotaReceiver) = channel();
        let (update_tx, update_rx): (Sender<ReleaseInfo>, Receiver<ReleaseInfo>) = channel();
        if !accounts.is_empty() {
            state.select(Some(0));
        }

        if should_refresh {
            let tx_clone = tx.clone();
            std::thread::spawn(move || {
                let _ = tx_clone.send((list_account_infos(false), true));
            });
        }

        std::thread::spawn(move || {
            if let Some(release) = check_update_if_due() {
                let _ = update_tx.send(release);
            }
        });

        Self {
            state,
            accounts,
            filter: String::new(),
            searching: false,
            is_refreshing: should_refresh,
            last_refresh_time: None,
            cooldown_msg: None,
            tx,
            rx,
            update_rx,
            pending_update: None,
            pending_transfer: None,
            sort_mode: SortMode::default(),
        }
    }

    /// Displays a transient status banner in the footer for 5 seconds.
    pub fn set_status_msg(&mut self, msg: String) {
        self.cooldown_msg = Some((format!(" {msg}"), Instant::now() + Duration::from_secs(5)));
    }

    /// Reloads accounts from the local cache after an import or pull.
    pub fn reload_cached(&mut self) {
        let mut accounts = list_account_infos_cached();
        sort_accounts(&mut accounts, self.sort_mode);
        self.accounts = accounts;
        if self.state.selected().is_none() && !self.accounts.is_empty() {
            self.state.select(Some(0));
        }
    }

    /// Polls background channel receivers for quota updates and 24-hour release checks.
    pub fn poll_updates(&mut self) {
        if let Ok((mut fresh_accounts, is_fresh)) = self.rx.try_recv() {
            sort_accounts(&mut fresh_accounts, self.sort_mode);
            self.accounts = fresh_accounts;
            if is_fresh {
                self.is_refreshing = false;
            }
            if self.state.selected().is_none() && !self.accounts.is_empty() {
                self.state.select(Some(0));
            }
        }
        if let Ok(release) = self.update_rx.try_recv() {
            self.pending_update = Some(UpdateModalState {
                release,
                focused: 0,
            });
        }
    }

    /// Spawns a background thread to fetch live quotas from the API.
    fn trigger_refresh_worker(&mut self) {
        self.is_refreshing = true;
        self.last_refresh_time = Some(Instant::now());
        let tx_clone = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx_clone.send((list_account_infos(true), true));
        });
    }

    /// Requests a quota refresh, enforcing a 15-second cooldown between API requests.
    pub fn request_refresh(&mut self) {
        let now = Instant::now();
        if self.is_refreshing {
            self.cooldown_msg = Some((
                HELP_ACCOUNTS_ALREADY_RUNNING.to_string(),
                now + COOLDOWN_DISPLAY_DURATION,
            ));
        } else if let Some(last_time) = self.last_refresh_time {
            let elapsed = last_time.elapsed();
            if elapsed < REFRESH_COOLDOWN {
                let remaining = REFRESH_COOLDOWN_SECS.saturating_sub(elapsed.as_secs());
                self.cooldown_msg = Some((
                    format_refresh_cooldown(remaining),
                    now + COOLDOWN_DISPLAY_DURATION,
                ));
            } else {
                self.trigger_refresh_worker();
            }
        } else {
            self.trigger_refresh_worker();
        }
    }

    /// Handles keyboard events, returning an `AccountsOutcome` when exiting the view.
    pub fn handle_key(
        &mut self,
        key: KeyEvent,
        filtered_indices: &[usize],
    ) -> Option<AccountsOutcome> {
        if self.pending_update.is_some() {
            return resolve_update_outcome(&mut self.pending_update, key);
        }
        if self.pending_transfer.is_some() {
            return resolve_transfer_outcome(&mut self.pending_transfer, key);
        }
        if self.searching {
            self.handle_search_key(key);
            return None;
        }
        self.handle_browse_key(key, filtered_indices)
    }

    fn handle_search_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.filter.clear();
                self.searching = false;
            }
            KeyCode::Enter => self.searching = false,
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(c) => self.filter.push(c),
            _ => {}
        }
    }

    fn jump_to_auto_selected(&mut self, filtered_indices: &[usize]) {
        let now = Instant::now();
        let best = select_best_account(
            &self.accounts,
            &SelectCriteria::default(),
            chrono::Utc::now(),
        );
        let Some(selected) = best else {
            self.cooldown_msg = Some((
                " No eligible account (>1% left in Gemini W & 5h with future reset)".to_string(),
                now + COOLDOWN_DISPLAY_DURATION,
            ));
            return;
        };
        if let Some(table_idx) = filtered_indices.iter().position(|&idx| {
            self.accounts
                .get(idx)
                .is_some_and(|a| a.email == selected.email)
        }) {
            self.state.select(Some(table_idx));
            self.cooldown_msg = Some((
                format!(
                    " Auto-selected {} (W: {}% resets in {}) — press Enter to switch",
                    selected.email, selected.week_percent, selected.week_reset_in
                ),
                now + COOLDOWN_DISPLAY_DURATION,
            ));
        } else {
            self.cooldown_msg = Some((
                format!(" Best account {} is hidden by filter", selected.email),
                now + COOLDOWN_DISPLAY_DURATION,
            ));
        }
    }

    fn toggle_sort_mode(&mut self) {
        self.sort_mode = self.sort_mode.toggle();
        sort_accounts(&mut self.accounts, self.sort_mode);
        self.cooldown_msg = Some((
            format!(" Sorted by: {}", self.sort_mode.label()),
            Instant::now() + COOLDOWN_DISPLAY_DURATION,
        ));
    }

    fn handle_browse_key(
        &mut self,
        key: KeyEvent,
        filtered_indices: &[usize],
    ) -> Option<AccountsOutcome> {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => Some(AccountsOutcome::Quit),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(AccountsOutcome::Quit)
            }
            KeyCode::Char('/') => {
                self.searching = true;
                None
            }
            KeyCode::Char('r') => {
                self.request_refresh();
                None
            }
            KeyCode::Char('a') => {
                self.jump_to_auto_selected(filtered_indices);
                None
            }
            KeyCode::Char('o') => {
                self.toggle_sort_mode();
                None
            }
            KeyCode::Char('e') => {
                self.pending_transfer = Some(TransferModalState::new(TransferMode::Export));
                None
            }
            KeyCode::Char('i') => {
                self.pending_transfer = Some(TransferModalState::new(TransferMode::Import));
                None
            }
            KeyCode::Char('n') => Some(AccountsOutcome::PrepareNewSession),
            KeyCode::Char('d') | KeyCode::Delete => Some(AccountsOutcome::InteractiveRemove),
            KeyCode::Char('s') | KeyCode::Tab => Some(AccountsOutcome::SwitchToSessions),
            KeyCode::Enter => self
                .state
                .selected()
                .and_then(|i| filtered_indices.get(i))
                .and_then(|&idx| self.accounts.get(idx))
                .map(|acc| AccountsOutcome::SwitchAccount(acc.email.clone())),
            KeyCode::Down | KeyCode::Char('j') => {
                self.state.select(Some(next_index(
                    self.state.selected(),
                    filtered_indices.len(),
                )));
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.state.select(Some(prev_index(
                    self.state.selected(),
                    filtered_indices.len(),
                )));
                None
            }
            _ => None,
        }
    }

    /// Renders header, accounts table with quota badges, and footer banner into the frame.
    pub fn render(&mut self, frame: &mut Frame, filtered_indices: &[usize]) {
        render_accounts_layout(self, frame, filtered_indices);
        if let Some(ref modal) = self.pending_update {
            render_update_overlay(frame, modal);
        } else if let Some(ref modal) = self.pending_transfer {
            render_transfer_overlay(frame, modal);
        }
    }
}

impl Default for AccountsApp {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
