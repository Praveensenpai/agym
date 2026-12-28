use super::*;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn make_session(cid: &str, account: &str, timestamp: u64, summary: &str) -> SessionInfo {
    SessionInfo {
        cid: cid.to_string(),
        short_cid: cid.get(..8).unwrap_or(cid).to_string(),
        datetime: "2026-12-28 19:00".to_string(),
        timestamp,
        size_bytes: 1024,
        line_count: 10,
        summary: summary.to_string(),
        full_prompt: summary.to_string(),
        account: account.to_string(),
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("agym_search_{tag}_{}_{nanos}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn test_contains_ignore_case_ascii_and_unicode() {
    assert!(contains_ignore_case("Build Urushi shader", "urushi"));
    assert!(contains_ignore_case("URUSHI", "urushi"));
    assert!(!contains_ignore_case("anime4k", "urushi"));
    assert!(contains_ignore_case("日本語テスト", "語テ"));
    assert!(contains_ignore_case("anything", ""));
}

#[test]
fn test_classify_json_line_ignores_structural_keys() {
    let structural = r#"{"step_index":1,"type":"PLANNER_RESPONSE","created_at":"2026-12-28"}"#;
    assert_eq!(classify_json_line(structural, "planner_response"), None);
    assert_eq!(classify_json_line(structural, "created_at"), None);

    let user_line = r#"{"type":"USER_INPUT","content":"<USER_REQUEST>yes urushi</USER_REQUEST>"}"#;
    assert_eq!(
        classify_json_line(user_line, "urushi"),
        Some(MatchTier::UserMessage)
    );

    let tool_line = r#"{"type":"PLANNER_RESPONSE","content":"","tool_calls":[{"name":"read_file","args":{"Path":"/home/paisen/Projects/urushi/plan.md"}}]}"#;
    assert_eq!(
        classify_json_line(tool_line, "urushi"),
        Some(MatchTier::TranscriptBody)
    );
}

#[test]
fn test_rank_session_indices_orders_id_before_metadata_and_body() {
    let sessions = vec![
        make_session("zzzz-body-0001", "acc1", 500, "anime4k shader project"),
        make_session("yyyy-user-0002", "acc1", 600, "unrelated first prompt"),
        make_session("xxxx-meta-0003", "acc1", 100, "Build Urushi renderer"),
        make_session("aaaa-urushi-04", "acc1", 50, "other prompt"),
        make_session("urushi-prefix", "acc1", 10, "other prompt"),
        make_session("urushi", "acc1", 5, "other prompt"),
    ];
    let mut hits = HashMap::new();
    hits.insert("zzzz-body-0001".to_string(), MatchTier::TranscriptBody);
    hits.insert("yyyy-user-0002".to_string(), MatchTier::UserMessage);

    let ranked = rank_session_indices(
        &sessions,
        &RankInput {
            query: "urushi",
            meta_indices: &[2, 3, 4, 5],
            body_hits: Some(&hits),
            sort_mode: SessionSortMode::Date,
        },
    );
    assert_eq!(ranked, vec![5, 4, 3, 2, 1, 0]);
}

#[test]
fn test_rank_session_indices_empty_query_respects_sort_mode() {
    let mut a = make_session("bbbb-0001", "zeta", 100, "first");
    a.size_bytes = 500;
    a.line_count = 50;
    let mut b = make_session("aaaa-0002", "alpha", 200, "second");
    b.size_bytes = 200;
    b.line_count = 90;
    let sessions = vec![a, b];

    let cases = [
        (SessionSortMode::Date, vec![1, 0]),
        (SessionSortMode::Id, vec![1, 0]),
        (SessionSortMode::Account, vec![1, 0]),
        (SessionSortMode::Size, vec![0, 1]),
        (SessionSortMode::Lines, vec![1, 0]),
    ];
    for (sort_mode, expected) in cases {
        let input = RankInput {
            query: "",
            meta_indices: &[],
            body_hits: None,
            sort_mode,
        };
        assert_eq!(rank_session_indices(&sessions, &input), expected);
    }
}

#[test]
fn test_search_entries_finds_body_and_upgrades_to_user_message() {
    let dir = temp_dir("entries");
    let body_path = dir.join("body.jsonl");
    let user_path = dir.join("user.jsonl");
    let miss_path = dir.join("miss.jsonl");
    fs::write(
        &body_path,
        concat!(
            "{\"type\":\"USER_INPUT\",\"content\":\"anime4k shaders\"}\n",
            "{\"type\":\"GENERIC\",\"content\":\"found urushi plan\"}\n"
        ),
    )
    .expect("write body transcript");
    fs::write(
        &user_path,
        concat!(
            "{\"type\":\"USER_INPUT\",\"content\":\"first prompt\"}\n",
            "{\"type\":\"PLANNER_RESPONSE\",\"content\":\"mentions urushi\"}\n",
            "{\"type\":\"USER_INPUT\",\"content\":\"yes urushi\"}\n"
        ),
    )
    .expect("write user transcript");
    fs::write(
        &miss_path,
        "{\"type\":\"USER_INPUT\",\"content\":\"nothing here\"}\n",
    )
    .expect("write miss transcript");

    let entries = vec![
        TranscriptEntry::for_test("cid-body", body_path),
        TranscriptEntry::for_test("cid-user", user_path),
        TranscriptEntry::for_test("cid-miss", miss_path),
    ];
    let cancel = AtomicU64::new(7);
    let hits = search_entries(&entries, "urushi", &cancel, 7);
    assert_eq!(hits.get("cid-body"), Some(&MatchTier::TranscriptBody));
    assert_eq!(hits.get("cid-user"), Some(&MatchTier::UserMessage));
    assert_eq!(hits.get("cid-miss"), None);

    let cancelled = search_entries(&entries, "urushi", &cancel, 6);
    assert!(cancelled.is_empty());

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn test_search_entries_scans_extra_continuation_paths_for_best_tier() {
    let dir = temp_dir("extra_paths");
    let owner_path = dir.join("owner.jsonl");
    let cont_path = dir.join("continuation.jsonl");
    fs::write(
        &owner_path,
        "{\"type\":\"PLANNER_RESPONSE\",\"content\":\"mentions urushi once\"}\n",
    )
    .expect("write owner");
    fs::write(
        &cont_path,
        "{\"type\":\"USER_INPUT\",\"content\":\"yes urushi\"}\n",
    )
    .expect("write continuation");

    let entry =
        TranscriptEntry::for_test("cid-split", owner_path).with_extra_paths(vec![cont_path]);
    let cancel = AtomicU64::new(9);
    let hits = search_entries(&[entry], "urushi", &cancel, 9);
    assert_eq!(hits.get("cid-split"), Some(&MatchTier::UserMessage));

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn test_sort_mode_cycle_and_labels() {
    let mut mode = SessionSortMode::Date;
    let mut labels = Vec::new();
    for _ in 0..5 {
        labels.push(mode.label());
        mode = mode.next();
    }
    assert_eq!(labels, vec!["Date", "ID", "Account", "Size", "Lines"]);
    assert_eq!(mode, SessionSortMode::Date);
}
