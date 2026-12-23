//! The words for a working session that shows no sign of life.
//!
//! Must not know: files, terminal bytes, colours, where anything is placed.

use super::ago;
use crate::model::types::Session;

#[cfg(test)]
mod tests;

/// `quiet 18m` while `s` shows no sign of life; see [`Session::quiet_ms`].
pub(super) fn words(s: &Session, now_ms: u64) -> Option<String> {
    s.quiet_ms(now_ms).map(|age| format!("quiet {}", ago(age)))
}
