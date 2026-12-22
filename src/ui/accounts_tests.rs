use super::should_refresh_accounts;
use crate::account::AccountInfo;
use crate::quota::AccountQuotaInfo;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn fresh_account(email: &str, is_active: bool) -> AccountInfo {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    AccountInfo {
        email: email.to_string(),
        is_active,
        quota: Some(AccountQuotaInfo {
            plan_type: None,
            gemini_week_percent: Some(100),
            gemini_window_percent: Some(100),
            gemini_percent: Some(100),
            claude_week_percent: Some(100),
            claude_window_percent: Some(100),
            claude_percent: Some(100),
            top_model_name: None,
            top_model_percent: None,
            fetched_at: now,
            is_fresh: false,
            plan_checked: true,
            gemini_week_reset: None,
            gemini_5h_reset: None,
            claude_week_reset: None,
            claude_5h_reset: None,
        }),
        file_path: PathBuf::from(format!("{email}.json")),
    }
}

#[test]
fn test_should_refresh_accounts_branches() {
    let with_active = vec![
        fresh_account("a@gmail.com", true),
        fresh_account("b@gmail.com", false),
    ];
    assert!(!should_refresh_accounts(&with_active, || panic!(
        "keyring check skipped when active already known"
    )));

    let all_inactive = vec![
        fresh_account("a@gmail.com", false),
        fresh_account("b@gmail.com", false),
    ];
    assert!(should_refresh_accounts(&all_inactive, || true));
    assert!(!should_refresh_accounts(&all_inactive, || false));
    assert!(should_refresh_accounts(&[], || false));
}
