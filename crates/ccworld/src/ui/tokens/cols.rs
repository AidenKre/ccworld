//! The table's columns: what each is called, how wide, how its cell reads and how the rows are
//! ordered by it.
//!
//! Must not know: where on the screen anything goes, colours.

use super::Sort;
use super::num::{percent, short_count};
use crate::text::{clean, truncate, width};
use crate::tokens::Label;
use crate::tokens::range::Row;

/// Cells between two columns.
pub(super) const GAP: usize = 2;

/// One column after the session's.
pub(super) struct Col {
    /// The header.
    pub title: &'static str,
    /// Cells it takes.
    pub width: usize,
    /// Written from the left edge, not the right.
    pub left: bool,
    /// What choosing it as the sort column means; `None` for a column that is not sortable.
    pub sort: Option<Sort>,
    /// The cell of a row.
    pub cell: fn(&Row) -> String,
}

/// The columns after the session's, left to right.
pub(super) const COLS: [Col; 8] = [
    Col {
        title: "State",
        width: 5,
        left: true,
        sort: None,
        cell: |r| match (r.session.is_empty(), r.live) {
            (true, _) => String::new(),
            (false, true) => "live".to_owned(),
            (false, false) => "ended".to_owned(),
        },
    },
    Col {
        title: "Output",
        width: 6,
        left: false,
        sort: Some(Sort::Output),
        cell: |r| short_count(r.tally.counts.output),
    },
    Col {
        title: "Share",
        width: 5,
        left: false,
        sort: Some(Sort::Share),
        cell: |r| percent(r.share_permille),
    },
    Col {
        title: "Input",
        width: 6,
        left: false,
        sort: Some(Sort::Input),
        cell: |r| short_count(r.tally.counts.input),
    },
    Col {
        title: "Cache write",
        width: 11,
        left: false,
        sort: Some(Sort::CacheWrite),
        cell: |r| short_count(r.tally.counts.cache_write),
    },
    Col {
        title: "Cache read",
        width: 10,
        left: false,
        sort: Some(Sort::CacheRead),
        cell: |r| short_count(r.tally.counts.cache_read),
    },
    Col {
        title: "Cold",
        width: 4,
        left: false,
        sort: Some(Sort::Cold),
        cell: |r| percent(r.cold_permille),
    },
    Col {
        title: "Subagents",
        width: 9,
        left: false,
        sort: Some(Sort::Subagents),
        cell: |r| short_count(r.tally.subagent_output),
    },
];

/// Cells the columns after the session's take, gaps included, with the gap before each.
pub(super) fn fixed_width() -> usize {
    COLS.iter().map(|c| GAP + c.width).sum()
}

/// What a row is sorted by under `sort`; a row with no value sorts after every row with one.
pub(super) fn sort_key(sort: Sort, row: &Row) -> Option<u64> {
    let counts = &row.tally.counts;
    match sort {
        Sort::Output => Some(counts.output),
        Sort::Share => row.share_permille.map(u64::from),
        Sort::Input => Some(counts.input),
        Sort::CacheWrite => Some(counts.cache_write),
        Sort::CacheRead => Some(counts.cache_read),
        Sort::Cold => row.cold_permille.map(u64::from),
        Sort::Subagents => Some(row.tally.subagent_output),
    }
}

/// Who a row is, as [`who`] says it.
pub(super) fn session_text(row: &Row, max: usize) -> String {
    who(&row.session, &row.label, max)
}

/// Who the session `session` with `label` is, in at most `max` cells: `name · folder`, either
/// alone when the other is missing or the same, and for a session with neither the start of its
/// id.
pub(in crate::ui) fn who(session: &str, label: &Label, max: usize) -> String {
    let (name, folder) = (clean(&label.name), clean(&label.folder));
    let text = match (name.is_empty(), folder.is_empty()) {
        (false, false) if name != folder => format!("{name} · {folder}"),
        (false, _) => name,
        (true, false) => folder,
        (true, true) if label.keeper => "keeper".to_owned(),
        (true, true) => clean(session).chars().take(8).collect(),
    };
    truncate(&text, max)
}

/// `text` padded with spaces to `cols` cells, on the left for a right-aligned cell.
pub(in crate::ui) fn aligned(text: &str, cols: usize, left: bool) -> String {
    let pad = " ".repeat(cols.saturating_sub(width(text)));
    if left {
        format!("{text}{pad}")
    } else {
        format!("{pad}{text}")
    }
}
