//! Drawing the porthole: a box over the harbour that shows what another session's window
//! shows, under its name and state, with a line that says what the keys do now. While keys go
//! to that session the frame and the title say so loudly.
//!
//! A window larger than the box shows its bottom, where the prompt and a permission dialog
//! are, or as far above it as the view was moved, and is cut on the right; the key line says
//! what was left out. Where the window shows an image the box shows an empty frame of its
//! size that says so.
//!
//! Must not know: keys, how the screen is read, or how anything is sent.

use ccworld_term::pane::IMAGE_CELL;
use ccworld_term::{Cell, Frame, PaneCell, PaneColor, PaneStyle, Rgb, ScreenText, Style};

use crate::text::{clean, truncate, width};
use crate::ui::compose::tone_rgb;
use crate::ui::settings::{BG, clear_blocks, draw_box, put};
use crate::ui::text::Tone;

mod image;
#[cfg(test)]
mod tests;

/// Cells between the window's sides and the box.
const MARGIN_X: u16 = 4;
/// Rows between the window's top and bottom and the box.
const MARGIN_Y: u16 = 3;
/// Widest the box gets.
const MAX_W: u16 = 240;
/// Tallest it gets.
const MAX_H: u16 = 60;
/// Narrowest and lowest it is drawn: below these the window is too small for the picture too.
const MIN_W: u16 = 88;
const MIN_H: u16 = 16;
/// Cells from the box's edge to its text.
const INSET: u16 = 2;

/// What the keys do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keys<'a> {
    /// They are the porthole's: typing can be started.
    Look,
    /// They go to the session.
    Type,
    /// Typing ended by itself, for this reason, and waits to be acknowledged.
    Stopped(&'a str),
}

/// What the porthole shows.
#[derive(Clone, Copy, Debug)]
pub struct PortholeView<'a> {
    /// The session's name, as it came.
    pub name: &'a str,
    /// Its state in words, or nothing.
    pub state: &'a str,
    /// What its window shows.
    pub screen: Option<&'a ScreenText>,
    /// Rows the view is above the bottom of the screen.
    pub up: usize,
    /// Whether the view or the session is away from the live end.
    pub moved: bool,
    /// Whether nothing further up can be shown, and that was just asked for.
    pub no_more: bool,
    /// Why there is nothing to show.
    pub problem: Option<&'a str>,
    /// What the keys do now.
    pub keys: Keys<'a>,
}

/// The box in a frame of (columns, rows), as left column, top row, columns and rows; `None`
/// when the frame cannot hold it.
fn box_of((cols, rows): (u16, u16)) -> Option<(u16, u16, u16, u16)> {
    let w = cols.saturating_sub(2 * MARGIN_X).min(MAX_W);
    let h = rows.saturating_sub(2 * MARGIN_Y).min(MAX_H);
    (w >= MIN_W && h >= MIN_H).then(|| ((cols - w) / 2, (rows - h) / 2, w, h))
}

/// The cell of `screen`, as (column, row), that a box drawn `up` rows above its bottom shows
/// at the frame's cell `at`; `None` outside the part of the box that shows the screen.
pub fn cell_at(
    frame: (u16, u16),
    screen: &ScreenText,
    up: usize,
    at: (u16, u16),
) -> Option<(u16, u16)> {
    let (x, y, w, h) = box_of(frame)?;
    let col = at.0.checked_sub(x + INSET).filter(|&c| c < w - 2 * INSET)?;
    let line = usize::from(at.1.checked_sub(y + 1)?);
    let rows = usize::from(h - 3);
    let row = hidden_rows(screen, rows).saturating_sub(up) + line;
    let shown = line < rows && row < used_rows(screen);
    Some((col, u16::try_from(row).ok().filter(|_| shown)?))
}

/// Draws the box over `frame`, or nothing when the frame cannot hold it. Returns the box
/// drawn, as left column, top row, columns and rows.
pub fn draw(frame: &mut Frame, view: &PortholeView) -> Option<(u16, u16, u16, u16)> {
    let (x, y, w, h) = box_of((frame.cols(), frame.rows()))?;
    clear_blocks(frame, (x, y), (w, h));
    draw_box(frame, (x, y), (w, h));
    let typing = view.keys == Keys::Type;
    if typing {
        loud_border(frame, (x, y), (w, h));
    }
    let inner = usize::from(w - 2 * INSET);
    let name = clean(view.name);
    let (title, tone) = if typing {
        (format!(" TYPING INTO {name} · Ctrl-] stops "), Tone::Alert)
    } else if view.state.is_empty() {
        (format!(" {name} "), Tone::Bright)
    } else {
        (format!(" {name} · {} ", clean(view.state)), Tone::Bright)
    };
    put(frame, x + INSET, y, &truncate(&title, inner), tone);
    let rows = usize::from(h - 3);
    let area = (x + INSET, y + 1);
    let cut = view.screen.map(|s| {
        // Enter is the session's while typing, and does nothing after typing has stopped.
        let label = if view.keys == Keys::Look {
            image::ENTER_LABEL
        } else {
            image::TAB_LABEL
        };
        lay_screen(frame, area, (inner, rows), (view.up, label), s)
    });
    if let Some(problem) = view.problem {
        let text = truncate(&clean(problem), inner);
        let left = (inner - width(&text)) / 2;
        let left = x + INSET + u16::try_from(left).unwrap_or(0);
        put(frame, left, y + h / 2, &text, Tone::Alert);
    } else if view.screen.is_none() {
        put(frame, x + INSET, y + 1, "reading the window…", Tone::Quiet);
    }
    let (line, tone) = key_line(view, cut.unwrap_or_default(), inner);
    put(frame, x + INSET, y + h - 2, &truncate(&line, inner), tone);
    Some((x, y, w, h))
}

/// The line under the screen, `room` cells wide. Enter is named while looking only where that
/// pushes nothing out of it.
fn key_line(view: &PortholeView, cut: Cut, room: usize) -> (String, Tone) {
    match view.keys {
        Keys::Look => {
            let line = and_cut(look_line(view, cut), cut);
            let enter = format!("Enter goes to its tab · {line}");
            let fits = view.screen.is_some() && width(&enter) <= room;
            (if fits { enter } else { line }, Tone::Quiet)
        }
        Keys::Type => (and_cut(type_line(view), cut), Tone::Alert),
        Keys::Stopped(why) => {
            let line = format!("typing stopped: {why} · Esc to go on");
            (and_cut(line, cut), Tone::Alert)
        }
    }
}

/// `line` with what was left out of the screen after it.
fn and_cut(mut line: String, cut: Cut) -> String {
    let rows: Vec<String> = [(cut.above, "above"), (cut.below, "below")]
        .iter()
        .filter(|(n, _)| *n > 0)
        .enumerate()
        .map(|(at, (n, side))| {
            let unit = if at == 0 { "rows " } else { "" };
            format!("{n} {unit}{side}")
        })
        .collect();
    if !rows.is_empty() {
        line = format!("{line} · cut: {}", rows.join(", "));
    }
    if cut.right {
        let and = if rows.is_empty() { " · cut:" } else { " and" };
        line = format!("{line}{and} the right side");
    }
    line
}

/// Where what is typed goes. Clicks are named only for a screen they are sent to.
fn type_line(view: &PortholeView) -> String {
    let what = if view.screen.is_some_and(|s| s.scrolls) {
        "keys, pastes, clicks go to this session, Esc, q, Ctrl-C too"
    } else {
        "every key and paste goes to this session, Esc, q and Ctrl-C too"
    };
    format!("{what} · Ctrl-] stops typing")
}

/// What the keys do while looking.
fn look_line(view: &PortholeView, cut: Cut) -> String {
    let Some(screen) = view.screen else {
        return "p/Esc close".to_owned();
    };
    let scroll = if view.no_more {
        " · no more to show"
    } else if view.moved {
        " · ↑↓ scroll · G end"
    } else if screen.scrolls || cut.above > 0 {
        " · ↑↓ scroll"
    } else {
        ""
    };
    format!("i type here{scroll} · p/Esc close")
}

/// The border of a box whose keys go elsewhere: doubled, in the colour of things that need
/// attention.
fn loud_border(frame: &mut Frame, (x, y): (u16, u16), (w, h): (u16, u16)) {
    let bar = "═".repeat(usize::from(w) - 2);
    put(frame, x, y, &format!("╔{bar}╗"), Tone::Alert);
    put(frame, x, y + h - 1, &format!("╚{bar}╝"), Tone::Alert);
    for r in 1..h - 1 {
        put(frame, x, y + r, "║", Tone::Alert);
        put(frame, x + w - 1, y + r, "║", Tone::Alert);
    }
}

/// What of the screen did not fit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cut {
    /// Rows left out above the first one shown.
    above: usize,
    /// Rows left out below the last one shown.
    below: usize,
    /// Whether any shown row goes on past the box.
    right: bool,
}

/// Whether a cell shows nothing on an ordinary background.
fn is_blank(cell: &PaneCell) -> bool {
    cell.ch == Some(' ') && cell.style.bg == PaneColor::Default && !cell.style.reverse
}

/// How many rows of the screen matter: all but the blank ones at the bottom, never cutting
/// off the cursor's.
fn used_rows(screen: &ScreenText) -> usize {
    let written = screen
        .rows
        .iter()
        .rposition(|row| !row.iter().all(is_blank))
        .map_or(0, |at| at + 1);
    let cursor = screen.cursor.map_or(0, |(_, row)| row + 1);
    written.max(cursor).min(screen.rows.len())
}

/// The rows of screen a box in a frame of `frame_rows` rows has room for.
pub fn rows_shown(frame_rows: u16) -> usize {
    let h = frame_rows.saturating_sub(2 * MARGIN_Y).min(MAX_H);
    usize::from(h.saturating_sub(3))
}

/// The rows of `screen` above the view of a box showing `shown` of them at its bottom.
pub fn hidden_rows(screen: &ScreenText, shown: usize) -> usize {
    used_rows(screen).saturating_sub(shown)
}

/// Writes `rows` rows of `screen` that matter at `(x, y)`, `up` rows above the last of them,
/// each cut to `cols` cells, with its images framed and labelled with `label`.
fn lay_screen(
    frame: &mut Frame,
    (x, y): (u16, u16),
    (cols, rows): (usize, usize),
    (up, label): (usize, &str),
    screen: &ScreenText,
) -> Cut {
    let used = used_rows(screen);
    let start = hidden_rows(screen, rows).saturating_sub(up);
    let end = used.min(start + rows);
    let mut cut = Cut {
        above: start,
        below: used - end,
        right: false,
    };
    let shown = screen.rows.iter().enumerate().take(end).skip(start);
    for ((at, row), line) in shown.zip(y..) {
        cut.right |= row.iter().skip(cols).any(|c| !is_blank(c));
        let cursor = screen.cursor.filter(|c| c.1 == at).map(|c| c.0);
        let length = row.len().max(cursor.map_or(0, |c| c + 1)).min(cols);
        for (i, col) in (0..length).zip(x..) {
            let blank = PaneCell {
                ch: Some(' '),
                style: PaneStyle::default(),
            };
            let cell = row.get(i).copied().unwrap_or(blank);
            let here = cursor == Some(i);
            let style = if cell.ch == Some(IMAGE_CELL) {
                image::style(here)
            } else {
                style_of(cell.style, here)
            };
            let wide = row.get(i + 1).is_some_and(|next| next.ch.is_none());
            let drawn = match cell.ch {
                // A two-cell character the box would cut in half is left blank.
                Some(_) if wide && i + 1 == cols => Cell::Glyph { ch: ' ', style },
                // Never drawn as it is: ccworld's own terminal would take it for an image.
                Some(IMAGE_CELL) => Cell::Glyph { ch: ' ', style },
                Some(ch) => Cell::Glyph { ch, style },
                None => Cell::Covered,
            };
            frame.set(col, line, drawn);
        }
    }
    for found in &screen.images {
        image::draw(frame, (x, y), (cols, start..end), found, label);
    }
    cut
}

/// The sixteen named colours, muted to sit on the box's dark fill.
const NAMED: [Rgb; 16] = [
    Rgb::new(60, 66, 80),
    Rgb::new(224, 108, 117),
    Rgb::new(152, 195, 121),
    Rgb::new(229, 192, 123),
    Rgb::new(97, 165, 239),
    Rgb::new(198, 120, 221),
    Rgb::new(86, 182, 194),
    Rgb::new(190, 198, 210),
    Rgb::new(112, 120, 136),
    Rgb::new(255, 122, 132),
    Rgb::new(181, 230, 144),
    Rgb::new(255, 214, 140),
    Rgb::new(130, 190, 255),
    Rgb::new(224, 150, 244),
    Rgb::new(112, 214, 226),
    Rgb::new(240, 244, 250),
];

/// The colour numbered `n` of the 256: the named ones, a 6 x 6 x 6 cube, then greys.
fn numbered(n: u8) -> Rgb {
    let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
    match n {
        0..16 => NAMED.get(usize::from(n)).copied().unwrap_or(BG),
        16..232 => {
            let n = n - 16;
            Rgb::new(level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        _ => {
            let grey = 8 + 10 * (n - 232);
            Rgb::new(grey, grey, grey)
        }
    }
}

fn colour(c: PaneColor, default: Rgb) -> Rgb {
    match c {
        PaneColor::Default => default,
        PaneColor::Indexed(n) => numbered(n),
        PaneColor::Rgb(rgb) => rgb,
    }
}

/// The cell style of the other window's `style`; `cursor` swaps its colours once more.
fn style_of(style: PaneStyle, cursor: bool) -> Style {
    let mut fg = colour(style.fg, tone_rgb(Tone::Text));
    let mut bg = colour(style.bg, BG);
    if style.dim {
        let half = |a: u8, b: u8| a / 2 + b / 2;
        fg = Rgb::new(half(fg.r, bg.r), half(fg.g, bg.g), half(fg.b, bg.b));
    }
    if style.reverse != cursor {
        std::mem::swap(&mut fg, &mut bg);
    }
    Style {
        fg,
        bg,
        bold: style.bold,
    }
}
