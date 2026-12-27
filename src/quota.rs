use anyhow::Result;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub mod cli;
mod client;
mod parse;

use client::fetch_quota_live;

const CACHE_TTL_SECONDS: u64 = 300; // 5 minutes

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountQuotaInfo {
    #[serde(default)]
    pub plan_type: Option<String>,
    #[serde(default)]
    pub gemini_week_percent: Option<u32>,
    #[serde(default)]
    pub gemini_window_percent: Option<u32>,
    #[serde(default)]
    pub gemini_percent: Option<u32>,
    #[serde(default)]
    pub claude_week_percent: Option<u32>,
    #[serde(default)]
    pub claude_window_percent: Option<u32>,
    #[serde(default)]
    pub claude_percent: Option<u32>,
    #[serde(default)]
    pub top_model_name: Option<String>,
    #[serde(default)]
    pub top_model_percent: Option<u32>,
    #[serde(default)]
    pub fetched_at: u64,
    #[serde(skip)]
    pub is_fresh: bool,
    #[serde(default)]
    pub plan_checked: bool,
    #[serde(default)]
    pub gemini_week_reset: Option<String>,
    #[serde(default)]
    pub gemini_5h_reset: Option<String>,
    #[serde(default)]
    pub claude_week_reset: Option<String>,
    #[serde(default)]
    pub claude_5h_reset: Option<String>,
}

/// Formats a reset ISO timestamp as a compact countdown (e.g. "4d 19h", "4h 20m", "12m", "<1m").
pub fn format_reset_countdown(reset_iso: &str) -> String {
    let Ok(dt) = chrono::DateTime::parse_from_rfc3339(reset_iso) else {
        return String::new();
    };
    let now = chrono::Utc::now();
    let target = dt.with_timezone(&chrono::Utc);
    let dur = target.signed_duration_since(now);
    let total_minutes = dur.num_minutes();
    if total_minutes <= 0 {
        return "<1m".to_string();
    }
    let days = total_minutes / (24 * 60);
    let hours = (total_minutes % (24 * 60)) / 60;
    let minutes = total_minutes % 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

/// Selects the active reset countdown and window label ("W" or "5h") for a quota pool.
fn reset_countdown_for(
    week_percent: Option<u32>,
    week_reset: Option<&str>,
    five_h_reset: Option<&str>,
) -> Option<(String, &'static str)> {
    let (reset, label) = if week_percent == Some(0) {
        (week_reset, "W")
    } else if let Some(five_h) = five_h_reset {
        (Some(five_h), "5h")
    } else {
        (week_reset, "W")
    };
    let formatted = format_reset_countdown(reset?);
    if formatted.is_empty() {
        None
    } else {
        Some((formatted, label))
    }
}

/// Formats both 5h and weekly reset countdowns for a quota pool.
/// Collapses to weekly-only when weekly quota is 0%.
fn format_pool_reset(
    pool: &str,
    week_percent: Option<u32>,
    week_reset: Option<&str>,
    five_h_reset: Option<&str>,
) -> Option<String> {
    if week_percent == Some(0) {
        let wc = format_reset_countdown(week_reset?);
        return (!wc.is_empty()).then(|| format!("{pool} W: {wc}"));
    }
    let five_h = five_h_reset
        .map(format_reset_countdown)
        .filter(|s| !s.is_empty());
    let week = week_reset
        .map(format_reset_countdown)
        .filter(|s| !s.is_empty());
    match (five_h, week) {
        (Some(h), Some(w)) => Some(format!("{pool} 5h: {h} · W: {w}")),
        (Some(h), None) => Some(format!("{pool} 5h: {h}")),
        (None, Some(w)) => Some(format!("{pool} W: {w}")),
        (None, None) => None,
    }
}

impl AccountQuotaInfo {
    /// Returns the next reset countdown and its window label for Gemini quota.
    /// If weekly is 0%, shows weekly reset ("W"); otherwise shows 5h reset ("5h").
    pub fn gemini_reset_countdown(&self) -> Option<(String, &'static str)> {
        reset_countdown_for(
            self.gemini_week_percent,
            self.gemini_week_reset.as_deref(),
            self.gemini_5h_reset.as_deref(),
        )
    }

    /// Returns the next reset countdown and its window label for Claude quota.
    /// If weekly is 0%, shows weekly reset ("W"); otherwise shows 5h reset ("5h").
    pub fn claude_reset_countdown(&self) -> Option<(String, &'static str)> {
        reset_countdown_for(
            self.claude_week_percent,
            self.claude_week_reset.as_deref(),
            self.claude_5h_reset.as_deref(),
        )
    }

    /// Formats the next reset countdown display string for the accounts table.
    /// Shows both 5h and weekly countdowns when available (e.g.
    /// "Gemini 5h: 4h 20m · W: 4d 19h"), or weekly-only when weekly is 0%.
    pub fn format_next_reset(quota: Option<&AccountQuotaInfo>) -> String {
        let Some(q) = quota else {
            return String::new();
        };
        let mut parts = Vec::new();
        if let Some(gemini) = format_pool_reset(
            "Gemini",
            q.gemini_week_percent,
            q.gemini_week_reset.as_deref(),
            q.gemini_5h_reset.as_deref(),
        ) {
            parts.push(gemini);
        }
        if q.has_claude_quota() {
            if let Some(claude) = format_pool_reset(
                "Claude",
                q.claude_week_percent,
                q.claude_week_reset.as_deref(),
                q.claude_5h_reset.as_deref(),
            ) {
                parts.push(claude);
            }
        }
        if parts.is_empty() {
            "--".to_string()
        } else {
            parts.join(" · ")
        }
    }

    pub fn display_badge(&self) -> String {
        let parts: Vec<String> = [
            format_model_badge(
                "Gemini",
                self.gemini_week_percent,
                self.gemini_window_percent,
                self.gemini_percent,
            ),
            if self.has_claude_quota() {
                format_model_badge(
                    "Claude",
                    self.claude_week_percent,
                    self.claude_window_percent,
                    self.claude_percent,
                )
            } else {
                None
            },
        ]
        .into_iter()
        .flatten()
        .collect();
        if !parts.is_empty() {
            return format!("[{}]", parts.join(" | "));
        }
        match (&self.top_model_name, self.top_model_percent) {
            (Some(name), Some(pct)) => format!("[{} {}% left]", name, pct),
            _ => "[quota unavailable]".to_string(),
        }
    }

    pub fn has_claude_quota(&self) -> bool {
        self.claude_week_percent.is_some()
            || self.claude_window_percent.is_some()
            || self.claude_percent.is_some()
    }

    pub fn is_exhausted(&self) -> bool {
        let gemini_zero = self.gemini_week_percent == Some(0) || self.gemini_percent == Some(0);
        let claude_zero = !self.has_claude_quota()
            || self.claude_week_percent == Some(0)
            || self.claude_percent == Some(0);
        gemini_zero && claude_zero
    }

    pub fn is_expired(&self) -> bool {
        if !self.plan_checked {
            return true;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        now.saturating_sub(self.fetched_at) > CACHE_TTL_SECONDS
    }

    pub fn formatted_time(&self) -> String {
        let naive = DateTime::from_timestamp(self.fetched_at as i64, 0);
        match naive {
            Some(utc) => {
                let local: DateTime<Local> = DateTime::from(utc);
                local.format("%Y-%m-%d %H:%M:%S").to_string()
            }
            None => "unknown time".to_string(),
        }
    }
}

fn format_model_badge(
    label: &str,
    week: Option<u32>,
    window: Option<u32>,
    percent: Option<u32>,
) -> Option<String> {
    match (week, window.or(percent)) {
        (Some(0), _) => Some(format!("{label}: 0%(W)")),
        (Some(w), Some(h)) => Some(format!("{label}: {w}%(W) {h}%(5h)")),
        (Some(w), None) => Some(format!("{label}: {w}%(W)")),
        (None, Some(h)) => Some(format!("{label}: {h}%")),
        (None, None) => None,
    }
}

pub fn get_cache_file_path() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    Some(home.join(".gemini-accounts").join(".quota_cache.json"))
}

pub fn load_quota_cache() -> HashMap<String, AccountQuotaInfo> {
    let path = match get_cache_file_path() {
        Some(p) => p,
        None => return HashMap::new(),
    };
    if !path.exists() {
        return HashMap::new();
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

pub fn save_quota_cache(cache: &HashMap<String, AccountQuotaInfo>) {
    if let Some(path) = get_cache_file_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(content) = serde_json::to_string_pretty(cache) {
            let _ = fs::write(path, content);
        }
    }
}

pub fn clear_quota_cache() {
    if let Some(path) = get_cache_file_path() {
        let _ = fs::remove_file(path);
    }
}

pub fn fetch_quota_cached(
    account_key: &str,
    auth_path: &Path,
    no_cache: bool,
) -> Result<AccountQuotaInfo> {
    let mut cache = load_quota_cache();
    if !no_cache {
        if let Some(mut cached) = cache.get(account_key).cloned() {
            if !cached.is_expired() {
                cached.is_fresh = false;
                return Ok(cached);
            }
        }
    }
    let mut quota = fetch_quota_live(auth_path)?;
    quota.is_fresh = true;
    cache.insert(account_key.to_string(), quota.clone());
    save_quota_cache(&cache);
    Ok(quota)
}

#[cfg(test)]
#[path = "quota_tests.rs"]
mod tests;
