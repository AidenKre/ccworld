//! Drawing the token table: the box, the title, the header, the visible rows, the total and
//! the key line, over a frame that is already composed.
//!
//! Must not know: keys, where the rows come from, how a count is shortened.

use ccworld_term::Frame;

mod detail;

use super::cols::{COLS, GAP, aligned, fixed_width, session_text};
use super::{TokensScreen, TokensView};
use crate::text::{clean, truncate, width};
use crate::tokens::ingest::Progress;
use crate::tokens::range::{Range, Row};
use crate::ui::settings::{clear_blocks, draw_box, put};
use crate::ui::text::Tone;

/// Blank cells between the window's edge and the box.
const MARGIN: u16 = 2;
/// Widest the box gets, in cells: past this the numbers drift too far from the names.
const MAX_W: u16 = 144;
/// Tallest the box gets, in rows.
const MAX_H: u16 = 48;
/// Rows of the box that are not table rows: borders, title, header, two rules, total, keys.
const CHROME: u16 = 8;
/// Table rows the box shows at the least.
const MIN_ROWS: u16 = 3;
/// Cells from the box's edge to its text: the border and one cell of padding.
const INSET: u16 = 2;
/// The session column's least width, in cells.
const SESSION_MIN: usize = 12;
/// Cells the row marker takes in front of a session's text.
const MARK_W: usize = 2;
/// The key line.
const KEYS: &str = "[ ] range · j k row · h l sort · Enter go · d detail · u/Esc close";

/// Where the box is and how big.
struct Geometry {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
}

impl Geometry {
    /// The box centred in a window of `cols` by `rows`, or none when the table does not fit.
    fn of(cols: u16, rows: u16) -> Option<Geometry> {
        let w = cols.saturating_sub(2 * MARGIN).min(MAX_W);
        let h = rows.saturating_sub(2 * MARGIN).min(MAX_H);
        let least_w = 2 * INSET + cells(fixed_width() + SESSION_MIN);
        (w >= least_w && h >= CHROME + MIN_ROWS).then(|| Geometry {
            x: (cols - w) / 2,
            y: (rows - h) / 2,
            w,
            h,
        })
    }

    /// Cells of text in a line.
    fn inner(&self) -> usize {
        usize::from(self.w - 2 * INSET)
    }

    /// Table rows that fit.
    fn visible(&self) -> usize {
        usize::from(self.h - CHROME)
    }

    /// The session column's width.
    fn session_w(&self) -> usize {
        self.inner() - fixed_width()
    }
}

/// `n` cells as a column offset; never anywhere near the limit.
fn cells(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// How the range is called in the title.
fn range_words(range: Range) -> String {
    match range.label() {
        "all" => "all time".to_owned(),
        label => format!("last {label}"),
    }
}

impl TokensScreen {
    /// Draws the table centred over `frame`, or nothing when the frame cannot hold it: the app
    /// shows only the window's size message then, and the screen gets no keys. Scrolls so that
    /// the chosen row is in view. Returns the box drawn, as left column, top row, columns
    /// and rows.
    pub fn draw(&mut self, frame: &mut Frame, view: &TokensView) -> Option<(u16, u16, u16, u16)> {
        let g = Geometry::of(frame.cols(), frame.rows())?;
        clear_blocks(frame, (g.x, g.y), (g.w, g.h));
        draw_box(frame, (g.x, g.y), (g.w, g.h));
        let x = g.x + INSET;
        let area = (g.x, g.y, g.w, g.h);
        if self.detail.is_some() {
            self.draw_detail(frame, &g, view);
            return Some(area);
        }
        let order = self.order(view.table);
        // A row shown as marked is held: a change of order must not move the mark off it. Not
        // while the history is being read, whose first rows are whichever were read first.
        let rows = &view.table.rows;
        let held = |pick: &String| rows.iter().any(|row| row.session == *pick);
        if view.progress == Progress::Ready
            && !self.by_hand
            && !self.pick.as_ref().is_some_and(held)
        {
            self.pick = order.first().map(|&i| rows[i].session.clone());
        }
        let chosen = self.at(view.table, &order);
        let (visible, n) = (g.visible(), order.len());
        if chosen < self.top {
            self.top = chosen;
        } else if chosen >= self.top + visible {
            self.top = chosen + 1 - visible;
        }
        self.top = self.top.min(n.saturating_sub(visible));
        self.draw_title(frame, (x, g.y + 1), g.inner(), view);
        self.draw_line(
            frame,
            (x, g.y + 2),
            g.session_w(),
            &Line::Header {
                first: "Session",
                periods: false,
            },
        );
        let rule = "─".repeat(g.inner());
        put(frame, x, g.y + 3, &rule, Tone::Dim);
        let rows_y = g.y + 4;
        for (line, &i) in order.iter().skip(self.top).take(visible).enumerate() {
            let at = (x, rows_y + cells(line));
            let mark = self.top + line == chosen;
            let shown = Line::Row(&view.table.rows[i], mark);
            self.draw_line(frame, at, g.session_w(), &shown);
        }
        if n == 0 {
            let words = empty_words(view);
            let col = x + cells(g.inner().saturating_sub(width(words)) / 2);
            put(frame, col, rows_y + cells(visible / 2), words, Tone::Quiet);
        }
        put(frame, x, rows_y + cells(visible), &rule, Tone::Dim);
        if n > 0 {
            let at = (x, rows_y + cells(visible) + 1);
            self.draw_line(frame, at, g.session_w(), &Line::Total(&view.table.total));
        }
        let (words, tone) = match &self.note {
            Some(note) => (clean(note), Tone::Alert),
            None => (KEYS.to_owned(), Tone::Quiet),
        };
        let at = (x, rows_y + cells(visible) + 2);
        put(frame, at.0, at.1, &truncate(&words, g.inner()), tone);
        Some(area)
    }

    /// The title: the range, how far reading has got, and where the history starts.
    fn draw_title(&self, frame: &mut Frame, (x, y): (u16, u16), inner: usize, view: &TokensView) {
        let mut parts = vec![("Token usage".to_owned(), Tone::Bright)];
        if let Some(detail) = &self.detail {
            parts.push((format!(" · {}", clean(&detail.who)), Tone::Bright));
        }
        parts.push((format!(" · {}", range_words(self.range)), Tone::Quiet));
        if self.detail.is_some() {
            let by = if self.range.hourly() { "hour" } else { "day" };
            parts.push((format!(" · by {by}"), Tone::Quiet));
        }
        if let Progress::Reading { done, found } = view.progress {
            let how = if found > 0 {
                format!(" · reading {done} of {found} files, incomplete")
            } else {
                " · reading transcripts, incomplete".to_owned()
            };
            parts.push((how, Tone::Alert));
        }
        if let Some(since) = view.since {
            parts.push((format!(" · data from {}", clean(since)), Tone::Alert));
        }
        let (mut at, mut left) = (x, inner);
        for (text, tone) in parts {
            let text = truncate(&text, left);
            put(frame, at, y, &text, tone);
            at += cells(width(&text));
            left -= width(&text);
        }
    }

    /// One line of the table: the session cell, then the columns.
    fn draw_line(&self, frame: &mut Frame, (x, y): (u16, u16), session_w: usize, line: &Line) {
        let (lead, first, tone) = match line {
            Line::Header { first, .. } => (" ", (*first).to_owned(), Tone::Quiet),
            Line::Period(_, when) => (" ", when.clone(), Tone::Text),
            Line::Total(_) => (" ", "Total".to_owned(), Tone::Quiet),
            Line::Row(row, true) => ("›", session_text(row, session_w - MARK_W), Tone::Bright),
            Line::Row(row, false) => (" ", session_text(row, session_w - MARK_W), Tone::Text),
        };
        let first = format!("{lead} {first}");
        put(frame, x, y, &aligned(&first, session_w, true), tone);
        let mut at = x + cells(session_w);
        for col in &COLS {
            at += cells(GAP);
            let sorted = col.sort == Some(self.sort);
            let (text, plain) = match line {
                Line::Header { periods, .. } => {
                    // A period has no state: its column has no title either.
                    let none = col.title == "State" && *periods;
                    (
                        if none {
                            String::new()
                        } else {
                            col.title.to_owned()
                        },
                        Tone::Quiet,
                    )
                }
                Line::Total(row) => ((col.cell)(row), Tone::Text),
                Line::Row(row, _) | Line::Period(row, _) => {
                    let ended = col.title == "State" && !row.live;
                    (
                        (col.cell)(row),
                        if ended { Tone::Quiet } else { Tone::Text },
                    )
                }
            };
            let tone = if sorted { Tone::Bright } else { plain };
            put(frame, at, y, &aligned(&text, col.width, col.left), tone);
            at += cells(col.width);
        }
    }
}

/// What a line of the table shows.
enum Line<'a> {
    /// The column titles, with the word over the first column; `periods` when the rows are
    /// periods of one session, which have no state.
    Header { first: &'a str, periods: bool },
    /// A period of one session, written out.
    Period(&'a Row, String),
    /// A session, and whether it is the chosen one.
    Row(&'a Row, bool),
    /// The sum of the rows.
    Total(&'a Row),
}

/// What the body says when there are no rows.
fn empty_words(view: &TokensView) -> &'static str {
    match (view.progress, view.table.covers_from_s) {
        (Progress::Reading { .. }, _) => "Reading transcripts: no usage found so far.",
        (_, Some(_)) => "No usage in this range.",
        (_, None) => "No token usage recorded yet.",
    }
}
