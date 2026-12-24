//! Drawing the watch: the box with its title, the lines that sum the span up, the visible
//! rows and the key line, over a frame that is already composed.
//!
//! Must not know: keys, how what happened is worked out, how a line is worded.

use ccworld_term::Frame;

use super::{Happened, Story, WatchScreen, WatchView, words};
use crate::text::{clean, truncate, width};
use crate::ui::settings::{clear_blocks, draw_box, put};
use crate::ui::text::Tone;
use crate::ui::tokens::{aligned, who};

/// Blank cells between the window's edge and the box.
const MARGIN: u16 = 2;
/// Widest the box gets: past this an event drifts too far from its session's name.
const MAX_W: u16 = 100;
/// Narrowest the box is drawn, the usage table's narrowest, so both fit the same windows.
const MIN_W: u16 = 88;
/// Tallest the box gets, in rows.
const MAX_H: u16 = 48;
/// Lowest the box is drawn: with all three lines about the span, one session still fits.
const MIN_H: u16 = 11;
/// Rows of the box that are neither sessions nor lines about the span: borders, sum, header,
/// two rules, keys.
const CHROME: usize = 7;
/// Sessions that must still fit for a blank line to set the lines above apart.
const AIRY: usize = 4;
/// Cells from the box's edge to its text: the border and one cell of padding.
const INSET: u16 = 2;
/// Cells between two columns.
const GAP: usize = 2;
/// Widths of the columns after the session's: now, waited and the latest event, which holds
/// `waiting since Thu 11:59 PM`.
const NOW_W: usize = 10;
const WAITED_W: usize = 7;
const LATEST_W: usize = 26;
/// Cells the row marker takes in front of a session's name.
const MARK_W: usize = 2;
/// The key line.
const KEYS: &str = "[ ] span · j k row · Enter go · w/q/Esc close";

/// Where the next line of the box goes.
struct Pen<'a> {
    frame: &'a mut Frame,
    x: u16,
    y: u16,
    inner: usize,
}

impl Pen<'_> {
    /// Writes `text`, cut to the box, and goes to the next line.
    fn line(&mut self, text: &str, tone: Tone) {
        put(
            self.frame,
            self.x,
            self.y,
            &truncate(text, self.inner),
            tone,
        );
        self.y += 1;
    }

    /// Writes the cells of one row of the columns and goes to the next line.
    fn columns(&mut self, cells: [(&str, Tone); 4]) {
        let session_w = self.inner - NOW_W - WAITED_W - LATEST_W - 3 * GAP;
        let widths = [session_w, NOW_W, WAITED_W, LATEST_W];
        let mut x = self.x;
        for (i, ((text, tone), w)) in cells.into_iter().zip(widths).enumerate() {
            let left = i != 2;
            put(self.frame, x, self.y, &aligned(text, w, left), tone);
            x += u16::try_from(w + GAP).unwrap_or(u16::MAX);
        }
        self.y += 1;
    }
}

impl WatchScreen {
    /// Draws the box centred over `frame`, or nothing when the frame cannot hold it. Scrolls so
    /// that the chosen row is in view. Returns the box drawn, as left column, top row, columns
    /// and rows.
    pub fn draw(&mut self, frame: &mut Frame, view: &WatchView) -> Option<(u16, u16, u16, u16)> {
        let w = frame.cols().saturating_sub(2 * MARGIN).min(MAX_W);
        let h = frame.rows().saturating_sub(2 * MARGIN).min(MAX_H);
        if w < MIN_W || h < MIN_H {
            return None;
        }
        let (x, y) = ((frame.cols() - w) / 2, (frame.rows() - h) / 2);
        clear_blocks(frame, (x, y), (w, h));
        draw_box(frame, (x, y), (w, h));
        let title = format!(" {} ", words::title(self.span_h()));
        put(frame, x + INSET, y, &title, Tone::Bright);
        let mut pen = Pen {
            frame,
            x: x + INSET,
            y: y + 1,
            inner: usize::from(w - 2 * INSET),
        };
        match view.story {
            None => pen.line("no logbook yet", Tone::Text),
            Some(story) => self.draw_story(&mut pen, usize::from(h), story, view),
        }
        pen.y = y + h - 2;
        match &self.note {
            Some(note) => pen.line(&clean(note), Tone::Alert),
            None => pen.line(KEYS, Tone::Quiet),
        }
        Some((x, y, w, h))
    }

    /// The lines about the span and, when any session has a row, the table of them.
    fn draw_story(&mut self, pen: &mut Pen, h: usize, story: &Story, view: &WatchView) {
        if let Some(sum) = words::summary(story) {
            pen.line(&sum, Tone::Bright);
        }
        let about = [
            (words::known(story, view.local), Tone::Quiet),
            (words::gaps(story, view.local), Tone::Quiet),
            (words::limit(story, view.local), Tone::Alert),
        ];
        let mut lines = 0;
        for (line, tone) in about {
            if let Some(line) = line {
                pen.line(&line, tone);
                lines += 1;
            }
        }
        let rows = &story.rows;
        if rows.is_empty() {
            return;
        }
        let mut visible = h - CHROME - lines;
        if visible > AIRY {
            visible -= 1;
            pen.y += 1;
        }
        // A row shown as marked is held: a change of order must not move the mark off it.
        let held = |pick: &String| rows.iter().any(|row| row.id == *pick);
        if !self.by_hand && !self.pick.as_ref().is_some_and(held) {
            self.pick = rows.first().map(|row| row.id.clone());
        }
        let chosen = self.at(rows);
        if chosen < self.top {
            self.top = chosen;
        } else if chosen >= self.top + visible {
            self.top = chosen + 1 - visible;
        }
        self.top = self.top.min(rows.len().saturating_sub(visible));
        let quiet = Tone::Quiet;
        pen.columns([
            ("  Session", quiet),
            ("Now", quiet),
            ("Waited", quiet),
            ("Latest", quiet),
        ]);
        let rule = "─".repeat(pen.inner);
        pen.line(&rule, Tone::Dim);
        let bottom = pen.y + u16::try_from(visible).unwrap_or(0);
        let session_w = pen.inner - NOW_W - WAITED_W - LATEST_W - 3 * GAP;
        for (i, row) in rows.iter().enumerate().skip(self.top).take(visible) {
            draw_row(pen, session_w, row, i == chosen, story.now_ms, view);
        }
        pen.y = bottom;
        pen.line(&rule, Tone::Dim);
        if rows.len() > visible {
            let last = (self.top + visible).min(rows.len());
            let count = format!(" {}-{last} of {} ", self.top + 1, rows.len());
            let col = pen.x + u16::try_from(pen.inner - width(&count) - 1).unwrap_or(0);
            put(pen.frame, col, bottom, &count, quiet);
        }
    }
}

/// One session's row.
fn draw_row(
    pen: &mut Pen,
    session_w: usize,
    row: &Happened,
    chosen: bool,
    now_ms: u64,
    view: &WatchView,
) {
    let (label, activity) = (view.session)(&row.id);
    let (lead, tone) = if chosen {
        ("›", Tone::Bright)
    } else {
        (" ", Tone::Text)
    };
    let name = format!("{lead} {}", who(&row.id, &label, session_w - MARK_W));
    let (now, now_tone) = words::now_word(activity.as_ref());
    let waited = match row.waited_ms {
        0 if row.latest != super::What::Waiting => String::new(),
        ms => words::duration(ms),
    };
    let (latest, latest_tone) = words::latest(row.latest, row.at_ms, now_ms, view.local);
    pen.columns([
        (&name, tone),
        (now, now_tone),
        (&waited, Tone::Text),
        (&latest, latest_tone),
    ]);
}
