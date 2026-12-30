//! Cross-account conversation import.
//!
//! Copies a conversation owned by one Antigravity profile into the currently
//! active profile under a freshly generated conversation ID, so `agy` can
//! resume it without switching accounts.

use anyhow::{Context, Result};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};

/// Resolves the active profile directory (target of the `~/.gemini` symlink).
fn active_profile_dir(home: &Path) -> Result<PathBuf> {
    let link = home.join(".gemini");
    fs::read_link(&link).with_context(|| format!("Failed to resolve {}", link.display()))
}

/// Resolves the source profile directory for a named account.
fn source_profile_dir(home: &Path, account: &str) -> Result<PathBuf> {
    if account == "default" {
        return Ok(home.join(".gemini"));
    }
    let dir = home.join(".gemini-profiles").join(account);
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(anyhow::anyhow!("Profile '{account}' not found"))
    }
}

/// Generates a random v4 UUID string from `/dev/urandom`.
fn generate_uuid() -> Result<String> {
    let mut bytes = [0u8; 16];
    {
        use std::io::Read;
        let mut f = fs::File::open("/dev/urandom")?;
        f.read_exact(&mut bytes)?;
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    ))
}

/// Recreates a symlink without following or reading its target.
#[cfg(unix)]
fn copy_symlink(src: &Path, dst: &Path) -> Result<()> {
    let target = fs::read_link(src)?;
    std::os::unix::fs::symlink(target, dst)?;
    Ok(())
}

#[cfg(not(unix))]
fn copy_symlink(_src: &Path, _dst: &Path) -> Result<()> {
    Ok(())
}

/// Recursively copies a directory tree, preserving symlinks and skipping special files.
fn copy_dir_all(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let src_path = entry.path();
        let target = dst.join(entry.file_name());
        if ft.is_dir() {
            copy_dir_all(&src_path, &target)?;
        } else if ft.is_symlink() {
            copy_symlink(&src_path, &target)?;
        } else if ft.is_file() {
            fs::copy(&src_path, &target)?;
        }
        // Skip sockets, FIFOs, and device nodes: opening them returns ENXIO or blocks.
    }
    Ok(())
}

/// Removes partially copied destination artifacts after a failed import.
fn cleanup_artifacts(dst: &Path, new_cid: &str) {
    let conv = dst.join("conversations");
    for ext in ["db", "db-wal", "db-shm"] {
        let _ = fs::remove_file(conv.join(format!("{new_cid}.{ext}")));
    }
    let _ = fs::remove_dir_all(dst.join("brain").join(new_cid));
    let _ = fs::remove_file(dst.join("annotations").join(format!("{new_cid}.pbtxt")));

    let summaries_db = dst.join("conversation_summaries.db");
    if summaries_db.exists() {
        if let Ok(conn) = Connection::open(&summaries_db) {
            let _ = conn.execute(
                "DELETE FROM conversation_summaries WHERE conversation_id = ?1",
                [new_cid],
            );
        }
    }
}

/// Performs the artifact copy and metadata updates for an import into `dst`.
fn import_conversation_inner(src: &Path, dst: &Path, cid: &str, new_cid: &str) -> Result<()> {
    let src_db = src.join("conversations").join(format!("{cid}.db"));
    if !src_db.exists() {
        anyhow::bail!("Conversation DB missing: {}", src_db.display());
    }
    let dst_conv = dst.join("conversations");
    fs::create_dir_all(&dst_conv)?;
    let dst_db = dst_conv.join(format!("{new_cid}.db"));
    fs::copy(&src_db, &dst_db)?;

    let src_brain = src.join("brain").join(cid);
    if src_brain.is_dir() {
        copy_dir_all(&src_brain, &dst.join("brain").join(new_cid))?;
    }

    let src_ann = src.join("annotations").join(format!("{cid}.pbtxt"));
    if src_ann.exists() {
        let dst_ann = dst.join("annotations");
        fs::create_dir_all(&dst_ann)?;
        fs::copy(&src_ann, dst_ann.join(format!("{new_cid}.pbtxt")))?;
    }

    rewrite_trajectory_cascade(&dst_db, new_cid)?;
    clone_summary_row(
        &src.join("conversation_summaries.db"),
        &dst.join("conversation_summaries.db"),
        cid,
        new_cid,
    )?;
    rewrite_jetbox_cid(&dst.join("jetbox_summaries_proto.pb"), cid, new_cid)?;
    Ok(())
}

/// Copies a conversation owned by `account` into the active profile under a new CID.
///
/// Copies the trajectory DB, brain transcript directory, and annotations when present,
/// then clones the `conversation_summaries` row. Returns the newly generated CID.
pub fn import_conversation(account: &str, cid: &str) -> Result<String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let src = source_profile_dir(&home, account)?.join("antigravity-cli");
    let dst = active_profile_dir(&home)?.join("antigravity-cli");
    let new_cid = generate_uuid()?;
    if let Err(err) = import_conversation_inner(&src, &dst, cid, &new_cid) {
        cleanup_artifacts(&dst, &new_cid);
        return Err(err);
    }
    Ok(new_cid)
}

/// Rewrites the source CID embedded in a `raw_summary` protobuf blob to the new CID.
///
/// Both IDs are 36-byte UUIDs, so the replacement preserves the blob's length framing.
fn rewrite_cid_bytes(blob: &[u8], old_cid: &str, new_cid: &str) -> Vec<u8> {
    let mut out = blob.to_vec();
    if old_cid.len() != new_cid.len() {
        return out;
    }
    let old = old_cid.as_bytes();
    let new = new_cid.as_bytes();
    let mut i = 0;
    while i + old.len() <= out.len() {
        if &out[i..i + old.len()] == old {
            out[i..i + new.len()].copy_from_slice(new);
            i += new.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Points the copied conversation's `trajectory_meta.cascade_id` at the new CID.
fn rewrite_trajectory_cascade(db_path: &Path, new_cid: &str) -> Result<()> {
    if !db_path.exists() {
        return Ok(());
    }
    let conn = Connection::open(db_path)?;
    let has_table: bool = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='trajectory_meta'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if has_table {
        conn.execute(
            "UPDATE trajectory_meta SET cascade_id = ?1",
            rusqlite::params![new_cid],
        )?;
    }
    Ok(())
}

/// Appends a `jetbox_summaries_proto.pb` record for the copied conversation by
/// cloning the source record and rewriting its embedded conversation ID.
fn rewrite_jetbox_cid(pb_path: &Path, old_cid: &str, new_cid: &str) -> Result<()> {
    if !pb_path.exists() || old_cid.len() != new_cid.len() {
        return Ok(());
    }
    let data = fs::read(pb_path)?;
    let out = rewrite_cid_bytes(&data, old_cid, new_cid);
    if out != data {
        fs::write(pb_path, out)?;
    }
    Ok(())
}

type SummaryRow = (
    String,
    String,
    i64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    String,
    String,
    i64,
    i64,
    String,
    i64,
    String,
    Option<Vec<u8>>,
    String,
);

fn read_summary_row(src_db: &Path, old_cid: &str) -> Result<Option<SummaryRow>> {
    let conn = Connection::open(src_db)?;
    let mut stmt = conn.prepare(
        "SELECT title, preview, step_count, last_modified_time, workspace_uris, status, source, \
         project_id, agent_name, parent_conversation_id, nesting_depth, battle_id, \
         winning_conversation_id, not_fully_idle, killed, last_user_input_time, \
         last_user_input_step_index, app_data_dir, raw_summary, group_id \
         FROM conversation_summaries WHERE conversation_id = ?1",
    )?;
    let row = stmt.query_row([old_cid], |r| {
        Ok((
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
            r.get(7)?,
            r.get(8)?,
            r.get(9)?,
            r.get(10)?,
            r.get(11)?,
            r.get(12)?,
            r.get(13)?,
            r.get(14)?,
            r.get(15)?,
            r.get(16)?,
            r.get(17)?,
            r.get(18)?,
            r.get(19)?,
        ))
    });
    Ok(row.ok())
}

/// Clones a single row in `conversation_summaries` under a new conversation ID.
fn clone_summary_row(src_db: &Path, dst_db: &Path, old_cid: &str, new_cid: &str) -> Result<()> {
    if !src_db.exists() {
        return Ok(());
    }
    let Some(row) = read_summary_row(src_db, old_cid)? else {
        return Ok(());
    };
    let dst = Connection::open(dst_db)?;
    let rewritten_summary = row
        .18
        .as_deref()
        .map(|b| rewrite_cid_bytes(b, old_cid, new_cid));
    dst.execute(
        "INSERT OR REPLACE INTO conversation_summaries (conversation_id, title, preview, \
         step_count, last_modified_time, workspace_uris, status, source, project_id, agent_name, \
         parent_conversation_id, nesting_depth, battle_id, winning_conversation_id, \
         not_fully_idle, killed, last_user_input_time, last_user_input_step_index, \
         app_data_dir, raw_summary, group_id) \
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
        rusqlite::params![
            new_cid,
            row.0,
            row.1,
            row.2,
            row.3,
            row.4,
            row.5,
            row.6,
            row.7,
            row.8,
            row.9,
            row.10,
            row.11,
            row.12,
            row.13,
            row.14,
            row.15,
            row.16,
            row.17,
            rewritten_summary,
            row.19
        ],
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
