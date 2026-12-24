//! The words for how big a finished turn was (decision 0201), told only while the ship says
//! done.
//!
//! Must not know: files, pixels, the terminal.

use super::{SEP, ago};
use crate::model::types::{Activity, FleetView, Session};

/// How big the turn `s` finished was, as far as it is known: `took 38m · 14 files edited`.
pub(super) fn words(s: &Session, view: &FleetView) -> Option<String> {
    let size = view.turns.get(&s.id)?;
    if !matches!(s.activity, Activity::Done { .. }) {
        return None;
    }
    let mut words = format!("took {}", ago(size.took_ms));
    if size.files > 0 {
        let more = if size.more { "+" } else { "" };
        let noun = if size.files == 1 && !size.more {
            "file"
        } else {
            "files"
        };
        words = format!("{words}{SEP}{}{more} {noun} edited", size.files);
    }
    Some(words)
}
