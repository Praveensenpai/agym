//! Quota API payload parsing and model plan-availability detection.

use super::AccountQuotaInfo;
use anyhow::{anyhow, Result};
use serde_json::Value;

struct GroupKind {
    gemini: bool,
    claude: bool,
}

pub(super) fn parse_quota_summary(val: &Value, now: u64) -> Option<AccountQuotaInfo> {
    let groups = val.get("groups")?.as_array()?;
    let mut info = AccountQuotaInfo {
        plan_type: Some("Pro".to_string()),
        gemini_week_percent: None,
        gemini_window_percent: None,
        gemini_percent: None,
        claude_week_percent: None,
        claude_window_percent: None,
        claude_percent: None,
        top_model_name: Some("Gemini".to_string()),
        top_model_percent: None,
        fetched_at: now,
        is_fresh: true,
        plan_checked: false,
        gemini_week_reset: None,
        gemini_5h_reset: None,
        claude_week_reset: None,
        claude_5h_reset: None,
    };
    for group in groups {
        let kind = group_kind(group);
        let buckets = group
            .get("buckets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        for bucket in buckets {
            apply_bucket(&mut info, bucket, &kind);
        }
    }
    Some(info)
}

fn group_kind(group: &Value) -> GroupKind {
    let name = group
        .get("displayName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    GroupKind {
        gemini: name.contains("gemini"),
        claude: name.contains("claude") || name.contains("gpt") || name.contains("3p"),
    }
}

fn apply_bucket(info: &mut AccountQuotaInfo, bucket: &Value, kind: &GroupKind) {
    if !kind.gemini && !kind.claude {
        return;
    }
    let window = bucket
        .get("window")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let reset_time = bucket.get("resetTime").and_then(Value::as_str);
    let fraction = bucket
        .get("remainingFraction")
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let pct = (fraction * 100.0).round() as u32;
    if kind.gemini {
        apply_gemini_bucket(info, window, pct, reset_time);
    } else {
        apply_claude_bucket(info, window, pct, reset_time);
    }
}

fn apply_gemini_bucket(
    info: &mut AccountQuotaInfo,
    window: &str,
    pct: u32,
    reset_time: Option<&str>,
) {
    if window == "weekly" {
        info.gemini_week_percent = Some(pct);
        if let Some(rt) = reset_time {
            info.gemini_week_reset = Some(rt.to_string());
        }
        return;
    }
    info.gemini_window_percent = Some(pct);
    info.gemini_percent = Some(pct);
    info.top_model_percent = Some(pct);
    if let Some(rt) = reset_time {
        info.gemini_5h_reset = Some(rt.to_string());
    }
}

fn apply_claude_bucket(
    info: &mut AccountQuotaInfo,
    window: &str,
    pct: u32,
    reset_time: Option<&str>,
) {
    if window == "weekly" {
        info.claude_week_percent = Some(pct);
        if let Some(rt) = reset_time {
            info.claude_week_reset = Some(rt.to_string());
        }
        return;
    }
    info.claude_window_percent = Some(pct);
    info.claude_percent = Some(pct);
    if let Some(rt) = reset_time {
        info.claude_5h_reset = Some(rt.to_string());
    }
}

pub(super) fn parse_available_models(
    val: &Value,
    plan_type: Option<String>,
    now: u64,
) -> Result<AccountQuotaInfo> {
    let models = val
        .get("models")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("No models in response"))?;
    let gemini_percent = find_gemini_quota(models);
    let claude_percent = models.iter().find_map(|(key, model)| {
        if is_claude_model(key, model) && !is_disabled(model) {
            model_quota(model)
        } else {
            None
        }
    });
    Ok(AccountQuotaInfo {
        plan_type,
        gemini_week_percent: None,
        gemini_window_percent: gemini_percent,
        gemini_percent,
        claude_week_percent: None,
        claude_window_percent: claude_percent,
        claude_percent,
        top_model_name: Some("Gemini".to_string()),
        top_model_percent: gemini_percent,
        fetched_at: now,
        is_fresh: true,
        plan_checked: true,
        gemini_week_reset: None,
        gemini_5h_reset: None,
        claude_week_reset: None,
        claude_5h_reset: None,
    })
}

pub(super) fn apply_plan_availability(info: &mut AccountQuotaInfo, models_val: Option<&Value>) {
    let claude_available = models_val.is_some_and(claude_models_available);
    if !claude_available {
        info.claude_week_percent = None;
        info.claude_window_percent = None;
        info.claude_percent = None;
        info.claude_week_reset = None;
        info.claude_5h_reset = None;
    }
    info.plan_checked = true;
}

fn find_gemini_quota(models: &serde_json::Map<String, Value>) -> Option<u32> {
    let gem_keys = [
        "gemini-2.5-pro",
        "gemini-3.1-pro-high",
        "gemini-3-flash",
        "gemini-3.8-flash-tiered",
    ];
    gem_keys
        .iter()
        .find_map(|key| models.get(*key).and_then(model_quota))
        .or_else(|| {
            models
                .iter()
                .find(|(_, model)| !is_disabled(model) && is_gemini_model(model))
                .and_then(|(_, model)| model_quota(model))
        })
}

fn is_gemini_model(model: &Value) -> bool {
    let provider = model
        .get("modelProvider")
        .and_then(Value::as_str)
        .unwrap_or_default();
    provider.contains("MODEL_PROVIDER_GOOGLE")
}

fn model_quota(model: &Value) -> Option<u32> {
    let fraction = model
        .pointer("/quotaInfo/remainingFraction")
        .and_then(Value::as_f64)?;
    Some((fraction.clamp(0.0, 1.0) * 100.0).round() as u32)
}

fn claude_models_available(val: &Value) -> bool {
    let Some(models) = val.get("models").and_then(Value::as_object) else {
        return false;
    };
    models
        .iter()
        .any(|(key, model)| is_claude_model(key, model) && !is_disabled(model))
}

fn is_claude_model(key: &str, model: &Value) -> bool {
    let provider = model
        .get("modelProvider")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let display_name = model
        .get("displayName")
        .and_then(Value::as_str)
        .unwrap_or_default();
    key.to_ascii_lowercase().contains("claude")
        || display_name.to_ascii_lowercase().contains("claude")
        || provider.contains("ANTHROPIC")
}

fn is_disabled(model: &Value) -> bool {
    model
        .get("disabled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn summary_payload() -> Value {
        json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        {"window": "weekly", "remainingFraction": 0.02},
                        {"window": "5h", "remainingFraction": 0.12}
                    ]
                },
                {
                    "displayName": "Claude and GPT models",
                    "buckets": [
                        {"window": "weekly", "remainingFraction": 1.0},
                        {"window": "5h", "remainingFraction": 1.0}
                    ]
                }
            ]
        })
    }

    #[test]
    fn hides_claude_when_all_claude_models_are_disabled() {
        let models = json!({
            "models": {
                "claude-opus-5-5-disabled": {
                    "displayName": "Claude Opus 5.5",
                    "modelProvider": "MODEL_PROVIDER_ANTHROPIC",
                    "disabled": true,
                    "tagTitle": "Paid plan"
                },
                "gemini-3-flash": {
                    "modelProvider": "MODEL_PROVIDER_GOOGLE",
                    "quotaInfo": {"remainingFraction": 0.12}
                }
            }
        });
        let mut info = parse_quota_summary(&summary_payload(), 123).expect("summary parses");
        apply_plan_availability(&mut info, Some(&models));

        assert_eq!(info.gemini_week_percent, Some(2));
        assert_eq!(info.gemini_window_percent, Some(12));
        assert!(!info.has_claude_quota());
        assert!(info.plan_checked);
    }

    #[test]
    fn keeps_claude_when_an_enabled_claude_model_exists() {
        let models = json!({
            "models": {
                "claude-sonnet-5-5-disabled": {
                    "displayName": "Claude Sonnet 5.5",
                    "disabled": true
                },
                "claude-opus-5-5": {
                    "displayName": "Claude Opus 5.5",
                    "modelProvider": "MODEL_PROVIDER_ANTHROPIC",
                    "disabled": false
                }
            }
        });
        let mut info = parse_quota_summary(&summary_payload(), 123).expect("summary parses");
        apply_plan_availability(&mut info, Some(&models));

        assert!(info.has_claude_quota());
        assert_eq!(info.claude_week_percent, Some(100));
        assert_eq!(info.claude_window_percent, Some(100));
    }

    #[test]
    fn hides_claude_when_models_response_is_missing() {
        let mut info = parse_quota_summary(&summary_payload(), 123).expect("summary parses");
        apply_plan_availability(&mut info, None);

        assert!(!info.has_claude_quota());
        assert!(info.plan_checked);
    }

    #[test]
    fn fallback_parser_ignores_disabled_claude_models() {
        let models = json!({
            "models": {
                "claude-opus-5-5-disabled": {
                    "displayName": "Claude Opus 5.5",
                    "disabled": true,
                    "quotaInfo": {"remainingFraction": 1.0}
                },
                "gemini-3-flash": {
                    "modelProvider": "MODEL_PROVIDER_GOOGLE",
                    "quotaInfo": {"remainingFraction": 0.5}
                }
            }
        });
        let info = parse_available_models(&models, None, 123).expect("models parse");

        assert_eq!(info.gemini_percent, Some(50));
        assert!(!info.has_claude_quota());
        assert!(info.plan_checked);
    }
    #[test]
    fn parses_reset_times_from_summary() {
        let payload = json!({
            "groups": [
                {
                    "displayName": "Gemini Models",
                    "buckets": [
                        {"window": "weekly", "remainingFraction": 0.0, "resetTime": "2026-12-27T19:07:09Z"},
                        {"window": "5h", "remainingFraction": 1.0, "resetTime": "2026-12-22T23:13:46Z"}
                    ]
                }
            ]
        });
        let info = parse_quota_summary(&payload, 123).expect("summary parses");
        assert_eq!(
            info.gemini_week_reset.as_deref(),
            Some("2026-12-27T19:07:09Z")
        );
        assert_eq!(
            info.gemini_5h_reset.as_deref(),
            Some("2026-12-22T23:13:46Z")
        );
    }

    #[test]
    fn legacy_cache_entries_are_expired() {
        let legacy: AccountQuotaInfo = serde_json::from_value(serde_json::json!({
            "gemini_percent": 50,
            "fetched_at": 9_999_999_999u64
        }))
        .expect("legacy cache entry parses");
        assert!(legacy.is_expired(), "pre-fix cache entry must refresh");
    }
}
