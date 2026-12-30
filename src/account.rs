//! Modular account management subsystem for Antigravity profiles.
//!
//! Provides credential persistence, system keyring integration, Google OAuth token parsing,
//! and CLI / TUI interactive account switching.

pub mod auth;
pub mod keyring;
pub mod select;
pub mod store;
pub mod transfer;

// Public re-exports for backward compatibility across the codebase
pub use keyring::clear_keyring_token;
pub use store::{
    cached_quota_for_account, current_active_email, email_prefix, has_active_keyring_token,
    list_account_infos, list_account_infos_cached, remove_account, save_current_account,
    set_active_account, AccountInfo,
};

use anyhow::Result;
use colored::Colorize;
use inquire::Select;

/// Formats and prints a single account row for CLI listing.
fn print_account_row(acc: &AccountInfo) -> (bool, Option<String>) {
    let (badge, is_fresh, fetched_time) = match &acc.quota {
        Some(q) => (
            crate::ui::widgets::format_quota_badge(Some(q))
                .cyan()
                .to_string(),
            q.is_fresh,
            Some(q.formatted_time()),
        ),
        None => (
            crate::ui::widgets::format_quota_badge(None)
                .dimmed()
                .to_string(),
            false,
            None,
        ),
    };

    if acc.is_active {
        println!(
            "  {} {} {} {}",
            "*".green().bold(),
            acc.email.bold().magenta(),
            "(active)".green(),
            badge
        );
    } else {
        println!("    {} {}", acc.email, badge);
    }
    (is_fresh, fetched_time)
}

/// Prints the freshness summary footer after listing accounts.
fn print_freshness_footer(latest_fetch_time: &str, is_any_fresh: bool) {
    println!();
    if is_any_fresh {
        println!(
            "{} Quota data: {} • Updated: {}",
            "ℹ".blue().bold(),
            "fresh (live)".green().bold(),
            latest_fetch_time.bold()
        );
    } else {
        println!(
            "{} Quota data: {} • Last updated: {}",
            "ℹ".blue().bold(),
            "cached (5-min TTL)".yellow(),
            latest_fetch_time.dimmed()
        );
    }
}

/// Lists all saved accounts with their active status and quota badges in CLI output.
pub fn list_all_accounts(no_cache: bool) -> Result<()> {
    if no_cache {
        println!(
            "{}",
            "⏳ Fetching live account quotas from CloudCode API...".yellow()
        );
    }

    let accounts = list_account_infos(no_cache);
    if accounts.is_empty() {
        println!("{}", "No saved accounts.".yellow());
        return Ok(());
    }

    println!("{}", "Saved Antigravity Accounts:".bold().underline());
    let mut latest_fetch_time: Option<String> = None;
    let mut is_any_fresh = false;
    for acc in &accounts {
        let (fresh, fetched) = print_account_row(acc);
        is_any_fresh |= fresh;
        if let Some(ts) = fetched {
            if latest_fetch_time.is_none() || fresh {
                latest_fetch_time = Some(ts);
            }
        }
    }

    if let Some(timestamp) = latest_fetch_time {
        print_freshness_footer(&timestamp, is_any_fresh);
    }
    Ok(())
}

/// Launches an interactive selection prompt allowing the user to delete a saved account profile.
pub fn interactive_remove_account() -> Result<()> {
    let accounts = list_account_infos(false);
    if accounts.is_empty() {
        println!("{}", "No saved accounts to remove.".yellow());
        return Ok(());
    }

    let options: Vec<String> = accounts.iter().map(|acc| acc.email.clone()).collect();
    let ans = Select::new("🗑️ Select Account to Delete:", options).prompt();

    match ans {
        Ok(selected) => {
            remove_account(&selected)?;
        }
        Err(_) => {
            println!("Operation cancelled.");
        }
    }

    Ok(())
}

/// Clears the active credentials in the system keyring to prepare for logging into a new account.
///
/// Backs up the current active account before wiping the keyring so no credentials are lost.
pub fn prepare_new_session() -> Result<()> {
    let _ = save_current_account();
    clear_keyring_token()?;

    println!("{} Prepared fresh login session.", "✨".bold());
    println!(
        "👉 Run {} to log in to your new account.",
        "agy".bold().yellow()
    );
    println!(
        "👉 Run {} (or {}) when done to save it!",
        "agym save".bold().cyan(),
        "agym".bold().cyan()
    );

    Ok(())
}
