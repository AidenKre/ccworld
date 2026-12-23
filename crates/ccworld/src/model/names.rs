//! Display names for sessions: a ccworld rename, else the name Claude Code was given by the
//! user, else the folder; clashes are told apart by branch, then by start order.
//!
//! Must not know: files, pixels, the terminal, the UI.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::text::{clean, truncate, width};

/// The most cells a display name takes, anywhere it is kept, edited or shown.
pub const MAX_NAME: usize = 40;

/// What the naming rules need to know about one session.
pub struct NameInput<'a> {
    /// The session id; the key of the result.
    pub id: &'a str,
    /// The session's working directory; its last part is the fallback name.
    pub cwd: &'a Path,
    /// The name Claude Code reports, if any.
    pub claude_name: Option<&'a str>,
    /// Where that name came from; only a source other than `derived` makes it count.
    pub name_source: Option<&'a str>,
    /// The git branch, used to tell sessions of one folder apart.
    pub branch: Option<&'a str>,
    /// A rename made in ccworld; always wins.
    pub custom: Option<&'a str>,
    /// When the session started, for numbering.
    pub started_ms: u64,
}

/// The cleaned, non-empty form of `s`.
fn usable(s: Option<&str>) -> Option<String> {
    let c = clean(s?).trim().to_string();
    (!c.is_empty()).then_some(c)
}

/// The name before clashes are resolved or any cut to [`MAX_NAME`].
pub fn base_name(input: &NameInput) -> String {
    let claude = match input.name_source {
        Some(src) if src != "derived" => usable(input.claude_name),
        _ => None,
    };
    usable(input.custom).or(claude).unwrap_or_else(|| {
        let folder = input.cwd.file_name().map_or_else(
            || input.cwd.to_string_lossy().into_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        usable(Some(&folder)).unwrap_or_else(|| "?".to_string())
    })
}

/// Names every session by the rules; the result has one entry per distinct input id.
///
/// Sessions sharing a base name get ` <branch>` appended; if that still clashes, the later
/// starts get ` 2`, ` 3`. Every name is cut to [`MAX_NAME`] cells.
pub fn display_names(inputs: &[NameInput]) -> BTreeMap<String, String> {
    let mut order: Vec<&NameInput> = inputs.iter().collect();
    order.sort_by(|a, b| (a.started_ms, a.id).cmp(&(b.started_ms, b.id)));
    let bases: Vec<String> = order.iter().map(|i| base_name(i)).collect();
    let mut shared: BTreeMap<&str, usize> = BTreeMap::new();
    for b in &bases {
        *shared.entry(b).or_default() += 1;
    }
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut out = BTreeMap::new();
    for (input, base) in order.iter().zip(&bases) {
        let mut stem = base.clone();
        if shared.get(base.as_str()).copied().unwrap_or(0) > 1
            && let Some(branch) = usable(input.branch)
        {
            stem = format!("{base} {branch}");
        }
        let mut name = truncate(&stem, MAX_NAME);
        let mut n = 2;
        while taken.contains(&name) {
            let suffix = format!(" {n}");
            let room = MAX_NAME - width(&suffix);
            name = format!("{}{suffix}", truncate(&stem, room));
            n += 1;
        }
        taken.insert(name.clone());
        out.insert(input.id.to_string(), name);
    }
    out
}

#[cfg(test)]
mod tests;
