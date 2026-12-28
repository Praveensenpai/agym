use super::*;

fn parse_transcript_content(content: &str) -> ParsedTranscript {
    let mut line_count = 0;
    let mut raw_prompt = None;
    for line in content.lines() {
        line_count += 1;
        if raw_prompt.is_none() && is_prompt_line(line) {
            raw_prompt = extract_prompt_from_line(line);
        }
    }
    build_parsed(line_count, raw_prompt)
}

fn write_transcript(root: &Path, cid: &str, prompt: &str) -> PathBuf {
    let logs = root.join(cid).join(".system_generated/logs");
    fs::create_dir_all(&logs).expect("create logs dir");
    let path = logs.join("transcript.jsonl");
    let line = format!("{{\"type\":\"USER_INPUT\",\"content\":\"{prompt}\"}}\n");
    fs::write(&path, line).expect("write transcript");
    path
}

fn write_conversation_db(profile_app_dir: &Path, cid: &str) {
    let conv_dir = profile_app_dir.join("conversations");
    fs::create_dir_all(&conv_dir).expect("create conversations dir");
    fs::write(conv_dir.join(format!("{cid}.db")), b"sqlite").expect("write dummy db");
}

fn temp_root(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("agym_scan_{tag}_{}", std::process::id()))
}

#[test]
fn test_parse_transcript_content_uses_first_meaningful_prompt() {
    let content = concat!(
        "{\"type\":\"USER_INPUT\",\"content\":\"<USER_REQUEST>\\nFirst prompt\\n</USER_REQUEST>\"}\n",
        "{\"type\":\"PLANNER_RESPONSE\",\"content\":\"ignored\"}\n",
        "{\"type\":\"USER_INPUT\",\"content\":\"Second prompt\"}\n",
    );
    let parsed = parse_transcript_content(content);
    assert_eq!(parsed.line_count, 3);
    assert_eq!(parsed.summary, "First prompt");
    assert_eq!(parsed.full_prompt, "First prompt");
}

#[test]
fn test_parse_transcript_content_defaults_to_new_conversation() {
    let parsed = parse_transcript_content("{\"type\":\"PLANNER_RESPONSE\"}\n");
    assert_eq!(parsed.line_count, 1);
    assert_eq!(parsed.summary, "New Conversation");
    assert_eq!(parsed.full_prompt, "New Conversation");
}

#[test]
fn test_extract_cid_from_transcript_path() {
    let path = Path::new(
        "/home/user/.gemini-profiles/gtandel285/antigravity-cli/brain/4e83d68b-7901-4753-ad37-34ff215a3297/.system_generated/logs/transcript.jsonl",
    );
    assert_eq!(extract_cid(path), "4e83d68b-7901-4753-ad37-34ff215a3297");

    let bogus = Path::new(
        "/home/user/.gemini/brain/not-a-uuid-at-all-just-36-chars-long/.system_generated/logs/transcript.jsonl",
    );
    assert_eq!(extract_cid(bogus), "unknown");
}

#[test]
fn test_collect_root_entries_standard_layout() {
    let root = temp_root("layout");
    let _ = fs::remove_dir_all(&root);
    let cid = "4e83d68b-7901-4753-ad37-34ff215a3297";
    write_transcript(&root, cid, "Hello");

    let mut entries = HashMap::new();
    collect_root_entries(&root, &mut entries);
    assert_eq!(entries.len(), 1);
    let entry = entries.values().next().expect("entry should exist");
    assert!(entry.path.ends_with("transcript.jsonl"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn test_discover_dedupes_by_cid_and_loads_pages_lazily() {
    let root_a = temp_root("dedupe_a");
    let root_b = temp_root("dedupe_b");
    let _ = fs::remove_dir_all(&root_a);
    let _ = fs::remove_dir_all(&root_b);
    let cid_one = "4e83d68b-7901-4753-ad37-34ff215a3297";
    let cid_two = "6f94e79c-8a12-4864-be48-450326b43a08";
    let first = write_transcript(&root_a, cid_one, "First prompt");
    let second = write_transcript(&root_a, cid_two, "Second prompt");
    let dup_logs = root_b.join(cid_one).join(".system_generated/logs");
    fs::create_dir_all(&dup_logs).expect("create dup logs");
    fs::hard_link(&first, dup_logs.join("transcript.jsonl")).expect("hardlink transcript");
    let _ = second;

    let index = discover_from_roots(vec![root_a.clone(), root_b.clone()]);
    assert_eq!(index.len(), 2);
    let (loaded, page) = index.load_range(0, 1);
    assert_eq!(loaded, 1);
    assert_eq!(page.len(), 1);
    let (loaded, page) = index.load_range(1, 1);
    assert_eq!(loaded, 1);
    assert_eq!(page.len(), 1);
    assert!(page[0].summary == "First prompt" || page[0].summary == "Second prompt");

    let (loaded, page) = index.load_range(5, 10);
    assert_eq!(loaded, 0);
    assert!(page.is_empty());
    let _ = fs::remove_dir_all(&root_a);
    let _ = fs::remove_dir_all(&root_b);
}

#[test]
fn test_discover_prefers_profile_with_db_over_newer_orphan() {
    let home = temp_root("db_owner");
    let _ = fs::remove_dir_all(&home);
    let cid = "6acb732d-b463-4094-84b1-3e37019ac7b3";

    let owner_app = home.join(".gemini-profiles/ptandel755/antigravity-cli");
    let orphan_app = home.join(".gemini-profiles/pvnt20/antigravity-cli");

    write_transcript(&owner_app.join("brain"), cid, "Owner prompt");
    write_conversation_db(&owner_app, cid);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    write_transcript(&orphan_app.join("brain"), cid, "Orphan prompt");

    let index = discover_from_roots(vec![orphan_app.join("brain"), owner_app.join("brain")]);
    assert_eq!(index.len(), 1);
    let (_, sessions) = index.load_range(0, 10);
    assert_eq!(sessions[0].account, "ptandel755");
    assert_eq!(sessions[0].summary, "Owner prompt");
    assert_eq!(sessions[0].line_count, 2);

    let cancel = AtomicU64::new(1);
    let hits = index.search_transcripts("Orphan prompt", &cancel, 1);
    assert_eq!(hits.get(cid), Some(&MatchTier::UserMessage));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn test_discover_retains_continuation_timestamp_and_size_without_doubling_hardlinks() {
    let home = temp_root("continuation_merge");
    let _ = fs::remove_dir_all(&home);
    let cid = "6acb732d-b463-4094-84b1-3e37019ac7b3";

    let owner_app = home.join(".gemini-profiles/ptandel755/antigravity-cli");
    let cont_app = home.join(".gemini-profiles/pvnt20/antigravity-cli");
    let dup_app = home.join(".gemini-profiles/gtandel285/antigravity-cli");

    let owner_path = write_transcript(&owner_app.join("brain"), cid, "Initial prompt");
    write_conversation_db(&owner_app, cid);
    let owner_size = fs::metadata(&owner_path).expect("owner meta").len();

    let dup_logs = dup_app
        .join("brain")
        .join(cid)
        .join(".system_generated/logs");
    fs::create_dir_all(&dup_logs).expect("create dup logs");
    fs::hard_link(&owner_path, dup_logs.join("transcript.jsonl")).expect("hardlink owner");

    std::thread::sleep(std::time::Duration::from_millis(1100));
    let cont_path = write_transcript(&cont_app.join("brain"), cid, "Continuation urushi");
    let cont_meta = fs::metadata(&cont_path).expect("cont meta");
    let cont_ts = modified_timestamp(&cont_meta);

    let index = discover_from_roots(vec![
        owner_app.join("brain"),
        dup_app.join("brain"),
        cont_app.join("brain"),
    ]);
    assert_eq!(index.len(), 1);
    let (_, sessions) = index.load_range(0, 10);
    assert_eq!(sessions[0].account, "ptandel755");
    assert_eq!(sessions[0].size_bytes, owner_size + cont_meta.len());
    assert_eq!(sessions[0].line_count, 2);
    assert_eq!(sessions[0].timestamp, cont_ts);

    let cancel = AtomicU64::new(3);
    let hits = index.search_transcripts("urushi", &cancel, 3);
    assert_eq!(hits.get(cid), Some(&MatchTier::UserMessage));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn test_transcript_roots_skips_symlinked_gemini_and_prefers_named_profile() {
    let home = temp_root("symlink_roots");
    let _ = fs::remove_dir_all(&home);
    let profile_dir = home.join(".gemini-profiles/pvnt20");
    let profile_brain = profile_dir.join("antigravity-cli/brain");
    fs::create_dir_all(&profile_brain).expect("create profile brain");
    std::os::unix::fs::symlink(&profile_dir, home.join(".gemini")).expect("symlink .gemini");

    let roots = transcript_roots_for(&home);
    assert!(roots.contains(&profile_brain));
    assert!(!roots.contains(&home.join(".gemini/antigravity-cli/brain")));

    let cid = "4e83d68b-7901-4753-ad37-34ff215a3297";
    write_transcript(&profile_brain, cid, "Hello");
    let index = discover_from_roots(vec![
        home.join(".gemini/antigravity-cli/brain"),
        profile_brain,
    ]);
    let (_, sessions) = index.load_range(0, 10);
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].account, "pvnt20");
    let _ = fs::remove_dir_all(&home);
}
