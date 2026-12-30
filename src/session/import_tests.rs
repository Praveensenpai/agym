use super::*;
use rusqlite::Connection;
#[cfg(unix)]
use std::os::unix::net::UnixListener;

fn create_test_sandbox(name: &str) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("agym_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let src = tmp.join(".gemini-profiles/srcacct/antigravity-cli");
    let dst = tmp.join(".gemini-profiles/dstacct/antigravity-cli");
    fs::create_dir_all(src.join("conversations")).unwrap();
    fs::create_dir_all(src.join("brain/SRC-CID/scratch")).unwrap();
    fs::create_dir_all(src.join("annotations")).unwrap();
    fs::create_dir_all(dst.join("conversations")).unwrap();
    fs::create_dir_all(dst.join("brain")).unwrap();

    let db = src.join("conversations/SRC-CID.db");
    let c = Connection::open(&db).unwrap();
    c.execute("CREATE TABLE steps(idx integer primary key)", [])
        .unwrap();
    c.execute(
        "CREATE TABLE trajectory_meta (trajectory_id text, cascade_id text, trajectory_type integer, source integer, PRIMARY KEY (trajectory_id))",
        [],
    )
    .unwrap();
    c.execute(
        "INSERT INTO trajectory_meta VALUES ('traj-1','SRC-CID',4,17)",
        [],
    )
    .unwrap();
    drop(c);

    fs::write(src.join("brain/SRC-CID/scratch/note.txt"), b"hi").unwrap();
    fs::write(src.join("annotations/SRC-CID.pbtxt"), b"ann").unwrap();

    let schema = "CREATE TABLE conversation_summaries (conversation_id text primary key, \
        title text NOT NULL DEFAULT '', preview text NOT NULL DEFAULT '', \
        step_count integer NOT NULL DEFAULT 0, last_modified_time datetime NOT NULL, \
        workspace_uris text NOT NULL, status text NOT NULL DEFAULT '', \
        source text NOT NULL DEFAULT '', project_id text NOT NULL DEFAULT '', \
        agent_name text NOT NULL DEFAULT '', parent_conversation_id text NOT NULL DEFAULT '', \
        nesting_depth integer NOT NULL DEFAULT 0, battle_id text NOT NULL DEFAULT '', \
        winning_conversation_id text NOT NULL DEFAULT '', not_fully_idle numeric NOT NULL DEFAULT false, \
        killed numeric NOT NULL DEFAULT false, last_user_input_time datetime NOT NULL, \
        last_user_input_step_index integer NOT NULL DEFAULT -1, app_data_dir text NOT NULL DEFAULT '', \
        raw_summary BLOB, group_id TEXT NOT NULL DEFAULT '')";
    let sdb = src.join("conversation_summaries.db");
    let c = Connection::open(&sdb).unwrap();
    c.execute(schema, []).unwrap();
    c.execute(
        "INSERT INTO conversation_summaries (conversation_id,title,preview,step_count,\
         last_modified_time,workspace_uris,status,source,project_id,agent_name,\
         parent_conversation_id,nesting_depth,battle_id,winning_conversation_id,\
         not_fully_idle,killed,last_user_input_time,last_user_input_step_index,\
         app_data_dir,raw_summary,group_id) \
         VALUES ('SRC-CID','T','P',5,'2026-01-01','[]','S','','','','',0,'','',0,0,'2026-01-01',-1,'',x'AB','')",
        [],
    )
    .unwrap();
    drop(c);
    fs::copy(&sdb, dst.join("conversation_summaries.db")).unwrap();
    tmp
}

#[test]
fn test_import_conversation_copies_all_artifacts() {
    let tmp = create_test_sandbox("import");
    let home = tmp.to_string_lossy().to_string();
    let old_home = std::env::var("HOME").ok();
    std::env::set_var("HOME", &home);
    std::os::unix::fs::symlink(tmp.join(".gemini-profiles/dstacct"), tmp.join(".gemini")).unwrap();

    let new_cid = import_conversation("srcacct", "SRC-CID").expect("import should succeed");
    assert_eq!(new_cid.len(), 36);
    assert!(tmp
        .join(format!(
            ".gemini-profiles/dstacct/antigravity-cli/conversations/{new_cid}.db"
        ))
        .exists());
    assert!(tmp
        .join(format!(
            ".gemini-profiles/dstacct/antigravity-cli/brain/{new_cid}/scratch/note.txt"
        ))
        .exists());
    assert!(tmp
        .join(format!(
            ".gemini-profiles/dstacct/antigravity-cli/annotations/{new_cid}.pbtxt"
        ))
        .exists());

    let c = Connection::open(
        tmp.join(".gemini-profiles/dstacct/antigravity-cli/conversation_summaries.db"),
    )
    .unwrap();
    let title: String = c
        .query_row(
            "SELECT title FROM conversation_summaries WHERE conversation_id=?1",
            [&new_cid],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(title, "T");
    let copied_db = tmp.join(format!(
        ".gemini-profiles/dstacct/antigravity-cli/conversations/{new_cid}.db"
    ));
    let cc = Connection::open(&copied_db).unwrap();
    let cascade: String = cc
        .query_row("SELECT cascade_id FROM trajectory_meta", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cascade, new_cid);

    match old_home {
        Some(h) => std::env::set_var("HOME", h),
        None => std::env::remove_var("HOME"),
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_import_missing_profile_errors() {
    let tmp = std::env::temp_dir().join(format!("agym_import_missing_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join(".gemini-profiles/dstacct")).unwrap();
    std::os::unix::fs::symlink(tmp.join(".gemini-profiles/dstacct"), tmp.join(".gemini")).unwrap();
    let old_home = std::env::var("HOME").ok();
    std::env::set_var("HOME", tmp.to_string_lossy().to_string());
    assert!(import_conversation("nope", "X").is_err());
    match old_home {
        Some(h) => std::env::set_var("HOME", h),
        None => std::env::remove_var("HOME"),
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[cfg(unix)]
#[test]
fn test_import_skips_unix_socket_and_preserves_symlinks() {
    let tmp = create_test_sandbox("sp");
    let src = tmp.join(".gemini-profiles/srcacct/antigravity-cli");
    let dst = tmp.join(".gemini-profiles/dstacct/antigravity-cli");
    let scratch = src.join("brain/SRC-CID/scratch");
    // Keep socket path short to stay within Unix sun_path limits (~104 bytes on macOS).
    let sock_path = src.join("brain/SRC-CID/w");
    let _listener = UnixListener::bind(&sock_path).expect("bind unix socket");

    std::os::unix::fs::symlink("note.txt", scratch.join("valid_link")).unwrap();
    std::os::unix::fs::symlink("/nonexistent/target/lock", scratch.join("dangling_link")).unwrap();

    let new_cid = "11111111-2222-4333-8444-555555555555";
    import_conversation_inner(&src, &dst, "SRC-CID", new_cid).expect("import should succeed");

    let dst_brain = dst.join("brain").join(new_cid);
    let dst_scratch = dst_brain.join("scratch");
    assert!(dst_scratch.join("note.txt").exists());
    assert!(!dst_brain.join("w").exists());
    assert_eq!(
        fs::read_link(dst_scratch.join("valid_link")).unwrap(),
        PathBuf::from("note.txt")
    );
    assert_eq!(
        fs::read_link(dst_scratch.join("dangling_link")).unwrap(),
        PathBuf::from("/nonexistent/target/lock")
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn test_cleanup_artifacts_removes_partial_files_and_summary_row() {
    let tmp = create_test_sandbox("import_cleanup");
    let dst = tmp.join(".gemini-profiles/dstacct/antigravity-cli");
    let orphan_cid = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

    for ext in ["db", "db-wal", "db-shm"] {
        fs::write(
            dst.join("conversations")
                .join(format!("{orphan_cid}.{ext}")),
            b"x",
        )
        .unwrap();
    }
    fs::create_dir_all(dst.join("brain").join(orphan_cid)).unwrap();
    fs::write(dst.join("brain").join(orphan_cid).join("file"), b"x").unwrap();
    fs::create_dir_all(dst.join("annotations")).unwrap();
    fs::write(
        dst.join("annotations").join(format!("{orphan_cid}.pbtxt")),
        b"x",
    )
    .unwrap();

    let sdb = dst.join("conversation_summaries.db");
    let conn = Connection::open(&sdb).unwrap();
    conn.execute(
        "INSERT INTO conversation_summaries (conversation_id,title,preview,step_count,\
         last_modified_time,workspace_uris,status,source,project_id,agent_name,\
         parent_conversation_id,nesting_depth,battle_id,winning_conversation_id,\
         not_fully_idle,killed,last_user_input_time,last_user_input_step_index,\
         app_data_dir,raw_summary,group_id) \
         VALUES (?1,'Orphan','P',1,'2026-01-01','[]','S','','','','',0,'','',0,0,'2026-01-01',-1,'',x'AB','')",
        [orphan_cid],
    )
    .unwrap();
    drop(conn);

    cleanup_artifacts(&dst, orphan_cid);

    for ext in ["db", "db-wal", "db-shm"] {
        assert!(!dst
            .join("conversations")
            .join(format!("{orphan_cid}.{ext}"))
            .exists());
    }
    assert!(!dst.join("brain").join(orphan_cid).exists());
    assert!(!dst
        .join("annotations")
        .join(format!("{orphan_cid}.pbtxt"))
        .exists());

    let conn = Connection::open(&sdb).unwrap();
    let orphan_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM conversation_summaries WHERE conversation_id = ?1",
            [orphan_cid],
            |r| r.get(0),
        )
        .unwrap();
    let existing_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM conversation_summaries WHERE conversation_id = 'SRC-CID'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(orphan_count, 0);
    assert_eq!(existing_count, 1);

    let _ = fs::remove_dir_all(&tmp);
}
