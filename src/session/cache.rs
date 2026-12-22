//! In-memory session cache with TTL for instant History re-entry.

use super::SessionInfo;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a cached session list stays fresh.
const CACHE_TTL: Duration = Duration::from_secs(30);

struct SessionCache {
    sessions: Arc<Vec<SessionInfo>>,
    scanned_at: Instant,
}

static SESSION_CACHE: Mutex<Option<SessionCache>> = Mutex::new(None);

/// Returns a clone of the cached session list if it exists and is fresh.
pub fn load_cached_sessions() -> Option<Vec<SessionInfo>> {
    let guard = SESSION_CACHE.lock().ok()?;
    let cache = guard.as_ref()?;
    if cache.scanned_at.elapsed() > CACHE_TTL {
        return None;
    }
    Some((*cache.sessions).clone())
}

/// Replaces the cached session list.
pub fn store_cached_sessions(sessions: Vec<SessionInfo>) {
    if let Ok(mut guard) = SESSION_CACHE.lock() {
        let rc = Arc::new(sessions);
        *guard = Some(SessionCache {
            sessions: rc,
            scanned_at: Instant::now(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_session(cid: &str) -> SessionInfo {
        SessionInfo {
            cid: cid.to_string(),
            short_cid: cid.chars().take(8).collect(),
            datetime: "2026-01-01 00:00".to_string(),
            timestamp: 0,
            size_bytes: 0,
            line_count: 0,
            summary: "summary".to_string(),
            full_prompt: "prompt".to_string(),
            account: "default".to_string(),
        }
    }

    #[test]
    fn test_store_and_load_cached_sessions() {
        let sessions = vec![sample_session("cid-1")];
        store_cached_sessions(sessions.clone());
        let loaded = load_cached_sessions();
        assert!(loaded.is_some());
        let loaded = loaded.unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].cid, "cid-1");
    }
}
