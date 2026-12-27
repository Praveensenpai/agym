//! Account auto-selection by soonest expiring weekly quota.
//!
//! Shared between the `agym auto` CLI command and the interactive TUI dashboard.

use super::{list_account_infos, list_account_infos_cached, set_active_account, AccountInfo};
use crate::quota::{format_reset_countdown, AccountQuotaInfo};
use anyhow::{bail, Result};
use chrono::{DateTime, Utc};
use clap::{Args, ValueEnum};
use colored::Colorize;
use serde::Serialize;

/// Quota pool considered when ranking accounts for auto-selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PoolSelector {
    /// Evaluate Gemini weekly and 5h windows.
    Gemini,
    /// Evaluate Claude weekly and 5h windows.
    Claude,
    /// Pick whichever eligible pool has the soonest weekly reset.
    Any,
}

/// Criteria for filtering and ranking eligible accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectCriteria {
    /// Strictly greater-than minimum percentage for weekly quota (default 1 => >= 2%).
    pub min_week: u32,
    /// Strictly greater-than minimum percentage for 5h quota (default 1 => >= 2%).
    pub min_5h: u32,
    /// Target quota pool to inspect.
    pub pool: PoolSelector,
}

impl Default for SelectCriteria {
    fn default() -> Self {
        Self {
            min_week: 1,
            min_5h: 1,
            pool: PoolSelector::Gemini,
        }
    }
}

/// CLI arguments for `agym auto`.
#[derive(Debug, Args)]
pub struct AutoArgs {
    /// Quota pool to evaluate (gemini, claude, or any)
    #[arg(long, value_enum, default_value_t = PoolSelector::Gemini)]
    pub pool: PoolSelector,

    /// Require weekly quota strictly greater than this percentage
    #[arg(long, default_value_t = 1)]
    pub min_week: u32,

    /// Require 5h quota strictly greater than this percentage
    #[arg(long, default_value_t = 1)]
    pub min_5h: u32,

    /// Preview the selected account without switching
    #[arg(long)]
    pub dry_run: bool,

    /// Output selection details as JSON
    #[arg(long)]
    pub json: bool,

    /// Force live quota refresh before selecting
    #[arg(long)]
    pub refresh: bool,
}

/// Ranked candidate returned by auto-selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectedAccount {
    pub email: String,
    pub is_active: bool,
    pub pool: PoolSelector,
    pub week_percent: u32,
    pub five_h_percent: u32,
    pub week_reset: String,
    pub week_reset_in: String,
    pub five_h_reset: Option<String>,
    pub five_h_reset_in: Option<String>,
    #[serde(skip)]
    week_reset_dt: DateTime<Utc>,
    #[serde(skip)]
    five_h_reset_dt: Option<DateTime<Utc>>,
}

/// Sorting mode for the Accounts table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    /// Highest remaining quota percentage first (default).
    #[default]
    Quota,
    /// Soonest expiring eligible weekly quota first.
    SoonestReset,
}

impl SortMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Quota => Self::SoonestReset,
            Self::SoonestReset => Self::Quota,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Quota => "Highest Quota",
            Self::SoonestReset => "Soonest Weekly Reset",
        }
    }
}

fn parse_rfc3339_utc(iso: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(iso)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

fn evaluate_pool(
    acc: &AccountInfo,
    quota: &AccountQuotaInfo,
    pool: PoolSelector,
    criteria: &SelectCriteria,
    now: DateTime<Utc>,
) -> Option<SelectedAccount> {
    let (week_pct, five_h_pct, week_reset, five_h_reset) = match pool {
        PoolSelector::Gemini => (
            quota.gemini_week_percent?,
            quota.gemini_window_percent.or(quota.gemini_percent)?,
            quota.gemini_week_reset.as_deref()?,
            quota.gemini_5h_reset.as_deref(),
        ),
        PoolSelector::Claude => {
            if !quota.has_claude_quota() {
                return None;
            }
            (
                quota.claude_week_percent?,
                quota.claude_window_percent.or(quota.claude_percent)?,
                quota.claude_week_reset.as_deref()?,
                quota.claude_5h_reset.as_deref(),
            )
        }
        PoolSelector::Any => return None,
    };

    if week_pct <= criteria.min_week || five_h_pct <= criteria.min_5h {
        return None;
    }

    let week_reset_dt = parse_rfc3339_utc(week_reset)?;
    if week_reset_dt <= now {
        return None;
    }

    let five_h_reset_dt = five_h_reset.and_then(parse_rfc3339_utc);
    let five_h_reset_in = five_h_reset
        .map(format_reset_countdown)
        .filter(|s| !s.is_empty());

    Some(SelectedAccount {
        email: acc.email.clone(),
        is_active: acc.is_active,
        pool,
        week_percent: week_pct,
        five_h_percent: five_h_pct,
        week_reset: week_reset.to_string(),
        week_reset_in: format_reset_countdown(week_reset),
        five_h_reset: five_h_reset.map(str::to_string),
        five_h_reset_in,
        week_reset_dt,
        five_h_reset_dt,
    })
}

fn best_candidate_for_account(
    acc: &AccountInfo,
    criteria: &SelectCriteria,
    now: DateTime<Utc>,
) -> Option<SelectedAccount> {
    let quota = acc.quota.as_ref()?;
    match criteria.pool {
        PoolSelector::Gemini | PoolSelector::Claude => {
            evaluate_pool(acc, quota, criteria.pool, criteria, now)
        }
        PoolSelector::Any => {
            let mut candidates = Vec::with_capacity(2);
            if let Some(c) = evaluate_pool(acc, quota, PoolSelector::Gemini, criteria, now) {
                candidates.push(c);
            }
            if let Some(c) = evaluate_pool(acc, quota, PoolSelector::Claude, criteria, now) {
                candidates.push(c);
            }
            candidates.sort_by(compare_candidates);
            candidates.into_iter().next()
        }
    }
}

fn compare_candidates(a: &SelectedAccount, b: &SelectedAccount) -> std::cmp::Ordering {
    a.week_reset_dt
        .cmp(&b.week_reset_dt)
        .then_with(|| a.five_h_reset_dt.cmp(&b.five_h_reset_dt))
        .then_with(|| b.week_percent.cmp(&a.week_percent))
        .then_with(|| b.five_h_percent.cmp(&a.five_h_percent))
        .then_with(|| a.email.cmp(&b.email))
}

/// Returns all eligible accounts ranked from soonest expiring weekly reset to latest.
pub fn rank_eligible_accounts(
    accounts: &[AccountInfo],
    criteria: &SelectCriteria,
    now: DateTime<Utc>,
) -> Vec<SelectedAccount> {
    let mut ranked: Vec<SelectedAccount> = accounts
        .iter()
        .filter_map(|acc| best_candidate_for_account(acc, criteria, now))
        .collect();
    ranked.sort_by(compare_candidates);
    ranked
}

/// Selects the single best account whose weekly quota expires soonest while meeting thresholds.
pub fn select_best_account(
    accounts: &[AccountInfo],
    criteria: &SelectCriteria,
    now: DateTime<Utc>,
) -> Option<SelectedAccount> {
    rank_eligible_accounts(accounts, criteria, now)
        .into_iter()
        .next()
}

/// Sorts an account slice in place using the chosen TUI `SortMode`.
pub fn sort_accounts(accounts: &mut [AccountInfo], mode: SortMode) {
    match mode {
        SortMode::Quota => {
            accounts.sort_by(|a, b| {
                let pct_a = max_quota_percent(a);
                let pct_b = max_quota_percent(b);
                pct_b.cmp(&pct_a).then_with(|| a.email.cmp(&b.email))
            });
        }
        SortMode::SoonestReset => {
            let criteria = SelectCriteria::default();
            let now = Utc::now();
            accounts.sort_by(|a, b| {
                let ca = best_candidate_for_account(a, &criteria, now);
                let cb = best_candidate_for_account(b, &criteria, now);
                match (ca, cb) {
                    (Some(x), Some(y)) => compare_candidates(&x, &y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => max_quota_percent(b)
                        .cmp(&max_quota_percent(a))
                        .then_with(|| a.email.cmp(&b.email)),
                }
            });
        }
    }
}

fn max_quota_percent(account: &AccountInfo) -> u32 {
    account
        .quota
        .as_ref()
        .map(|q| {
            q.gemini_percent
                .unwrap_or(0)
                .max(q.claude_percent.unwrap_or(0))
        })
        .unwrap_or(0)
}

#[derive(Serialize)]
struct AutoOutput<'a> {
    selected: &'a SelectedAccount,
    switched: bool,
    dry_run: bool,
}

/// Executes `agym auto`, switching to (or previewing) the soonest-expiring eligible account.
pub fn run_auto_cli(args: &AutoArgs) -> Result<()> {
    let accounts = if args.refresh {
        list_account_infos(true)
    } else {
        list_account_infos_cached()
    };

    let criteria = SelectCriteria {
        min_week: args.min_week,
        min_5h: args.min_5h,
        pool: args.pool,
    };

    let Some(selected) = select_best_account(&accounts, &criteria, Utc::now()) else {
        bail!(
            "No eligible account found (pool: {:?}, requiring weekly > {}% and 5h > {}% with future reset)",
            args.pool,
            args.min_week,
            args.min_5h
        );
    };

    let switched = !args.dry_run && !selected.is_active;
    if switched {
        set_active_account(&selected.email)?;
    }

    if args.json {
        let output = AutoOutput {
            selected: &selected,
            switched,
            dry_run: args.dry_run,
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
        return Ok(());
    }

    let status = if args.dry_run {
        "Would switch to".yellow()
    } else if switched {
        "Switched to".green().bold()
    } else {
        "Already on best account".cyan().bold()
    };
    println!(
        "{status}: {} ({:?} | W: {}% resets in {} | 5h: {}%)",
        selected.email.bold(),
        selected.pool,
        selected.week_percent,
        selected.week_reset_in,
        selected.five_h_percent
    );
    Ok(())
}

#[cfg(test)]
#[path = "select_tests.rs"]
mod tests;
