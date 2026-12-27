use super::*;

fn base_quota() -> AccountQuotaInfo {
    AccountQuotaInfo {
        plan_type: Some("Pro".to_string()),
        gemini_week_percent: Some(50),
        gemini_window_percent: Some(80),
        gemini_percent: Some(80),
        claude_week_percent: None,
        claude_window_percent: None,
        claude_percent: None,
        top_model_name: Some("Gemini".to_string()),
        top_model_percent: Some(80),
        fetched_at: 0,
        is_fresh: false,
        plan_checked: true,
        gemini_week_reset: None,
        gemini_5h_reset: None,
        claude_week_reset: None,
        claude_5h_reset: None,
    }
}

fn future_iso(minutes: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::minutes(minutes)).to_rfc3339()
}

#[test]
fn test_reset_countdown_uses_weekly_when_weekly_zero() {
    let q = AccountQuotaInfo {
        gemini_week_percent: Some(0),
        gemini_week_reset: Some(future_iso(24 * 60 + 120)),
        gemini_5h_reset: Some(future_iso(60)),
        ..base_quota()
    };
    let (countdown, label) = q.gemini_reset_countdown().expect("countdown present");
    assert_eq!(label, "W");
    assert!(countdown.starts_with("1d "));
    assert!(AccountQuotaInfo::format_next_reset(Some(&q)).starts_with("Gemini W: "));
}

#[test]
fn test_reset_countdown_shows_both_5h_and_weekly_when_available() {
    let q = AccountQuotaInfo {
        gemini_week_percent: Some(40),
        gemini_week_reset: Some(future_iso(24 * 60 * 3 + 120)),
        gemini_5h_reset: Some(future_iso(125)),
        claude_week_percent: Some(70),
        claude_week_reset: Some(future_iso(24 * 60 * 2 + 60)),
        claude_window_percent: Some(90),
        claude_percent: Some(90),
        claude_5h_reset: Some(future_iso(45)),
        ..base_quota()
    };
    let formatted = AccountQuotaInfo::format_next_reset(Some(&q));
    assert!(formatted.contains("Gemini 5h: "), "got: {formatted}");
    assert!(formatted.contains(" · W: 3d "), "got: {formatted}");
    assert!(formatted.contains(" · Claude 5h: "), "got: {formatted}");
    assert!(formatted.contains(" · W: 2d "), "got: {formatted}");
}

#[test]
fn test_reset_countdown_falls_back_to_weekly_without_5h_and_hides_missing_claude() {
    let q = AccountQuotaInfo {
        gemini_week_reset: Some(future_iso(24 * 60 * 2 + 5)),
        gemini_5h_reset: None,
        claude_week_reset: Some(future_iso(24 * 60)),
        ..base_quota()
    };
    let formatted = AccountQuotaInfo::format_next_reset(Some(&q));
    assert!(formatted.starts_with("Gemini W: "), "got: {formatted}");
    assert!(!formatted.contains("Claude"), "got: {formatted}");
}

#[test]
fn test_reset_countdown_edge_cases() {
    assert_eq!(AccountQuotaInfo::format_next_reset(None), "");
    assert_eq!(
        AccountQuotaInfo::format_next_reset(Some(&base_quota())),
        "--"
    );
    assert_eq!(format_reset_countdown("not-a-timestamp"), "");
    assert_eq!(format_reset_countdown(&future_iso(-5)), "<1m");
}
