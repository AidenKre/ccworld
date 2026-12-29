//! What the window's title says: who waits for the person, so that the tab tells it while
//! ccworld is out of sight. Session names are untrusted text.
//!
//! Must not know: how a title is written.

use std::borrow::Cow;

use crate::model::types::{Activity, FleetView};
use crate::ui::select::stops;

/// The title while nobody waits.
const QUIET: &str = "ccworld";
/// The most chars of one name.
const NAME_CHARS: usize = 20;
/// The most chars of the names together; a tab has room for few.
const NAMES_CHARS: usize = 60;

/// The title for `view`: `2 need you: api, web` for the sessions that are blocked or failed,
/// the keeper's included, in the order `Tab` walks them; else `ccworld`. Sessions whose names
/// do not fit are counted as `+3`.
pub(super) fn title(view: &FleetView) -> Cow<'static, str> {
    let waiting: Vec<&str> = stops(view)
        .into_iter()
        .filter_map(|at| {
            let (session, name) = match at {
                Some(i) => view.ships.get(i).map(|s| (s, s.name.as_str()))?,
                None => view.keeper.as_ref().map(|s| (s, "keeper"))?,
            };
            matches!(
                session.activity,
                Activity::Blocked { .. } | Activity::Error { .. }
            )
            .then_some(name)
        })
        .collect();
    if waiting.is_empty() {
        return Cow::Borrowed(QUIET);
    }
    let mut names = String::new();
    let mut left = waiting.len();
    for name in &waiting {
        let name = shown(name);
        let joint = if names.is_empty() { "" } else { ", " };
        let used = names.chars().count() + joint.len() + name.chars().count();
        if !names.is_empty() && used > NAMES_CHARS {
            break;
        }
        names.push_str(joint);
        names.push_str(&name);
        left -= 1;
    }
    if left > 0 {
        names = format!("{names}, +{left}");
    }
    let verb = if waiting.len() == 1 { "needs" } else { "need" };
    Cow::Owned(format!("{} {verb} you: {names}", waiting.len()))
}

/// `name` without control characters and the marks that reorder text, cut to [`NAME_CHARS`].
fn shown(name: &str) -> String {
    let plain: String = name
        .chars()
        .filter(|c| {
            let reorders = matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            !c.is_control() && !reorders
        })
        .collect();
    let plain = plain.trim();
    if plain.is_empty() {
        return "unnamed".to_owned();
    }
    if plain.chars().count() <= NAME_CHARS {
        return plain.to_owned();
    }
    let mut cut: String = plain.chars().take(NAME_CHARS - 1).collect();
    cut.push('\u{2026}');
    cut
}

#[cfg(test)]
mod tests;
