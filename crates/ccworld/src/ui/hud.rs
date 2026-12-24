//! The heads-up display: the top bar with usage, fleet totals and notices, the rows under it
//! for the keeper's answer, and the boxed two-line detail panel for the selected session, which
//! also hosts the rename prompt.
//!
//! Must not know: files, terminal bytes, colours, notice wording (it places the strings it is
//! given) or where the picture ends.

mod bar;

use super::labels::TextGrid;
use super::rename::RenameState;
use super::text::{LocalTime, SEP, Seg, Tone, cells, detail_lines, fit, truncate};
use crate::model::names::MAX_NAME;
use crate::model::types::{FleetView, Session};
use crate::text::{clean, width};

/// Everything the display shows, borrowed for one frame.
pub struct Hud<'a> {
    /// The fleet: usage, totals.
    pub view: &'a FleetView,
    /// The session the panel describes.
    pub selected: Option<&'a Session>,
    /// The rename editor, when open.
    pub rename: Option<&'a RenameState>,
    /// Notices for the right of the top bar, already in plain words.
    pub notices: &'a [String],
    /// The clock, in milliseconds.
    pub now_ms: u64,
    /// The local time zone.
    pub local: LocalTime<'a>,
}

/// What the hint gains, after `Enter go`, where a porthole can be opened.
const PORTHOLE_KEY: &str = " · p porthole";
/// The keys, shown centred on the panel's bottom border.
pub const KEYS_HINT: &str = "hjkl move · Tab next · Enter go · r rename · L lighthouse · s settings · u usage · w watch · q quit";
/// Fewest columns a notice needs; with fewer left it is dropped, not squeezed.
pub const MIN_NOTICE_COLS: u16 = 12;
/// Blank columns kept between the top bar and the notices.
const NOTICE_GAP: u16 = 3;
/// Shown on the panel's second row at the right when a session is selected.
const SWITCH_HINT: &str = "Enter: switch to it";
/// Shown there instead where the terminal cannot switch windows.
const WHERE_HINT: &str = "Enter: where it runs";
/// Shown at the right of the second row while renaming.
const RENAME_HINT: &str = "Enter save · Esc cancel";
/// Shown on the panel when no session exists.
const EMPTY_TEXT: &str = "no Claude Code sessions running";
/// The panel's title while the lighthouse is selected.
const LIGHT_NAME: &str = "lighthouse";
/// The panel's second row while the lighthouse is selected.
const LIGHT_TEXT: &str = "the keeper: a Claude Code session of its own";
/// Shown at the right of that row.
const LIGHT_HINT: &str = "Enter: open the keeper";

/// `n` copies of `s` in the dim tone.
fn dim(s: &str, n: usize) -> Seg {
    (s.repeat(n), Tone::Dim)
}

/// A cleaned, shortened session name.
fn name_of(s: &str) -> String {
    truncate(&clean(s), MAX_NAME)
}

/// What [`draw_hud`] draws, as the words and nothing else: two of these are equal exactly when
/// they draw the same cells, so a caller that has drawn one may keep its cells while the next
/// is equal to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HudWords {
    /// `None` for a grid too small for the panel, which gets nothing.
    parts: Option<HudParts>,
}

/// The words of a top bar and panel that fit their grid.
#[derive(Clone, Debug, PartialEq, Eq)]
struct HudParts {
    /// Columns of the grid.
    cols: u16,
    /// Rows of the grid.
    rows: u16,
    /// The top bar, cut to its margins.
    bar: Vec<Seg>,
    /// The notices, cleaned and joined; empty when there are none.
    notice: String,
    /// The panel's title.
    name: String,
    /// The selected session's two lines.
    lines: Option<(Vec<Seg>, Vec<Seg>)>,
    /// The rename editor's session name and its cleaned buffer, while it is open.
    rename: Option<(String, String)>,
    /// Whether the key hint names the porthole.
    porthole: bool,
    /// Whether Enter says where a session runs rather than switching to it.
    says_where: bool,
}

impl HudWords {
    /// These words with the porthole's key in the hint, when `offered`: only where the
    /// terminal can open one.
    pub fn offer_porthole(&mut self, offered: bool) {
        if let Some(parts) = self.parts.as_mut() {
            parts.porthole = offered;
        }
    }
}

/// The words of the top bar and panel of `hud` for a grid of `cols` x `rows`, with the time and
/// the fleet already worked into them.
#[must_use]
pub fn hud_words(hud: &Hud, cols: u16, rows: u16) -> HudWords {
    let w = usize::from(cols);
    if w < 40 || rows < 5 {
        return HudWords { parts: None };
    }
    let notices: Vec<String> = hud
        .notices
        .iter()
        .map(|n| clean(n))
        .filter(|n| !n.is_empty())
        .collect();
    let notice = notices.join(SEP);
    let bar = fit(&bar::bar_for(hud, cols, &notice), w - 2);
    let lines = hud
        .selected
        .map(|s| detail_lines(s, hud.view, hud.now_ms, hud.local));
    let name = hud
        .selected
        .map_or_else(|| "ccworld".to_string(), |s| name_of(&s.name));
    let rename = hud.rename.map(|r| {
        let name = hud
            .view
            .ships
            .iter()
            .find(|s| s.id == r.id)
            .map_or_else(|| name_of(&r.id), |s| name_of(&s.name));
        (name, clean(&r.buffer))
    });
    HudWords {
        parts: Some(HudParts {
            cols,
            rows,
            bar,
            notice,
            name,
            lines,
            rename,
            porthole: false,
            says_where: false,
        }),
    }
}

/// Draws the top bar on row 0 and the detail panel on the last three rows. Other rows are not
/// touched. A grid too small for the panel gets nothing.
pub fn draw_hud(grid: &mut TextGrid, hud: &Hud) {
    put_hud(grid, &hud_words(hud, grid.cols(), grid.rows()));
}

/// Writes `words`, made for the size of `grid`, as [`draw_hud`] does.
pub fn put_hud(grid: &mut TextGrid, words: &HudWords) {
    put_bar(grid, words);
    put_panel(grid, words);
}

impl HudWords {
    /// Has the panel offer where a session runs, for a terminal that cannot switch to it.
    pub fn say_where(&mut self) {
        if let Some(parts) = &mut self.parts {
            parts.says_where = true;
        }
    }

    /// Whether `other` writes the same cells as `self` on every row but the top one, which
    /// [`put_bar`] writes.
    #[must_use]
    pub fn same_below_bar(&self, other: &HudWords) -> bool {
        match (&self.parts, &other.parts) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                let HudParts {
                    cols,
                    rows,
                    bar: _,
                    notice: _,
                    name,
                    lines,
                    rename,
                    porthole,
                    says_where,
                } = a;
                *cols == b.cols
                    && *rows == b.rows
                    && *name == b.name
                    && *lines == b.lines
                    && *rename == b.rename
                    && *porthole == b.porthole
                    && *says_where == b.says_where
            }
            _ => false,
        }
    }
}

/// Writes the top row of `words`: the bar and the notice beside it.
pub fn put_bar(grid: &mut TextGrid, words: &HudWords) {
    let Some(p) = &words.parts else {
        return;
    };
    let end = grid.put(1, 0, &p.bar);
    if !p.notice.is_empty()
        && let Some((start, text)) = place_notice(end, p.cols - 1, &p.notice)
    {
        grid.put(start, 0, &[(text, Tone::Alert)]);
    }
}

/// Writes the three rows of the detail panel of `words`.
fn put_panel(grid: &mut TextGrid, words: &HudWords) {
    let Some(p) = &words.parts else {
        return;
    };
    let w = usize::from(p.cols);
    let top = p.rows - 3;
    let one = p.lines.as_ref().map(|l| l.0.as_slice());
    grid.put(0, top, &title_row(w, &p.name, one));
    let second = p.lines.as_ref().map(|l| &l.1);
    let enter = if p.says_where {
        WHERE_HINT
    } else {
        SWITCH_HINT
    };
    let body = body_row(w, p.rename.as_ref(), second, enter);
    grid.put(0, top + 1, &body);
    grid.put(0, top + 2, &bottom_row(w, p.porthole));
}

/// Writes the lighthouse's two panel rows over the ones [`draw_hud`] wrote with no session
/// selected, for when the lighthouse is. While the keeper runs `keeper` is its session's name
/// and the two [`detail_lines`] of it, which take the places a selected ship's take; else the
/// panel says what the lighthouse is. The hint is the lighthouse's either way.
pub fn draw_lighthouse_panel(grid: &mut TextGrid, keeper: Option<(&str, &[Seg], &[Seg])>) {
    let (w, rows) = (usize::from(grid.cols()), grid.rows());
    if w < 40 || rows < 5 {
        return;
    }
    let idle = [(LIGHT_TEXT.to_string(), Tone::Quiet)];
    let (name, one, two) = match keeper {
        Some((name, one, two)) => (name_of(name), Some(one), two),
        None => (LIGHT_NAME.to_string(), None, idle.as_slice()),
    };
    grid.put(0, rows - 3, &title_row(w, &name, one));
    grid.put(0, rows - 2, &boxed_row(w, two, LIGHT_HINT));
}

/// The keeper's answer as the rows it takes under the top bar of a grid `cols` wide: one, or
/// two when it is longer than a row. An answer longer than both keeps its start and its end, so
/// the cause at the front and what to do about it at the back are both read.
#[must_use]
pub fn answer_lines(answer: &str, cols: u16) -> Vec<String> {
    let room = usize::from(cols.saturating_sub(2));
    let text = clean(answer);
    if width(&text) <= room {
        return vec![text];
    }
    let mut used = 0;
    let over = text.char_indices().find(|(_, c)| {
        used += width(c.encode_utf8(&mut [0; 4]));
        used > room
    });
    let full = over.map_or(text.len(), |(at, _)| at);
    // A space early in the row is not taken: it would leave most of the row empty and cut
    // that much more out of a long path.
    let space = text.split_at(full).0.rfind(' ');
    let (first, rest) = text.split_at(space.filter(|at| *at > full / 2).unwrap_or(full));
    vec![first.to_string(), tail_of(rest.trim_start(), room)]
}

/// Writes the rows of [`answer_lines`] from row 1 down, from column 1.
pub fn draw_answer(grid: &mut TextGrid, lines: &[String]) {
    for (row, line) in (1..).zip(lines) {
        grid.put(1, row, &[(line.clone(), Tone::Alert)]);
    }
}

/// Where the notice text goes: it ends at `edge` (the column of the panel's right border),
/// starts at least `NOTICE_GAP` after the bar's end `end`, and is cut to fit. `None` when fewer
/// than `MIN_NOTICE_COLS` remain.
fn place_notice(end: u16, edge: u16, text: &str) -> Option<(u16, String)> {
    let room = edge.saturating_sub(end + NOTICE_GAP);
    if room < MIN_NOTICE_COLS {
        return None;
    }
    let text = truncate(text, usize::from(room));
    let start = edge - u16::try_from(width(&text)).unwrap_or(room);
    Some((start, text))
}

/// The panel's top border: `╭─ name ── line one ───╮`, `w` cells.
fn title_row(w: usize, name: &str, one: Option<&[Seg]>) -> Vec<Seg> {
    let mut out = vec![dim("╭─ ", 1), (name.to_string(), Tone::Bright)];
    if let Some(one) = one {
        out.push(dim(" ── ", 1));
        // Room is kept for the closing space and the corner.
        let room = w.saturating_sub(cells(&out) + 2);
        out.extend(fit(one, room));
    }
    out.push(dim(" ", 1));
    let fill = w.saturating_sub(cells(&out) + 1);
    out.push(dim("─", fill));
    out.push(dim("╮", 1));
    out
}

/// The last `max` cells of `s`, led by `…` when something was dropped; a wide char is never
/// split.
fn tail_of(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let mut used = 1;
    let mut kept: Vec<char> = Vec::new();
    for c in s.chars().rev() {
        used += width(c.encode_utf8(&mut [0; 4]));
        if used > max {
            break;
        }
        kept.push(c);
    }
    let mut out = String::from("…");
    out.extend(kept.iter().rev());
    out
}

/// The panel's inner row: line two, or the rename prompt of the session named `.0` with the
/// text `.1` typed so far, or the empty-fleet words.
fn body_row(
    w: usize,
    rename: Option<&(String, String)>,
    two: Option<&Vec<Seg>>,
    enter: &str,
) -> Vec<Seg> {
    let hint = match (rename, two) {
        (Some(_), _) => RENAME_HINT,
        (None, Some(_)) => enter,
        (None, None) => "",
    };
    let room = room_beside(w, hint);
    let content = if let Some((name, typed)) = rename {
        let lead = format!("rename {name}: ");
        // The cursor takes one cell; the typed text keeps what is left, from its end.
        let left = room.saturating_sub(width(&lead) + 1);
        vec![
            ("rename ".to_string(), Tone::Quiet),
            (name.clone(), Tone::Bright),
            (": ".to_string(), Tone::Quiet),
            (tail_of(typed, left), Tone::Text),
            ("\u{258F}".to_string(), Tone::Alert),
        ]
    } else if let Some(two) = two {
        two.clone()
    } else {
        vec![(EMPTY_TEXT.to_string(), Tone::Quiet)]
    };
    boxed_row(w, &content, hint)
}

/// Cells left for the content of a panel row that ends in `hint`.
fn room_beside(w: usize, hint: &str) -> usize {
    let hint_w = width(hint);
    w.saturating_sub(4 + hint_w + usize::from(hint_w > 0))
}

/// A row inside the panel's borders: `content` at the left, cut to leave room for `hint` at
/// the right.
fn boxed_row(w: usize, content: &[Seg], hint: &str) -> Vec<Seg> {
    let mut out = vec![dim("│ ", 1)];
    out.extend(fit(content, room_beside(w, hint)));
    let tail = vec![(hint.to_string(), Tone::Dim), dim(" │", 1)];
    let gap = w.saturating_sub(cells(&out) + cells(&tail));
    out.push((" ".repeat(gap), Tone::Text));
    out.extend(tail);
    out
}

/// The panel's bottom border with the key hint centred.
fn bottom_row(w: usize, porthole: bool) -> Vec<Seg> {
    let inner = w - 2;
    let mut keys = KEYS_HINT.to_owned();
    if porthole {
        keys = keys.replace("Enter go", &["Enter go", PORTHOLE_KEY].concat());
    }
    let hint = truncate(&format!(" {keys} "), inner);
    let rest = inner - width(&hint);
    let left = rest / 2;
    vec![
        dim("╰", 1),
        dim("─", left),
        (hint, Tone::Dim),
        dim("─", rest - left),
        dim("╯", 1),
    ]
}

#[cfg(test)]
mod tests;
