//! Top-level TUI coordinator avoiding recursive view switches and memory growth.

use super::accounts::{parse_ssh_target, run_accounts_tui, AccountsApp, AccountsOutcome};
use super::sessions::{
    copy_and_resume, launch_agy_conversation, run_sessions_tui, SessionsApp, SessionsOutcome,
};
use crate::account::store::get_home;
use crate::account::transfer::{
    run_export_cli, run_import_cli, run_pull, run_push, ExportArgs, ImportArgs, SyncArgs,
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
            View::Accounts => {
                let outcome = run_accounts_tui(&mut accounts)?;
                handle_accounts_outcome(outcome, &mut accounts)?
            }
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

fn expand_tilde(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("~/") {
        return get_home().join(rest).to_string_lossy().to_string();
    }
    path.to_string()
}

fn run_tui_export(target: &str) -> Result<String> {
    if let Some(host) = parse_ssh_target(target) {
        return run_push(&SyncArgs::simple(host.to_string()));
    }
    let output = expand_tilde(target);
    let args = ExportArgs {
        output: output.clone(),
        account: None,
        active: false,
        force: false,
        dry_run: false,
        json: false,
        password_env: None,
        password_stdin: false,
    };
    run_export_cli(&args)?;
    Ok(format!("Exported encrypted bundle to {output}"))
}

fn run_tui_import(target: &str) -> Result<String> {
    if let Some(host) = parse_ssh_target(target) {
        return run_pull(&SyncArgs::simple(host.to_string()));
    }
    let input = expand_tilde(target);
    let args = ImportArgs {
        input: input.clone(),
        overwrite: false,
        dry_run: false,
        json: false,
        password_env: None,
        password_stdin: false,
    };
    run_import_cli(&args)?;
    Ok(format!("Imported encrypted bundle from {input}"))
}

fn dispatch_import_transfer(target: &str, accounts: &mut AccountsApp) {
    let msg = match run_tui_import(target) {
        Ok(ok) => {
            accounts.reload_cached();
            ok
        }
        Err(err) => format!("Import failed: {err}"),
    };
    accounts.set_status_msg(msg);
}

/// Dispatches an Accounts outcome, returning the next view or `None` to exit.
fn handle_accounts_outcome(
    outcome: AccountsOutcome,
    accounts: &mut AccountsApp,
) -> Result<Option<View>> {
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
        AccountsOutcome::ExportTransfer(target) => {
            let msg = run_tui_export(&target).unwrap_or_else(|e| format!("Export failed: {e}"));
            accounts.set_status_msg(msg);
            Ok(Some(View::Accounts))
        }
        AccountsOutcome::ImportTransfer(target) => {
            dispatch_import_transfer(&target, accounts);
            Ok(Some(View::Accounts))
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
