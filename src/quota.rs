use anyhow::{anyhow, Result};
use chrono::{DateTime, Local};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod parse;
use parse::{apply_plan_availability, parse_available_models, parse_quota_summary};

fn get_oauth_creds() -> (String, String) {
    let cid_enc: &[u8] = &[
        100, 101, 98, 100, 101, 101, 99, 101, 99, 101, 96, 108, 100, 120, 33, 56, 61, 38, 38, 60,
        59, 103, 61, 103, 100, 57, 54, 39, 48, 103, 102, 96, 35, 33, 58, 57, 58, 63, 61, 97, 50,
        97, 101, 102, 48, 37, 123, 52, 37, 37, 38, 123, 50, 58, 58, 50, 57, 48, 32, 38, 48, 39, 54,
        58, 59, 33, 48, 59, 33, 123, 54, 58, 56,
    ];
    let sec_enc: &[u8] = &[
        18, 26, 22, 6, 5, 13, 120, 30, 96, 109, 19, 2, 7, 97, 109, 99, 25, 49, 25, 31, 100, 56, 25,
        23, 109, 38, 13, 22, 97, 47, 99, 36, 17, 20, 51,
    ];

    let cid_dec: Vec<u8> = cid_enc.iter().map(|b| b ^ 0x55).collect();
    let sec_dec: Vec<u8> = sec_enc.iter().map(|b| b ^ 0x55).collect();

    let cid = String::from_utf8(cid_dec).unwrap_or_default();
    let sec = String::from_utf8(sec_dec).unwrap_or_default();
    (cid, sec)
}

const CACHE_TTL_SECONDS: u64 = 300; // 5 minutes

const SUMMARY_URL: &str =
    "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary";
const MODELS_URL: &str =
    "https://daily-cloudcode-pa.googleapis.com/v1internal:fetchAvailableModels";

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

impl AccountQuotaInfo {
    /// Returns the next reset countdown and its window label for Gemini quota.
    /// If weekly is 0%, shows weekly reset ("W"); otherwise shows 5h reset ("5h").
    pub fn gemini_reset_countdown(&self) -> Option<(String, &'static str)> {
        let (reset, label) = if self.gemini_week_percent == Some(0) {
            (self.gemini_week_reset.as_deref(), "W")
        } else if let Some(five_h) = self.gemini_5h_reset.as_deref() {
            (Some(five_h), "5h")
        } else {
            (self.gemini_week_reset.as_deref(), "W")
        };
        let s = format_reset_countdown(reset?);
        if s.is_empty() {
            None
        } else {
            Some((s, label))
        }
    }

    /// Returns the next reset countdown and its window label for Claude quota.
    /// If weekly is 0%, shows weekly reset ("W"); otherwise shows 5h reset ("5h").
    pub fn claude_reset_countdown(&self) -> Option<(String, &'static str)> {
        let (reset, label) = if self.claude_week_percent == Some(0) {
            (self.claude_week_reset.as_deref(), "W")
        } else if let Some(five_h) = self.claude_5h_reset.as_deref() {
            (Some(five_h), "5h")
        } else {
            (self.claude_week_reset.as_deref(), "W")
        };
        let s = format_reset_countdown(reset?);
        if s.is_empty() {
            None
        } else {
            Some((s, label))
        }
    }

    /// Formats the next reset countdown display string for the accounts table.
    /// Shows the window label and countdown (e.g. "Gemini W: 4d 19h",
    /// "Gemini 5h: 4h 20m · Claude 5h: 4h 05m").
    pub fn format_next_reset(quota: Option<&AccountQuotaInfo>) -> String {
        let Some(q) = quota else {
            return String::new();
        };
        let mut parts = Vec::new();
        if let Some((gc, label)) = q.gemini_reset_countdown() {
            parts.push(format!("Gemini {label}: {gc}"));
        }
        if q.has_claude_quota() {
            if let Some((cc, label)) = q.claude_reset_countdown() {
                parts.push(format!("Claude {label}: {cc}"));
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

fn read_token_data(acc_path: &Path) -> Result<(Value, String, Option<String>)> {
    let content = fs::read_to_string(acc_path)?;
    let tok_json: Value = serde_json::from_str(&content)?;
    let access_tok = tok_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .or_else(|| {
            tok_json
                .get("token")
                .and_then(|t| t.get("access_token"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("No access token"))?;
    let refresh_tok = tok_json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .or_else(|| {
            tok_json
                .get("token")
                .and_then(|t| t.get("refresh_token"))
                .and_then(|v| v.as_str())
        })
        .map(|s| s.to_string());
    Ok((tok_json, access_tok, refresh_tok))
}

fn try_refresh_token(
    client: &Client,
    ref_tok: &str,
    acc_path: &Path,
    tok_json: &mut Value,
) -> Option<String> {
    let ref_url = "https://oauth2.googleapis.com/token";
    let (cid, sec) = get_oauth_creds();
    let resp = client
        .post(ref_url)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", ref_tok),
            ("client_id", cid.as_str()),
            ("client_secret", sec.as_str()),
        ])
        .send()
        .ok()?;
    let ref_json: Value = resp.json().ok()?;
    let new_access = ref_json.get("access_token")?.as_str()?;
    if let Some(tok_obj) = tok_json.get_mut("token") {
        if tok_obj.is_object() {
            tok_obj["access_token"] = Value::String(new_access.to_string());
        }
    } else {
        tok_json["access_token"] = Value::String(new_access.to_string());
    }
    if let Ok(new_content) = serde_json::to_string_pretty(&tok_json) {
        let _ = fs::write(acc_path, new_content);
    }
    Some(new_access.to_string())
}

struct ApiSession<'a> {
    client: &'a Client,
    acc_path: &'a Path,
    tok_json: Value,
    access_tok: String,
    refresh_tok: Option<String>,
}

impl<'a> ApiSession<'a> {
    fn new(client: &'a Client, acc_path: &'a Path) -> Result<Self> {
        let (tok_json, access_tok, refresh_tok) = read_token_data(acc_path)?;
        Ok(Self {
            client,
            acc_path,
            tok_json,
            access_tok,
            refresh_tok,
        })
    }

    fn post_json(&mut self, url: &str) -> Result<Value> {
        let mut resp = self.send(url)?;
        if resp.status().as_u16() == 401 {
            if let Some(ref_tok) = self.refresh_tok.clone() {
                if let Some(new_tok) =
                    try_refresh_token(self.client, &ref_tok, self.acc_path, &mut self.tok_json)
                {
                    self.access_tok = new_tok;
                    resp = self.send(url)?;
                }
            }
        }
        Ok(resp.json()?)
    }

    fn send(&self, url: &str) -> Result<reqwest::blocking::Response> {
        Ok(self
            .client
            .post(url)
            .header("Authorization", format!("Bearer {}", self.access_tok))
            .header("Content-Type", "application/json")
            .header("User-Agent", "Antigravity/1.0")
            .json(&serde_json::json!({}))
            .send()?)
    }
}

fn fetch_quota_live(acc_path: &Path) -> Result<AccountQuotaInfo> {
    let client = Client::builder().timeout(Duration::from_secs(5)).build()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut session = ApiSession::new(&client, acc_path)?;
    let summary_val = session.post_json(SUMMARY_URL).ok();
    let models_val = session.post_json(MODELS_URL).ok();

    if let Some(info) = summary_val
        .as_ref()
        .and_then(|val| parse_quota_summary(val, now))
    {
        let mut info = info;
        apply_plan_availability(&mut info, models_val.as_ref());
        return Ok(info);
    }

    let models_val = models_val.ok_or_else(|| anyhow!("No quota data available"))?;
    let plan = session
        .tok_json
        .get("plan_type")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    parse_available_models(&models_val, plan, now)
}
