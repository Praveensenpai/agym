//! Event loop runner for the interactive Accounts view.

use super::{AccountsApp, AccountsOutcome};
use crate::ui::widgets::{filter_account_indices, EVENT_POLL_TIMEOUT};
use crate::ui::TerminalGuard;
use anyhow::Result;
use crossterm::event::{self, Event};

/// Runs the interactive Accounts management TUI event loop with an existing app.
pub(in crate::ui) fn run_accounts_tui(app: &mut AccountsApp) -> Result<AccountsOutcome> {
    let mut guard = TerminalGuard::new()?;

    let outcome = loop {
        app.poll_updates();
        let filtered_indices = filter_account_indices(&app.accounts, &app.filter);

        guard
            .terminal_mut()
            .draw(|f| app.render(f, &filtered_indices))?;

        if let Some(outcome) = poll_accounts_outcome(app, &filtered_indices)? {
            break outcome;
        }
    };

    drop(guard);
    Ok(outcome)
}

fn poll_accounts_outcome(
    app: &mut AccountsApp,
    filtered_indices: &[usize],
) -> Result<Option<AccountsOutcome>> {
    if !event::poll(EVENT_POLL_TIMEOUT)? {
        return Ok(None);
    }
    let Event::Key(key) = event::read()? else {
        return Ok(None);
    };
    Ok(app.handle_key(key, filtered_indices))
}
