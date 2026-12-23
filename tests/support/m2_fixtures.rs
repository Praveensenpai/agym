use std::path::PathBuf;

pub mod quota {
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AccountQuotaInfo {
        pub plan_type: Option<String>,
        pub gemini_week_percent: Option<u32>,
        pub gemini_window_percent: Option<u32>,
        pub gemini_percent: Option<u32>,
        pub claude_week_percent: Option<u32>,
        pub claude_window_percent: Option<u32>,
        pub claude_percent: Option<u32>,
        pub top_model_name: Option<String>,
        pub top_model_percent: Option<u32>,
        pub fetched_at: u64,
        pub is_fresh: bool,
        pub plan_checked: bool,
        pub gemini_week_reset: Option<String>,
        pub gemini_5h_reset: Option<String>,
        pub claude_week_reset: Option<String>,
        pub claude_5h_reset: Option<String>,
    }

    impl AccountQuotaInfo {
        pub fn display_badge(&self) -> String {
            fn model_badge(
                label: &str,
                week: Option<u32>,
                window: Option<u32>,
                pct: Option<u32>,
            ) -> Option<String> {
                match (week, window.or(pct)) {
                    (Some(0), _) => Some(format!("{label}: 0%(W)")),
                    (Some(w), Some(h)) => Some(format!("{label}: {w}%(W) {h}%(5h)")),
                    (Some(w), None) => Some(format!("{label}: {w}%(W)")),
                    (None, Some(h)) => Some(format!("{label}: {h}%")),
                    (None, None) => None,
                }
            }
            let parts: Vec<String> = [
                model_badge(
                    "Gemini",
                    self.gemini_week_percent,
                    self.gemini_window_percent,
                    self.gemini_percent,
                ),
                self.has_claude_quota()
                    .then(|| {
                        model_badge(
                            "Claude",
                            self.claude_week_percent,
                            self.claude_window_percent,
                            self.claude_percent,
                        )
                    })
                    .flatten(),
            ]
            .into_iter()
            .flatten()
            .collect();
            if !parts.is_empty() {
                return format!("[{}]", parts.join(" | "));
            }
            match (&self.top_model_name, self.top_model_percent) {
                (Some(name), Some(pct)) => format!("[{name} {pct}% left]"),
                _ => "[quota unavailable]".to_string(),
            }
        }

        pub fn has_claude_quota(&self) -> bool {
            self.claude_week_percent.is_some()
                || self.claude_window_percent.is_some()
                || self.claude_percent.is_some()
        }

        pub fn is_exhausted(&self) -> bool {
            let gemini_zero = self.gemini_week_percent == Some(0) || self.gemini_percent == Some(0);
            let claude_zero = !self.has_claude_quota()
                || self.claude_week_percent == Some(0)
                || self.claude_percent == Some(0);
            gemini_zero && claude_zero
        }
    }
}

pub mod account {
    use super::quota::AccountQuotaInfo;
    use std::path::PathBuf;

    #[derive(Debug, Clone, PartialEq)]
    pub struct AccountInfo {
        pub email: String,
        pub is_active: bool,
        pub quota: Option<AccountQuotaInfo>,
        pub file_path: PathBuf,
    }
}

pub mod session {
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SessionInfo {
        pub cid: String,
        pub short_cid: String,
        pub datetime: String,
        pub timestamp: u64,
        pub size_bytes: u64,
        pub line_count: usize,
        pub summary: String,
        pub full_prompt: String,
        pub account: String,
    }

    pub fn format_bytes(bytes: u64) -> String {
        if bytes < 1024 {
            format!("{bytes}B")
        } else if bytes < 1024 * 1024 {
            format!("{:.1}KB", bytes as f64 / 1024.0)
        } else {
            format!("{:.1}MB", bytes as f64 / (1024.0 * 1024.0))
        }
    }
}

#[path = "../../src/ui/widgets.rs"]
pub mod widgets;

pub fn make_test_account(email: &str, is_active: bool) -> account::AccountInfo {
    account::AccountInfo {
        email: email.to_string(),
        is_active,
        quota: None,
        file_path: PathBuf::from(format!("/fake/path/{email}.json")),
    }
}

pub fn make_test_session(cid: &str, short_cid: &str, summary: &str) -> session::SessionInfo {
    session::SessionInfo {
        cid: cid.to_string(),
        short_cid: short_cid.to_string(),
        datetime: "2026-08-30 12:00".to_string(),
        timestamp: 1772366400,
        size_bytes: 4096,
        line_count: 120,
        summary: summary.to_string(),
        full_prompt: format!("Adversarial prompt for session {cid}"),
        account: "default".to_string(),
    }
}
