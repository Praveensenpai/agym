use super::*;
use std::path::PathBuf;

fn make_account(
    email: &str,
    gemini_week: Option<u32>,
    gemini_5h: Option<u32>,
    week_reset_mins: Option<i64>,
    five_h_reset_mins: Option<i64>,
    now: DateTime<Utc>,
) -> AccountInfo {
    let iso = |mins: i64| (now + chrono::Duration::minutes(mins)).to_rfc3339();
    AccountInfo {
        email: email.to_string(),
        is_active: false,
        file_path: PathBuf::from(format!("/tmp/{email}.json")),
        quota: Some(AccountQuotaInfo {
            plan_type: Some("Pro".to_string()),
            gemini_week_percent: gemini_week,
            gemini_window_percent: gemini_5h,
            gemini_percent: gemini_5h,
            claude_week_percent: None,
            claude_window_percent: None,
            claude_percent: None,
            top_model_name: Some("Gemini".to_string()),
            top_model_percent: gemini_5h,
            fetched_at: 0,
            is_fresh: false,
            plan_checked: true,
            gemini_week_reset: week_reset_mins.map(iso),
            gemini_5h_reset: five_h_reset_mins.map(iso),
            claude_week_reset: None,
            claude_5h_reset: None,
        }),
    }
}

#[test]
fn test_selects_soonest_weekly_reset_over_higher_percent() {
    let now = Utc::now();
    let accounts = vec![
        make_account(
            "later@a.com",
            Some(98),
            Some(100),
            Some(4000),
            Some(300),
            now,
        ),
        make_account(
            "sooner@a.com",
            Some(92),
            Some(99),
            Some(570),
            Some(300),
            now,
        ),
        make_account("mid@a.com", Some(74), Some(100), Some(2000), Some(300), now),
    ];
    let best = select_best_account(&accounts, &SelectCriteria::default(), now)
        .expect("should select sooner@a.com");
    assert_eq!(best.email, "sooner@a.com");
    assert_eq!(best.pool, PoolSelector::Gemini);
}

#[test]
fn test_strict_greater_than_one_percent_for_both_windows() {
    let now = Utc::now();
    let accounts = vec![
        make_account("zero-w@a.com", Some(0), Some(90), Some(60), Some(30), now),
        make_account("one-w@a.com", Some(1), Some(90), Some(70), Some(30), now),
        make_account("one-h@a.com", Some(80), Some(1), Some(80), Some(30), now),
        make_account("two-both@a.com", Some(2), Some(2), Some(500), Some(30), now),
    ];
    let best = select_best_account(&accounts, &SelectCriteria::default(), now)
        .expect("should select two-both@a.com");
    assert_eq!(best.email, "two-both@a.com");
}

#[test]
fn test_skips_stale_week_reset_timestamps() {
    let now = Utc::now();
    let accounts = vec![
        make_account("stale@a.com", Some(90), Some(90), Some(-10), Some(30), now),
        make_account("now@a.com", Some(90), Some(90), Some(0), Some(30), now),
        make_account("fresh@a.com", Some(50), Some(50), Some(120), Some(30), now),
    ];
    let best = select_best_account(&accounts, &SelectCriteria::default(), now)
        .expect("should skip stale timestamps");
    assert_eq!(best.email, "fresh@a.com");
}

#[test]
fn test_returns_none_when_no_eligible_account() {
    let now = Utc::now();
    let accounts = vec![
        make_account("low-w@a.com", Some(1), Some(100), Some(120), Some(30), now),
        make_account("low-h@a.com", Some(100), Some(1), Some(120), Some(30), now),
    ];
    assert!(select_best_account(&accounts, &SelectCriteria::default(), now).is_none());
}

#[test]
fn test_pool_selector_any_picks_soonest_pool_with_claude() {
    let now = Utc::now();
    let mut acc = make_account("dual@a.com", Some(80), Some(80), Some(1000), Some(60), now);
    if let Some(ref mut q) = acc.quota {
        q.claude_week_percent = Some(50);
        q.claude_window_percent = Some(40);
        q.claude_percent = Some(40);
        q.claude_week_reset = Some((now + chrono::Duration::minutes(200)).to_rfc3339());
        q.claude_5h_reset = Some((now + chrono::Duration::minutes(30)).to_rfc3339());
    }
    let criteria = SelectCriteria {
        pool: PoolSelector::Any,
        ..SelectCriteria::default()
    };
    let best = select_best_account(&[acc], &criteria, now).expect("should pick claude");
    assert_eq!(best.pool, PoolSelector::Claude);
}

#[test]
fn test_sort_mode_soonest_reset_places_eligible_first() {
    let now = Utc::now();
    let mut accounts = vec![
        make_account(
            "later@a.com",
            Some(98),
            Some(100),
            Some(4000),
            Some(300),
            now,
        ),
        make_account(
            "exhausted@a.com",
            Some(0),
            Some(100),
            Some(30),
            Some(30),
            now,
        ),
        make_account("sooner@a.com", Some(50), Some(50), Some(120), Some(30), now),
    ];
    sort_accounts(&mut accounts, SortMode::SoonestReset);
    assert_eq!(accounts[0].email, "sooner@a.com");
    assert_eq!(accounts[1].email, "later@a.com");
    assert_eq!(accounts[2].email, "exhausted@a.com");
}
