//! Adversarial Empirical Challenge Suite for Milestone 2: Filtering & Presentation.

use super::m2_fixtures::account::AccountInfo;
use super::m2_fixtures::quota::AccountQuotaInfo;
use super::m2_fixtures::session::{format_bytes, SessionInfo};
use super::m2_fixtures::widgets::quota::quota_color;
use super::m2_fixtures::widgets::*;
use super::m2_fixtures::{make_test_account, make_test_session};
use std::time::Duration;

#[test]
fn test_adv_matches_filter_empty_and_whitespace() {
    assert!(matches_filter("", ""));
    assert!(matches_filter("", "alice@gmail.com"));
    assert!(matches_filter("   ", "alice@gmail.com"));
    assert!(matches_filter("\t\r\n  \t", "alice@gmail.com"));
    assert!(!matches_filter("something", ""));
}

#[test]
fn test_adv_matches_filter_regex_metacharacters() {
    assert!(matches_filter(".*", "user.*@company.org"));
    assert!(matches_filter("(1)+2", "file(1)+2[3]?^$4.json"));
    assert!(matches_filter("[3]?", "file(1)+2[3]?^$4.json"));
    assert!(matches_filter("^$4", "file(1)+2[3]?^$4.json"));
    assert!(matches_filter("\\to\\", "path\\to\\file"));
    assert!(matches_filter("|claude|", "model|claude|gemini"));
    assert!(matches_filter("{placeholder}", "{placeholder}"));

    for q in [
        "[a-z",
        "(unclosed",
        "*target",
        "+plus",
        "?q",
        "\\",
        "^",
        "$",
    ] {
        let _ = matches_filter(q, "target_string_with_symbols_*+?^$|()[]\\");
    }
}

#[test]
fn test_adv_matches_filter_unicode_and_emojis() {
    assert!(matches_filter("🚀", "Project 🚀 Launch session"));
    assert!(matches_filter("🤖", "🤖 AGYM account"));
    assert!(matches_filter("🎉", "Celebration 🎉 party"));
    assert!(!matches_filter("🔥", "Project 🚀 Launch session"));

    assert!(matches_filter("MÜLLER", "müller@firma.de"));
    assert!(matches_filter("müller", "MÜLLER@FIRMA.DE"));
    assert!(matches_filter("café", "Visit CAFÉ in Paris"));
    assert!(matches_filter("привет", "Сообщение: ПРИВЕТ МИР"));
    assert!(matches_filter("日本語", "これは日本語のテストです"));
    assert!(matches_filter("한국어", "안녕하세요 한국어 지원"));
    assert!(matches_filter("مرحبا", "رسالة مرحبا بالعالم"));
    assert!(matches_filter("שלום", "טקסט שלום עולם"));
}

#[test]
fn test_adv_matches_filter_injections_and_control_chars() {
    let target = "admin@database.internal.corp";
    assert!(!matches_filter("'; DROP TABLE accounts; --", target));
    assert!(matches_filter("admin", "admin'; DROP TABLE accounts; --"));
    assert!(matches_filter("\u{200B}", "zero\u{200B}width"));
    assert!(!matches_filter("\u{0000}", target));
}

#[test]
fn test_adv_filter_account_indices_comprehensive() {
    let accounts = vec![
        make_test_account("alice.developer@gemini.corp", true),
        make_test_account("bob.tester@antigravity.io", false),
        make_test_account("charlie.manager@gemini.corp", false),
        make_test_account("dave.secops@antigravity.io", false),
        make_test_account("eve.researcher@gemini.corp", false),
        make_test_account("francis.cjk.日本語@tokyo.jp", false),
        make_test_account("george.emoji.🚀@orbit.space", false),
    ];

    assert_eq!(
        filter_account_indices(&accounts, ""),
        vec![0, 1, 2, 3, 4, 5, 6]
    );
    assert_eq!(
        filter_account_indices(&accounts, "   "),
        vec![0, 1, 2, 3, 4, 5, 6]
    );
    assert_eq!(
        filter_account_indices(&accounts, "gemini.corp"),
        vec![0, 2, 4]
    );
    assert_eq!(
        filter_account_indices(&accounts, "ANTIGRAVITY.IO"),
        vec![1, 3]
    );
    assert_eq!(filter_account_indices(&accounts, "日本語"), vec![5]);
    assert_eq!(filter_account_indices(&accounts, "🚀"), vec![6]);
    assert_eq!(
        filter_account_indices(&accounts, "nonexistent"),
        Vec::<usize>::new()
    );
    let empty: Vec<AccountInfo> = Vec::new();
    assert_eq!(filter_account_indices(&empty, "alice"), Vec::<usize>::new());
}

#[test]
fn test_adv_filter_session_indices_multi_field_matching() {
    let sessions = vec![
        make_test_session("cid-01-auth-refactor", "01-auth", "Refactor OAuth keyring"),
        make_test_session(
            "cid-02-ui-modularization",
            "02-ui",
            "Split monolithic ui.rs",
        ),
        make_test_session(
            "cid-03-sqlite-migration",
            "03-sqlite",
            "Sync active profile",
        ),
        make_test_session(
            "cid-04-cjk-support",
            "04-cjk",
            "Transcripts: 日本語と한국어",
        ),
        make_test_session("cid-05-emoji-rocket", "05-🚀", "Add rocket 🚀 emoji"),
    ];

    assert_eq!(filter_session_indices(&sessions, "cid-01"), vec![0]);
    assert_eq!(filter_session_indices(&sessions, "CID-03"), vec![2]);
    assert_eq!(filter_session_indices(&sessions, "05-🚀"), vec![4]);
    assert_eq!(filter_session_indices(&sessions, "monolithic"), vec![1]);
    assert_eq!(filter_session_indices(&sessions, "日本語"), vec![3]);
    assert_eq!(filter_session_indices(&sessions, ""), vec![0, 1, 2, 3, 4]);
    assert_eq!(
        filter_session_indices(&sessions, "nonexistent"),
        Vec::<usize>::new()
    );
    let empty: Vec<SessionInfo> = Vec::new();
    assert_eq!(filter_session_indices(&empty, "auth"), Vec::<usize>::new());
}

#[test]
fn test_adv_high_volume_filtering_stress() {
    let accounts: Vec<AccountInfo> = (0..10_000)
        .map(|i| {
            let domain = match i % 3 {
                0 => "gemini.corp",
                1 => "antigravity.io",
                _ => "external.net",
            };
            make_test_account(&format!("user_{i:05}@{domain}"), i == 0)
        })
        .collect();

    let gemini_matches = filter_account_indices(&accounts, "gemini.corp");
    assert_eq!(gemini_matches.len(), 3334);
    assert_eq!(gemini_matches[0], 0);
    assert_eq!(gemini_matches[1], 3);
    assert_eq!(filter_account_indices(&accounts, "user_09999"), vec![9999]);
    assert_eq!(next_index(Some(3333), gemini_matches.len()), 0);
    assert_eq!(prev_index(Some(0), gemini_matches.len()), 3333);
}

#[test]
fn test_adv_bytes_and_quota_colors() {
    assert_eq!(format_bytes(0), "0B");
    assert_eq!(format_bytes(1023), "1023B");
    assert_eq!(format_bytes(1024), "1.0KB");
    assert_eq!(format_bytes(1024 * 1024), "1.0MB");
    assert_eq!(format_bytes(u64::MAX), "17592186044416.0MB");

    assert_eq!(quota_color(100), ratatui::style::Color::Green);
    assert_eq!(quota_color(50), ratatui::style::Color::Green);
    assert_eq!(quota_color(49), ratatui::style::Color::Yellow);
    assert_eq!(quota_color(20), ratatui::style::Color::Yellow);
    assert_eq!(quota_color(19), ratatui::style::Color::Red);
    assert_eq!(quota_color(0), ratatui::style::Color::Red);
    assert_eq!(account_status_label(true), STATUS_ACTIVE_BADGE);
    assert_eq!(account_status_label(false), STATUS_INACTIVE_BADGE);
}

#[test]
fn test_adv_badges_headers_and_detail() {
    assert_eq!(format_quota_badge(None), "[quota unavailable]");
    let quota_full = AccountQuotaInfo {
        plan_type: Some("Pro".to_string()),
        gemini_week_percent: None,
        gemini_window_percent: None,
        gemini_percent: Some(90),
        claude_week_percent: None,
        claude_window_percent: None,
        claude_percent: Some(75),
        top_model_name: Some("gemini-1.5-pro".to_string()),
        top_model_percent: Some(90),
        fetched_at: 1700000000,
        is_fresh: true,
        plan_checked: true,
        gemini_week_reset: None,
        gemini_5h_reset: None,
        claude_week_reset: None,
        claude_5h_reset: None,
    };
    assert_eq!(
        format_quota_badge(Some(&quota_full)),
        "[Gemini: 90% | Claude: 75%]"
    );
    assert_eq!(
        format_accounts_header(5, "alice@gemini.corp", true),
        " 🤖 AGYM — Antigravity Accounts (5) | Active: alice@gemini.corp | Refreshing... ⏳"
    );
    assert_eq!(
        format_sessions_header(0, "   "),
        " 💬 AGYM — Session Explorer (0) | Filter: None"
    );
    let sess = make_test_session("cid-999", "999", "Summary text");
    assert!(format_session_detail(Some(&sess)).contains("ID: cid-999"));
    assert_eq!(format_session_detail(None), "No session selected.");
}

#[test]
fn test_adv_constants_and_resume_overlay_helpers() {
    assert_eq!(REFRESH_COOLDOWN_SECS, 15);
    assert_eq!(REFRESH_COOLDOWN, Duration::from_secs(15));
    assert_eq!(COOLDOWN_DISPLAY_DURATION, Duration::from_secs(3));
    assert_eq!(EVENT_POLL_TIMEOUT, Duration::from_millis(50));
    for help in [
        HELP_ACCOUNTS_DEFAULT,
        HELP_ACCOUNTS_REFRESHING,
        HELP_ACCOUNTS_ALREADY_RUNNING,
        HELP_SESSIONS_DEFAULT,
        HELP_SESSIONS_SEARCHING,
        HELP_SESSIONS_SCANNING,
        HELP_SESSIONS_LOADING_MORE,
        HELP_SESSIONS_LOADING_ALL,
        HELP_SESSIONS_REFRESHING,
        HELP_SESSIONS_CONFIRM,
        HELP_ACCOUNTS_UPDATE,
        TITLE_SESSION_CONFIRM,
    ] {
        assert!(!help.is_empty());
    }
    assert_eq!(TITLE_SESSION_DETAIL, " 🔍 Session Detail Preview ");

    let centered = centered_rect(50, 50, ratatui::layout::Rect::new(0, 0, 100, 40));
    assert_eq!((centered.width, centered.height), (50, 20));
    let sess = make_test_session("cid-999", "999", "Summary text");
    assert!(format_resume_prompt(&sess, "activeuser", None).contains("copy it here and continue"));
    let text: String = format_resume_buttons(0)
        .spans
        .iter()
        .map(|s| s.content.as_ref())
        .collect();
    assert!(text.contains("Switch") && text.contains("Copy & continue") && text.contains("Cancel"));
    assert_eq!(cycle_button_focus(0, true), 1);
    assert_eq!(cycle_button_focus(2, true), 0);
    assert_eq!(cycle_button_focus(0, false), 2);
}
