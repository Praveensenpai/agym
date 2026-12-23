//! External `agy` resume and cross-account copy-and-resume helpers.

use crate::session::import_conversation;
use anyhow::{Context, Result};

/// Executes `agy --conversation <cid>` in the restored terminal.
pub(crate) fn launch_agy_conversation(cid: &str) -> Result<()> {
    let status = std::process::Command::new("agy")
        .args(["--conversation", cid])
        .status()
        .with_context(|| format!("Failed to execute 'agy --conversation {cid}'"))?;
    if !status.success() {
        eprintln!("'agy' exited with status: {status}");
    }
    Ok(())
}

/// Copies a conversation into the active account and resumes the new copy.
pub(crate) fn copy_and_resume(account: &str, cid: &str) -> Result<()> {
    match import_conversation(account, cid) {
        Ok(new_cid) => {
            println!("Copied conversation into active account as {new_cid}");
            launch_agy_conversation(&new_cid)
        }
        Err(e) => {
            eprintln!("Failed to copy conversation: {e}");
            Ok(())
        }
    }
}
