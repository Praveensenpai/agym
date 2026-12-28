//! Session discovery, transcript cleaning, and cross-account conversation import.

mod import;
mod scan;
pub mod search;
pub mod store;

pub use import::import_conversation;
pub use search::{rank_session_indices, MatchTier, RankInput, SessionSortMode};
pub use store::{PageRequest, PageResult, SearchResult, SessionStore};

/// Represents summary metadata for a previously recorded conversation session.
#[derive(Debug, Clone)]
pub struct SessionInfo {
    /// Full 36-character UUID conversation ID.
    pub cid: String,
    /// Truncated 8-character ID for compact table display.
    pub short_cid: String,
    /// Localized human-readable timestamp string (`YYYY-MM-DD HH:MM`).
    pub datetime: String,
    /// Unix timestamp in seconds for temporal sorting.
    pub timestamp: u64,
    /// Transcript file size in bytes.
    pub size_bytes: u64,
    /// Number of lines in the transcript file.
    pub line_count: usize,
    /// Sanitized single-line summary of the conversation's first user prompt.
    pub summary: String,
    /// Cleaned multi-line text of the conversation's first prompt.
    pub full_prompt: String,
    /// Profile that owns this transcript: a `~/.gemini-profiles/<prefix>` name,
    /// or `"default"` for the top-level `~/.gemini` / `~/.antigravity-agent` brains.
    pub account: String,
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{}B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1}KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1}MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn is_noise_line(line: &str) -> bool {
    let l = line.trim();
    if l.is_empty() || l.starts_with('<') {
        return true;
    }
    const NOISE_PREFIXES: &[&str] = &[
        "The current local time is:",
        "The user changed setting",
        "The user has uploaded",
        "┌─",
        "└─",
        "│",
        "~ ❯",
        "~ ✗",
        "⚠ agent executor error:",
        "agent executor error:",
        "Error: The stream was interrupted",
        "The stream was interrupted",
        "⚠ There was a network issue",
        "There was a network issue",
        "⚠ Agent execution terminated",
        "Agent execution terminated",
    ];
    NOISE_PREFIXES.iter().any(|prefix| l.starts_with(prefix))
}

pub fn clean_user_text(raw: &str) -> String {
    let mut s = raw.to_string();
    let tags = [
        "<USER_REQUEST>",
        "</USER_REQUEST>",
        "<USER_SETTINGS_CHANGE>",
        "</USER_SETTINGS_CHANGE>",
        "<ADDITIONAL_METADATA>",
        "</ADDITIONAL_METADATA>",
        "<EPHEMERAL_MESSAGE>",
        "</EPHEMERAL_MESSAGE>",
    ];
    for tag in tags {
        s = s.replace(tag, "");
    }

    let cleaned = s
        .lines()
        .map(|l| l.trim())
        .filter(|l| !is_noise_line(l))
        .collect::<Vec<&str>>()
        .join("\n");

    cleaned.trim().to_string()
}

/// Derives the owning profile name from a transcript path.
///
/// Returns the `~/.gemini-profiles/<prefix>` directory name when the path lives
/// under a named profile, or `"default"` for the top-level Gemini / Antigravity brains.
pub fn account_from_path(path: &std::path::Path) -> String {
    const PROFILES_DIR: &str = ".gemini-profiles";
    let mut components = path.components().peekable();
    while let Some(comp) = components.next() {
        if comp.as_os_str().to_string_lossy() != PROFILES_DIR {
            continue;
        }
        let Some(profile) = components.peek() else {
            break;
        };
        let profile_name = profile.as_os_str().to_string_lossy();
        if !profile_name.is_empty() && !profile_name.starts_with('.') {
            return profile_name.into_owned();
        }
    }
    "default".to_string()
}

pub fn sanitize_summary(raw: &str) -> String {
    let cleaned = clean_user_text(raw);
    let single_line = cleaned
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<&str>>()
        .join(" ");

    let trimmed = single_line.trim();
    if trimmed.is_empty() {
        "New Conversation".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(500), "500B");
        assert_eq!(format_bytes(1024), "1.0KB");
        assert_eq!(format_bytes(1536), "1.5KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0MB");
        assert_eq!(format_bytes(2500 * 1024), "2.4MB");
    }

    #[test]
    fn test_clean_user_text() {
        let raw = "<USER_REQUEST>\nFix the bug\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\ninfo\n</ADDITIONAL_METADATA>";
        let cleaned = clean_user_text(raw);
        assert_eq!(cleaned, "Fix the bug\ninfo");
    }

    #[test]
    fn test_clean_user_text_noise_and_executor_errors() {
        let raw = "<USER_REQUEST>\n⚠ agent executor error: generating and executing: request failed: write: broken pipe\nError: The stream was interrupted. Please continue the task you were working on.\nHandle this properly\n</USER_REQUEST>";
        let cleaned = clean_user_text(raw);
        assert_eq!(cleaned, "Handle this properly");
    }

    #[test]
    fn test_sanitize_summary() {
        let raw = "<USER_REQUEST>\n   Hello world   \nMore text\n</USER_REQUEST>";
        assert_eq!(sanitize_summary(raw), "Hello world More text");
        assert_eq!(sanitize_summary(""), "New Conversation");
        assert_eq!(
            sanitize_summary("<USER_REQUEST></USER_REQUEST>"),
            "New Conversation"
        );
    }
}
