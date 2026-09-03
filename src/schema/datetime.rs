use chrono::SecondsFormat;
use serde_json::Value;
use sqlx::types::chrono::{DateTime, Utc};

/// Serialize a `DateTime<Utc>` to JSON string using RFC3339 with `Z` suffix.
///
/// Uses `SecondsFormat::AutoSi` and `use_z = true` so the output is e.g.
/// `2026-08-30T17:24:27.614Z` instead of `+00:00`.
pub fn serialize_dt(dt: &DateTime<Utc>) -> Option<Value> {
    Some(Value::String(
        dt.to_rfc3339_opts(SecondsFormat::AutoSi, true),
    ))
}

/// Serialize an `Option<DateTime<Utc>>` to JSON.
pub fn serialize_dt_opt(opt: &Option<DateTime<Utc>>) -> Option<Value> {
    match opt {
        Some(dt) => serialize_dt(dt),
        None => Some(Value::Null),
    }
}
