mod account;
mod quota;
mod session;
mod ui;
mod update;

use account::*;
use anyhow::Result;
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::{generate, Shell};
use colored::Colorize;
use std::io;

#[derive(Parser)]
#[command(name = "agym")]
#[command(author = "Praveensenpai")]
#[command(disable_version_flag = true)]
#[command(version = env!("CARGO_PKG_VERSION"))]
#[command(about = "Instant multi-account switcher for Antigravity CLI (agy)", long_about = None)]
struct Cli {
    /// Show the application version
    #[arg(
        short = 'v',
        long = "version",
        action = clap::ArgAction::Version
    )]
    version: Option<bool>,

    /// Account email or query to switch to directly
    account: Option<String>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Save active token from keyring as a saved account profile
    Save,
    /// Show quota limits and reset countdowns (supports --json for scripts/AI)
    Quota(quota::cli::QuotaArgs),
    /// Auto-select the account whose weekly quota expires soonest (> 1% left in both windows)
    Auto(account::select::AutoArgs),
    /// Export saved account credentials into a password-encrypted bundle
    Export(account::transfer::ExportArgs),
    /// Import saved account credentials from a password-encrypted bundle
    Import(account::transfer::ImportArgs),
    /// Push saved accounts directly to a remote host over SSH (zero-password ephemeral key)
    Push(account::transfer::SyncArgs),
    /// Pull saved accounts directly from a remote host over SSH (zero-password ephemeral key)
    Pull(account::transfer::SyncArgs),
    /// Diagnose and optionally repair headless Linux Secret Service / keyring health
    Doctor(account::keyring::DoctorArgs),
    /// Check GitHub Releases and update agym to the latest version
    Update {
        /// Skip confirmation prompt and install immediately when a new version is available
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Generate shell autocompletion scripts (bash, zsh, fish, powershell, elvish)
    Completions {
        /// Target shell for autocompletions
        shell: Shell,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    if let Some(target) = cli.account {
        set_active_account(&target)?;
        return Ok(());
    }

    match cli.command {
        Some(Commands::Save) => {
            if let Some(email) = save_current_account() {
                println!(
                    "{} Saved current Antigravity account as '{}'",
                    "✔".green().bold(),
                    email.bold().cyan()
                );
            } else {
                println!("{}", "✘ No active token found in keyring to save.".red());
            }
        }
        Some(Commands::Quota(args)) => quota::cli::run_quota_cli(&args)?,
        Some(Commands::Auto(args)) => account::select::run_auto_cli(&args)?,
        Some(Commands::Export(args)) => account::transfer::run_export_cli(&args)?,
        Some(Commands::Import(args)) => account::transfer::run_import_cli(&args)?,
        Some(Commands::Push(args)) => account::transfer::run_push_cli(&args)?,
        Some(Commands::Pull(args)) => account::transfer::run_pull_cli(&args)?,
        Some(Commands::Doctor(args)) => account::keyring::run_doctor_cli(&args)?,
        Some(Commands::Update { yes }) => update::run_update_cli(yes)?,
        Some(Commands::Completions { shell }) => {
            let mut cmd = Cli::command();
            generate(shell, &mut cmd, "agym", &mut io::stdout());
        }
        None => ui::run_tui()?,
    }

    Ok(())
}
