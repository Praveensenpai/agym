//! Top-level TUI coordinator avoiding recursive view switches and memory growth.

use super::accounts::{run_accounts_tui, AccountsApp, AccountsOutcome};
use super::sessions::{
    copy_and_resume, launch_agy_conversation, run_sessions_tui, SessionsApp, SessionsOutcome,
};
use crate::account::{interactive_remove_account, prepare_new_session, set_active_account};
use crate::update::perform_update;
use anyhow::Result;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Accounts,
    Sessions,
}

/// Runs the full TUI, retaining app state across Accounts/History switches.
pub fn run_tui() -> Result<()> {
    let mut accounts = AccountsApp::new();
    let mut sessions: Option<SessionsApp> = None;
    let mut view = View::Accounts;
    loop {
        let next = match view {
            View::Accounts => handle_accounts_outcome(run_accounts_tui(&mut accounts)?)?,
            View::Sessions => {
                let app = sessions.get_or_insert_with(SessionsApp::new);
                app.on_enter();
                handle_sessions_outcome(run_sessions_tui(app)?)?
            }
        };
        match next {
            Some(next_view) => view = next_view,
            None => return Ok(()),
        }
    }
}

/// Dispatches an Accounts outcome, returning the next view or `None` to exit.
fn handle_accounts_outcome(outcome: AccountsOutcome) -> Result<Option<View>> {
    match outcome {
        AccountsOutcome::Quit => Ok(None),
        AccountsOutcome::SwitchToSessions => Ok(Some(View::Sessions)),
        AccountsOutcome::PrepareNewSession => {
            prepare_new_session()?;
            Ok(None)
        }
        AccountsOutcome::InteractiveRemove => {
            interactive_remove_account()?;
            Ok(None)
        }
        AccountsOutcome::SwitchAccount(email) => {
            set_active_account(&email)?;
            Ok(None)
        }
        AccountsOutcome::PerformUpdate(release) => {
            perform_update(&release)?;
            Ok(None)
        }
    }
}

/// Dispatches a Sessions outcome, returning the next view or `None` to exit.
fn handle_sessions_outcome(outcome: SessionsOutcome) -> Result<Option<View>> {
    match outcome {
        SessionsOutcome::Quit => Ok(None),
        SessionsOutcome::SwitchToAccounts => Ok(Some(View::Accounts)),
        SessionsOutcome::ResumeSession(cid) => {
            launch_agy_conversation(&cid)?;
            Ok(None)
        }
        SessionsOutcome::SwitchAndResume { account, cid } => {
            set_active_account(&account)?;
            launch_agy_conversation(&cid)?;
            Ok(None)
        }
        SessionsOutcome::CopyAndResume { account, cid } => {
            copy_and_resume(&account, &cid)?;
            Ok(None)
        }
    }
}
