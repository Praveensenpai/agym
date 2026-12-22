use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn test_prefix_extraction() {
    let email = "user.name@example.com";
    let prefix = email.split('@').next().unwrap_or(email);
    assert_eq!(prefix, "user.name");

    let non_email = "plain_user";
    let prefix_non = non_email.split('@').next().unwrap_or(non_email);
    assert_eq!(prefix_non, "plain_user");
}

#[test]
fn test_get_home_not_empty() {
    let home = get_home();
    assert!(!home.as_os_str().is_empty());
}

#[test]
fn test_account_info_debug_and_clone() {
    let acc = AccountInfo {
        email: "test@domain.com".to_string(),
        is_active: true,
        quota: None,
        file_path: PathBuf::from("/tmp/test@domain.com.json"),
    };
    let cloned = acc.clone();
    assert_eq!(cloned.email, "test@domain.com");
    assert!(cloned.is_active);
    assert_eq!(cloned.file_path, PathBuf::from("/tmp/test@domain.com.json"));
    let debug_str = format!("{:?}", acc);
    assert!(debug_str.contains("test@domain.com"));
}

#[test]
fn test_account_priority_sorting() {
    let mut accounts = [
        AccountInfo {
            email: "b@test.com".to_string(),
            is_active: false,
            quota: Some(AccountQuotaInfo {
                plan_type: None,
                gemini_week_percent: None,
                gemini_window_percent: Some(50),
                gemini_percent: Some(50),
                claude_week_percent: None,
                claude_window_percent: Some(20),
                claude_percent: Some(20),
                top_model_name: None,
                top_model_percent: None,
                fetched_at: 0,
                is_fresh: false,
                plan_checked: true,
                gemini_week_reset: None,
                gemini_5h_reset: None,
                claude_week_reset: None,
                claude_5h_reset: None,
            }),
            file_path: PathBuf::new(),
        },
        AccountInfo {
            email: "a@test.com".to_string(),
            is_active: false,
            quota: Some(AccountQuotaInfo {
                plan_type: None,
                gemini_week_percent: None,
                gemini_window_percent: Some(90),
                gemini_percent: Some(90),
                claude_week_percent: None,
                claude_window_percent: Some(10),
                claude_percent: Some(10),
                top_model_name: None,
                top_model_percent: None,
                fetched_at: 0,
                is_fresh: false,
                plan_checked: true,
                gemini_week_reset: None,
                gemini_5h_reset: None,
                claude_week_reset: None,
                claude_5h_reset: None,
            }),
            file_path: PathBuf::new(),
        },
        AccountInfo {
            email: "c@test.com".to_string(),
            is_active: false,
            quota: None,
            file_path: PathBuf::new(),
        },
    ];

    accounts.sort_by(|a, b| {
        let pct_a = account_quota_priority(a);
        let pct_b = account_quota_priority(b);
        pct_b.cmp(&pct_a).then_with(|| a.email.cmp(&b.email))
    });

    assert_eq!(accounts[0].email, "a@test.com");
    assert_eq!(accounts[1].email, "b@test.com");
    assert_eq!(accounts[2].email, "c@test.com");
}

fn sample_quota(gemini_pct: u32, fetched_at: u64) -> AccountQuotaInfo {
    AccountQuotaInfo {
        plan_type: Some("Pro".to_string()),
        gemini_week_percent: Some(gemini_pct),
        gemini_window_percent: Some(gemini_pct),
        gemini_percent: Some(gemini_pct),
        claude_week_percent: Some(100),
        claude_window_percent: Some(100),
        claude_percent: Some(100),
        top_model_name: Some("Gemini".to_string()),
        top_model_percent: Some(gemini_pct),
        fetched_at,
        is_fresh: false,
        plan_checked: true,
        gemini_week_reset: None,
        gemini_5h_reset: None,
        claude_week_reset: None,
        claude_5h_reset: None,
    }
}

#[test]
fn test_list_account_infos_in_dir_marks_active_from_resolved_email() {
    let tmp = std::env::temp_dir().join(format!("agym_store_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("create temp account dir");

    fs::write(tmp.join("alpha@gmail.com.json"), "{}").expect("write alpha");
    fs::write(tmp.join("beta@gmail.com.json"), "{}").expect("write beta");
    fs::write(tmp.join(".quota_cache.json"), "{}").expect("write hidden file");

    let mut cache = HashMap::new();
    cache.insert("alpha@gmail.com".to_string(), sample_quota(100, u64::MAX));
    cache.insert("beta@gmail.com".to_string(), sample_quota(50, u64::MAX));

    let accounts = list_account_infos_in_dir(
        &tmp,
        |stem, _| cache.get(stem).cloned(),
        Some("BETA@gmail.com"),
    );

    assert_eq!(accounts.len(), 2);
    assert_eq!(accounts[0].email, "alpha@gmail.com");
    assert!(!accounts[0].is_active);
    assert_eq!(accounts[1].email, "beta@gmail.com");
    assert!(accounts[1].is_active);

    let none_active = list_account_infos_in_dir(&tmp, |stem, _| cache.get(stem).cloned(), None);
    assert!(none_active.iter().all(|a| !a.is_active));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_cached_quota_in_map_filters_expired_entries() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let mut cache = HashMap::new();
    cache.insert("fresh@gmail.com".to_string(), sample_quota(88, now));
    cache.insert(
        "stale@gmail.com".to_string(),
        sample_quota(12, now.saturating_sub(3600)),
    );

    let fresh = cached_quota_in_map(cache.clone(), "fresh");
    assert_eq!(fresh.and_then(|q| q.gemini_percent), Some(88));
    assert_eq!(cached_quota_in_map(cache, "stale"), None);
}
