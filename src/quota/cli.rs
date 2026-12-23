//! Non-interactive `agym quota` CLI subcommand for humans and AI agents.

use super::AccountQuotaInfo;
use crate::account::{list_account_infos, list_account_infos_cached, AccountInfo};
use anyhow::{bail, Result};
use clap::Args;
use serde::Serialize;

/// Arguments for the `agym quota` subcommand.
#[derive(Debug, Args)]
pub struct QuotaArgs {
    /// Emit machine-readable JSON on stdout (no ANSI colors or progress noise)
    #[arg(long)]
    pub json: bool,

    /// Filter to accounts matching this email substring
    #[arg(long, conflicts_with = "active")]
    pub account: Option<String>,

    /// Show only the currently active account
    #[arg(long, conflicts_with = "account")]
    pub active: bool,

    /// Bypass the 5-minute cache and fetch live quotas from the CloudCode API
    #[arg(long, conflicts_with = "cached_only")]
    pub refresh: bool,

    /// Never make network calls; read only from the local quota cache
    #[arg(long, conflicts_with = "refresh")]
    pub cached_only: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PoolQuotaReport {
    pub week_percent: Option<u32>,
    pub window_percent: Option<u32>,
    pub percent: Option<u32>,
    pub week_reset: Option<String>,
    pub window_reset: Option<String>,
    pub next_reset_label: Option<String>,
    pub next_reset_countdown: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AccountQuotaReport {
    pub email: String,
    pub is_active: bool,
    pub plan_type: Option<String>,
    pub exhausted: Option<bool>,
    pub fetched_at: Option<u64>,
    pub is_fresh: Option<bool>,
    pub display_badge: String,
    pub next_reset: String,
    pub gemini: Option<PoolQuotaReport>,
    pub claude: Option<PoolQuotaReport>,
}

fn build_pool_report(
    week_percent: Option<u32>,
    window_percent: Option<u32>,
    percent: Option<u32>,
    week_reset: Option<&str>,
    window_reset: Option<&str>,
    countdown: Option<(String, &'static str)>,
) -> PoolQuotaReport {
    let (next_reset_countdown, next_reset_label) = match countdown {
        Some((time, label)) => (Some(time), Some(label.to_string())),
        None => (None, None),
    };
    PoolQuotaReport {
        week_percent,
        window_percent,
        percent,
        week_reset: week_reset.map(ToString::to_string),
        window_reset: window_reset.map(ToString::to_string),
        next_reset_label,
        next_reset_countdown,
    }
}

/// Converts an `AccountInfo` into a deterministic serializable quota report.
pub fn build_quota_report(acc: &AccountInfo) -> AccountQuotaReport {
    let Some(q) = acc.quota.as_ref() else {
        return AccountQuotaReport {
            email: acc.email.clone(),
            is_active: acc.is_active,
            plan_type: None,
            exhausted: None,
            fetched_at: None,
            is_fresh: None,
            display_badge: "[quota unavailable]".to_string(),
            next_reset: String::new(),
            gemini: None,
            claude: None,
        };
    };

    let gemini = Some(build_pool_report(
        q.gemini_week_percent,
        q.gemini_window_percent,
        q.gemini_percent,
        q.gemini_week_reset.as_deref(),
        q.gemini_5h_reset.as_deref(),
        q.gemini_reset_countdown(),
    ));
    let claude = q.has_claude_quota().then(|| {
        build_pool_report(
            q.claude_week_percent,
            q.claude_window_percent,
            q.claude_percent,
            q.claude_week_reset.as_deref(),
            q.claude_5h_reset.as_deref(),
            q.claude_reset_countdown(),
        )
    });

    AccountQuotaReport {
        email: acc.email.clone(),
        is_active: acc.is_active,
        plan_type: q.plan_type.clone(),
        exhausted: Some(q.is_exhausted()),
        fetched_at: Some(q.fetched_at),
        is_fresh: Some(q.is_fresh),
        display_badge: q.display_badge(),
        next_reset: AccountQuotaInfo::format_next_reset(Some(q)),
        gemini,
        claude,
    }
}

/// Filters discovered accounts according to `--active` or `--account`.
pub fn filter_accounts(
    accounts: Vec<AccountInfo>,
    account_query: Option<&str>,
    active_only: bool,
) -> Result<Vec<AccountInfo>> {
    if active_only {
        let filtered: Vec<AccountInfo> = accounts.into_iter().filter(|a| a.is_active).collect();
        if filtered.is_empty() {
            bail!("No active account found");
        }
        return Ok(filtered);
    }

    if let Some(query) = account_query {
        let q = query.trim().to_lowercase();
        let filtered: Vec<AccountInfo> = accounts
            .into_iter()
            .filter(|a| a.email.to_lowercase().contains(&q))
            .collect();
        if filtered.is_empty() {
            bail!("No account matching '{query}'");
        }
        return Ok(filtered);
    }

    Ok(accounts)
}

fn print_human_reports(reports: &[AccountQuotaReport]) {
    if reports.is_empty() {
        println!("No saved accounts.");
        return;
    }
    for r in reports {
        let marker = if r.is_active { "*" } else { " " };
        let reset = if r.next_reset.is_empty() {
            String::new()
        } else {
            format!(" | Next: {}", r.next_reset)
        };
        println!("{marker} {} {}{}", r.email, r.display_badge, reset);
    }
}

/// Executes the `agym quota` subcommand.
pub fn run_quota_cli(args: &QuotaArgs) -> Result<()> {
    let accounts = if args.cached_only {
        list_account_infos_cached()
    } else {
        list_account_infos(args.refresh)
    };
    let selected = filter_accounts(accounts, args.account.as_deref(), args.active)?;
    let reports: Vec<AccountQuotaReport> = selected.iter().map(build_quota_report).collect();

    if args.json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
    } else {
        print_human_reports(&reports);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_account(email: &str, is_active: bool, with_claude: bool) -> AccountInfo {
        let (cw, ch, cp) = if with_claude {
            (Some(70), Some(90), Some(90))
        } else {
            (None, None, None)
        };
        AccountInfo {
            email: email.to_string(),
            is_active,
            quota: Some(AccountQuotaInfo {
                plan_type: Some("Pro".to_string()),
                gemini_week_percent: Some(50),
                gemini_window_percent: Some(80),
                gemini_percent: Some(80),
                claude_week_percent: cw,
                claude_window_percent: ch,
                claude_percent: cp,
                top_model_name: Some("Gemini".to_string()),
                top_model_percent: Some(80),
                fetched_at: 1_700_000_000,
                is_fresh: true,
                plan_checked: true,
                gemini_week_reset: Some("2099-01-01T00:00:00Z".to_string()),
                gemini_5h_reset: Some("2099-01-01T00:00:00Z".to_string()),
                claude_week_reset: None,
                claude_5h_reset: None,
            }),
            file_path: PathBuf::from(format!("{email}.json")),
        }
    }

    #[test]
    fn test_build_quota_report_hides_missing_claude() {
        let acc = sample_account("alice@example.com", true, false);
        let report = build_quota_report(&acc);
        assert_eq!(report.email, "alice@example.com");
        assert!(report.is_active);
        assert_eq!(report.exhausted, Some(false));
        assert!(report.gemini.is_some());
        assert!(report.claude.is_none());

        let json = serde_json::to_string(&report).expect("serialize report");
        assert!(json.contains("\"claude\":null"));
        assert!(json.contains("\"next_reset_label\":\"5h\""));
    }

    #[test]
    fn test_build_quota_report_without_quota_payload() {
        let acc = AccountInfo {
            email: "empty@example.com".to_string(),
            is_active: false,
            quota: None,
            file_path: PathBuf::from("empty@example.com.json"),
        };
        let report = build_quota_report(&acc);
        assert_eq!(report.display_badge, "[quota unavailable]");
        assert!(report.gemini.is_none());
        assert!(report.exhausted.is_none());
    }

    #[test]
    fn test_filter_accounts_active_and_query() {
        let accounts = vec![
            sample_account("alice@example.com", true, true),
            sample_account("bob@example.com", false, false),
        ];
        let active = filter_accounts(accounts.clone(), None, true).expect("active match");
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].email, "alice@example.com");

        let by_query = filter_accounts(accounts.clone(), Some("BOB"), false).expect("query match");
        assert_eq!(by_query.len(), 1);
        assert_eq!(by_query[0].email, "bob@example.com");

        assert!(filter_accounts(accounts, Some("missing"), false).is_err());
        assert!(filter_accounts(vec![], None, true).is_err());
    }
}
