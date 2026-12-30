//! Reads the error a transcript line carries, and the plan quota it may name.
//!
//! Must not know: how the error changes a session's state.

use super::{ApiError, QuotaHit};
use crate::clock::plausible_epoch_s;
use crate::text::clean;
use ccworld_json::Value;

/// The error an `isApiErrorMessage` line names; a plan limit is a `rate_limit` whose
/// `quotaLimits.status` is `rejected`.
///
/// A quota whose reset time is not plausible is dropped, so the error counts as a rate limit
/// without a quota instead of a plan limit that never ends. An error of the limit `before`
/// names, told by its reset time, keeps the moment that one was hit.
pub(super) fn api_error(v: &Value, ts_ms: u64, before: Option<&ApiError>) -> ApiError {
    let kind = v
        .get("error")
        .and_then(Value::as_str)
        .map_or_else(|| "unknown".to_owned(), clean);
    let quota = v.get("quotaLimits").filter(|q| {
        kind == "rate_limit" && q.get("status").and_then(Value::as_str) == Some("rejected")
    });
    let quota = quota.and_then(|q| {
        let resets_at_s = q.get("resetsAt")?.as_u64().and_then(plausible_epoch_s)?;
        let same = before
            .and_then(|e| e.quota.as_ref())
            .filter(|b| b.resets_at_s == resets_at_s);
        Some(QuotaHit {
            window: q
                .get("rateLimitType")
                .and_then(Value::as_str)
                .map_or_else(|| "unknown".to_owned(), clean),
            resets_at_s,
            hit_ms: same.map_or(ts_ms, |b| b.hit_ms.min(ts_ms)),
        })
    });
    ApiError { ts_ms, kind, quota }
}
