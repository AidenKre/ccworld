//! The settings screen: which row is selected, what each key does to the values, and the box
//! drawn over an already composed frame, the keeper's launch profile included.
//!
//! Must not know: files, usage, how a change is saved or applied, terminal bytes.

mod keeper;

use ccworld_term::{Cell, Frame, Key, MAX_SCALE, Rgb, Style};

use crate::clock::Hours;
#[cfg(doc)]
use crate::prefs::ICE_START_MAX;
use crate::prefs::{Prefs, SeaIce};
use crate::text::{clean, truncate, width};
use crate::ui::compose::tone_rgb;
use crate::ui::text::Tone;
use crate::world::snowfall::Snow;

/// Box width in cells.
const BOX_W: u16 = 56;
/// Cells of box that are not rows: borders, blank lines, the keeper's lines, and the file,
/// problem and key lines.
const BOX_EXTRA: u16 = 7 + keeper::LINES;
/// Left edge of the text inside the box, from the box's left edge.
const INSET: u16 = 2;
/// Cells a line of text may take inside the box.
const INNER: usize = (BOX_W - 2 * INSET) as usize;
/// Cells the row labels take, so the values line up.
const LABEL_W: usize = 16;
/// The fill of every box.
pub(super) const BG: Rgb = Rgb::new(8, 10, 16);
/// The key line.
const KEYS: &str = "j k move · h l change · esc close";

/// One setting: its words and how a key changes it.
struct Row {
    label: &'static str,
    value: fn(&Prefs) -> String,
    change: fn(&mut Prefs, bool),
}

/// How many rows there are.
const ROW_COUNT: u16 = 6;

/// How far one key moves where the sea ice starts, in percent.
const ICE_START_STEP: u8 = 5;

/// The largest start the row offers; the file may hold up to [`ICE_START_MAX`].
const ICE_START_TOP: u8 = 95;

/// The next step of the ice start from `start`, wrapping round like the other rows: a value
/// between steps, as a hand-edited file may give, moves to the step on the side pressed.
fn step_ice_start(start: u8, forward: bool) -> u8 {
    let below = start - start % ICE_START_STEP;
    match (forward, start) {
        (true, s) if s >= ICE_START_TOP => 0,
        (true, _) => below + ICE_START_STEP,
        (false, 0) => ICE_START_TOP,
        (false, s) if s > ICE_START_TOP => ICE_START_TOP,
        (false, s) if s == below => below - ICE_START_STEP,
        (false, _) => below,
    }
}

/// The next snow from `snow` toward more, or toward less when not `forward`, wrapping round
/// from extra heavy to off and back.
fn step_snow(snow: Snow, forward: bool) -> Snow {
    let all = Snow::ALL;
    let at = all.iter().position(|&s| s == snow).unwrap_or(0);
    all[(at + if forward { 1 } else { all.len() - 1 }) % all.len()]
}

/// `s` in cells, as a column offset; cleaned text never comes near the limit.
fn cells(s: &str) -> u16 {
    u16::try_from(width(s)).unwrap_or(u16::MAX)
}

/// The rows, top to bottom.
const ROWS: [Row; ROW_COUNT as usize] = [
    Row {
        label: "sea ice follows",
        value: |p| match p.sea_ice {
            SeaIce::Auto => "auto (5-hour if your plan has one)".to_string(),
            SeaIce::FiveHour => "5-hour limit".to_string(),
            SeaIce::SevenDay => "7-day limit".to_string(),
        },
        change: |p, forward| {
            p.sea_ice = match (p.sea_ice, forward) {
                (SeaIce::Auto, true) | (SeaIce::SevenDay, false) => SeaIce::FiveHour,
                (SeaIce::FiveHour, true) | (SeaIce::Auto, false) => SeaIce::SevenDay,
                (SeaIce::SevenDay, true) | (SeaIce::FiveHour, false) => SeaIce::Auto,
            };
        },
    },
    Row {
        label: "ice starts at",
        value: |p| format!("{}% of the limit", p.ice_start),
        change: |p, forward| p.ice_start = step_ice_start(p.ice_start, forward),
    },
    Row {
        label: "notifications",
        value: |p| on_off(p.notifications),
        change: |p, _| p.notifications = !p.notifications,
    },
    Row {
        label: "clock",
        value: |p| match p.hours {
            Hours::TwentyFour => "24-hour (13:05)".to_string(),
            Hours::Twelve => "12-hour (1:05 PM)".to_string(),
        },
        change: |p, _| {
            p.hours = match p.hours {
                Hours::TwentyFour => Hours::Twelve,
                Hours::Twelve => Hours::TwentyFour,
            };
        },
    },
    Row {
        label: "snow",
        value: |p| match p.snow {
            Snow::ExtraHeavy => "extra heavy".to_string(),
            other => other.word().to_string(),
        },
        change: |p, forward| p.snow = step_snow(p.snow, forward),
    },
    Row {
        label: "keeper safety",
        value: |p| on_off(p.keeper.safety),
        change: |p, _| p.keeper.safety = !p.keeper.safety,
    },
];

fn on_off(on: bool) -> String {
    if on { "on" } else { "off" }.to_string()
}

/// What a key did to the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScreenAction {
    /// Nothing the caller needs to act on.
    None,
    /// The screen should close.
    Close,
    /// A value changed; these are the new settings to save.
    Changed(Prefs),
}

/// What the caller tells the screen about the world around it.
pub struct ScreenInfo<'a> {
    /// The settings file's path.
    pub path: &'a str,
    /// The home directory, shown as `~` at the start of the path; empty for none.
    pub home: &'a str,
    /// Why the file could not be read, if so.
    pub problem: Option<&'a str>,
    /// Per row, a note that its current choice cannot work right now.
    pub hints: &'a [Option<String>],
}

/// The open settings screen.
pub struct SettingsScreen {
    row: usize,
    prefs: Prefs,
}

impl SettingsScreen {
    /// Opens on the first row showing `prefs`.
    #[must_use]
    pub fn open(prefs: &Prefs) -> SettingsScreen {
        SettingsScreen {
            row: 0,
            prefs: prefs.clone(),
        }
    }

    /// Applies one key; a value change returns the new settings.
    pub fn key(&mut self, k: Key) -> ScreenAction {
        let n = ROWS.len();
        match k {
            Key::Esc | Key::Char('s' | 'q') => return ScreenAction::Close,
            Key::Char('j') | Key::Down => self.row = (self.row + 1) % n,
            Key::Char('k') | Key::Up => self.row = (self.row + n - 1) % n,
            Key::Char('h') | Key::Left => return self.change(false),
            Key::Char('l' | ' ') | Key::Right | Key::Enter => return self.change(true),
            _ => {}
        }
        ScreenAction::None
    }

    fn change(&mut self, forward: bool) -> ScreenAction {
        (ROWS[self.row].change)(&mut self.prefs, forward);
        ScreenAction::Changed(self.prefs.clone())
    }

    /// The settings as shown.
    #[must_use]
    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    /// Shows `p` instead, as after a reload from disk; the selected row stays.
    pub fn set_prefs(&mut self, p: &Prefs) {
        self.prefs = p.clone();
    }

    /// Draws the box centred over `frame`, or nothing when the frame cannot hold it: the app
    /// shows only the window's size message then, and the screen gets no keys (R30). Returns
    /// the box drawn, as left column, top row, columns and rows.
    pub fn draw(&self, frame: &mut Frame, info: &ScreenInfo) -> Option<(u16, u16, u16, u16)> {
        let h = ROW_COUNT + BOX_EXTRA;
        if frame.cols() < BOX_W || frame.rows() < h {
            return None;
        }
        let (x, y) = ((frame.cols() - BOX_W) / 2, (frame.rows() - h) / 2);
        clear_blocks(frame, (x, y), (BOX_W, h));
        draw_box(frame, (x, y), (BOX_W, h));
        for i in 0..ROW_COUNT {
            self.draw_row(frame, (x + INSET, y + 2 + i), usize::from(i), info);
        }
        let under_rows = (x + INSET, y + 2 + ROW_COUNT);
        keeper::draw(frame, under_rows, &self.prefs.keeper, info.home);
        let below = y + 2 + ROW_COUNT + keeper::LINES;
        let path = left_truncate(&clean(&shown_path(info.path, info.home)), INNER - 6);
        put(
            frame,
            x + INSET,
            below + 1,
            &format!("file: {path}"),
            Tone::Text,
        );
        if let Some(p) = info.problem {
            let text = truncate(&clean(p), INNER);
            put(frame, x + INSET, below + 2, &text, Tone::Danger);
        }
        put(frame, x + INSET, below + 3, KEYS, Tone::Quiet);
        Some((x, y, BOX_W, h))
    }

    /// One row at `(col, row)`: marker, label, value and the hint beside it.
    fn draw_row(&self, frame: &mut Frame, (col, row): (u16, u16), i: usize, info: &ScreenInfo) {
        let (marker, label_tone) = if i == self.row {
            ("›", Tone::Bright)
        } else {
            (" ", Tone::Text)
        };
        let label = format!("{marker} {:<w$}", ROWS[i].label, w = LABEL_W);
        put(frame, col, row, &label, label_tone);
        let value = truncate(&clean(&(ROWS[i].value)(&self.prefs)), INNER - width(&label));
        let value_col = col + cells(&label);
        put(frame, value_col, row, &value, Tone::Alert);
        if let Some(Some(hint)) = info.hints.get(i) {
            let room = INNER.saturating_sub(width(&label) + width(&value) + 1);
            let hint = truncate(&clean(hint), room);
            put(
                frame,
                value_col + cells(&value) + 1,
                row,
                &hint,
                Tone::Quiet,
            );
        }
    }
}

/// `path` with a leading `home` shown as `~`.
pub(crate) fn shown_path(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_string(),
    }
}

/// Cuts `s` to at most `max` cells from the left, starting with `…` when something was cut.
/// A wide char is never split. Expects cleaned input.
fn left_truncate(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 1;
    for c in s.chars().rev() {
        used += width(c.encode_utf8(&mut [0; 4]));
        if used > max {
            break;
        }
        kept.push(c);
    }
    kept.push('…');
    kept.iter().rev().collect()
}

/// Writes `text` from (`col`, `row`), a wide char taking its cell and the one after. A wide
/// char of the frame that the text cuts in two loses both halves.
pub(super) fn put(frame: &mut Frame, col: u16, row: u16, text: &str, tone: Tone) {
    let style = Style {
        fg: tone_rgb(tone),
        bg: BG,
        bold: tone.is_bold(),
    };
    let mut c = col;
    for ch in text.chars() {
        lay(frame, c, row, Cell::Glyph { ch, style });
        c += 1;
        if width(ch.encode_utf8(&mut [0; 4])) == 2 {
            lay(frame, c, row, Cell::Covered);
            c += 1;
        }
    }
}

/// Sets the cell at (`col`, `row`) to `cell`, turning the other half of a wide char it breaks
/// into a space: a wide glyph with no `Covered` after it, or a `Covered` with no glyph before
/// it, makes the frame diff lose track of the cursor and shift the rest of the row.
fn lay(frame: &mut Frame, col: u16, row: u16, cell: Cell) {
    let blank = |style| Cell::Glyph { ch: ' ', style };
    if let (Some(Cell::Covered), Some(before)) = (frame.get(col, row), col.checked_sub(1))
        && let Some(Cell::Glyph { style, .. }) = frame.get(before, row)
    {
        frame.set(before, row, blank(style));
    }
    if let Cell::Glyph { style, .. } = cell
        && matches!(frame.get(col, row), Some(Cell::Glyph { .. }))
        && frame.get(col.saturating_add(1), row) == Some(Cell::Covered)
        && !in_block(frame, col.saturating_add(1), row)
    {
        frame.set(col + 1, row, blank(style));
    }
    frame.set(col, row, cell);
}

/// Whether the `Covered` cell at (`col`, `row`) is inside an enlarged character's block rather
/// than the right half of a wide char.
fn in_block(frame: &Frame, col: u16, row: u16) -> bool {
    (0..MAX_SCALE).any(|dr| {
        (0..MAX_SCALE).any(|dc| match (col.checked_sub(dc.into()), row.checked_sub(dr.into())) {
            (Some(c), Some(r)) => {
                matches!(frame.get(c, r), Some(Cell::Scaled { scale, .. }) if dc < scale && dr < scale)
            }
            _ => false,
        })
    })
}

/// Replaces with spaces every enlarged character whose block touches the `(w, h)` rectangle at
/// `(x, y)`, the whole block, because the terminal erases a block when only part of it is
/// written and a `Covered` cell left without its origin is never drawn.
pub(super) fn clear_blocks(frame: &mut Frame, (x, y): (u16, u16), (w, h): (u16, u16)) {
    let reach = u16::from(MAX_SCALE) - 1;
    for r in y.saturating_sub(reach)..(y + h).min(frame.rows()) {
        for c in x.saturating_sub(reach)..(x + w).min(frame.cols()) {
            if let Some(Cell::Scaled { scale, style, .. }) = frame.get(c, r) {
                let side = u16::from(scale);
                if c + side > x && r + side > y {
                    for rr in r..r + side {
                        for cc in c..c + side {
                            frame.set(cc, rr, Cell::Glyph { ch: ' ', style });
                        }
                    }
                }
            }
        }
    }
}

/// Fills the `(w, h)` box at `(x, y)` and draws its border.
pub(super) fn draw_box(frame: &mut Frame, (x, y): (u16, u16), (w, h): (u16, u16)) {
    let blank = " ".repeat(usize::from(w));
    for r in 0..h {
        put(frame, x, y + r, &blank, Tone::Text);
    }
    let bar = "─".repeat(usize::from(w) - 2);
    put(frame, x, y, &format!("┌{bar}┐"), Tone::Dim);
    put(frame, x, y + h - 1, &format!("└{bar}┘"), Tone::Dim);
    for r in 1..h - 1 {
        put(frame, x, y + r, "│", Tone::Dim);
        put(frame, x + w - 1, y + r, "│", Tone::Dim);
    }
}

#[cfg(test)]
mod tests;
