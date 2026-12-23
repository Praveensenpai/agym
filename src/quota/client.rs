//! CloudCode quota API client and OAuth token refresh session.

use super::parse::{apply_plan_availability, parse_available_models, parse_quota_summary};
use super::AccountQuotaInfo;
use anyhow::{anyhow, Result};
use reqwest::blocking::Client;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SUMMARY_URL: &str =
    "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary";
const MODELS_URL: &str =
    "https://daily-cloudcode-pa.googleapis.com/v1internal:fetchAvailableModels";
const TOKEN_REFRESH_URL: &str = "https://oauth2.googleapis.com/token";
const API_TIMEOUT_SECS: u64 = 5;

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

fn read_token_field(tok_json: &Value, field: &str) -> Option<String> {
    tok_json
        .get(field)
        .and_then(Value::as_str)
        .or_else(|| {
            tok_json
                .get("token")
                .and_then(|t| t.get(field))
                .and_then(Value::as_str)
        })
        .map(ToString::to_string)
}

fn read_token_data(acc_path: &Path) -> Result<(Value, String, Option<String>)> {
    let content = fs::read_to_string(acc_path)?;
    let tok_json: Value = serde_json::from_str(&content)?;
    let access_tok =
        read_token_field(&tok_json, "access_token").ok_or_else(|| anyhow!("No access token"))?;
    let refresh_tok = read_token_field(&tok_json, "refresh_token");
    Ok((tok_json, access_tok, refresh_tok))
}

fn try_refresh_token(
    client: &Client,
    ref_tok: &str,
    acc_path: &Path,
    tok_json: &mut Value,
) -> Option<String> {
    let (cid, sec) = get_oauth_creds();
    let resp = client
        .post(TOKEN_REFRESH_URL)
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
    if let Some(tok_obj) = tok_json.get_mut("token").filter(|v| v.is_object()) {
        tok_obj["access_token"] = Value::String(new_access.to_string());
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

pub(super) fn fetch_quota_live(acc_path: &Path) -> Result<AccountQuotaInfo> {
    let client = Client::builder()
        .timeout(Duration::from_secs(API_TIMEOUT_SECS))
        .build()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut session = ApiSession::new(&client, acc_path)?;
    let summary_val = session.post_json(SUMMARY_URL).ok();
    let models_val = session.post_json(MODELS_URL).ok();

    if let Some(mut info) = summary_val
        .as_ref()
        .and_then(|val| parse_quota_summary(val, now))
    {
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
