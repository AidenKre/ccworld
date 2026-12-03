//! Assembles a `Frame` from the fleet view: the top bar, one line per session, the detail
//! panel. This is the text-only composer; the art composer keeps its signatures.
//!
//! Must not know: files, terminal bytes, pictures.

use ccworld_term::{Caps, Cell, Frame, Rgb, Style};

use crate::model::types::FleetView;
use crate::text::{clean, truncate, width};
use crate::ui::rename::RenameState;
use crate::ui::text::{OffsetAt, SEP, Seg, Tone, detail_lines, ship_label, top_bar};

/// Smallest window width that is drawn; anything smaller is left blank.
const MIN_COLS: u16 = 20;
/// Smallest window height that is drawn.
const MIN_ROWS: u16 = 4;
/// First row of the session list.
const FIRST_ROW: u16 = 2;
/// Cells the notices need beside the top bar, or they are dropped.
const NOTICE_MIN: u16 = 12;
/// The window background.
const BLACK: Rgb = Rgb::new(0, 0, 0);

/// The colour a tone is drawn in.
#[must_use]
pub fn tone_rgb(t: Tone) -> Rgb {
    match t {
        Tone::Text => Rgb::new(214, 222, 232),
        Tone::Bright => Rgb::new(240, 244, 250),
        Tone::Quiet => Rgb::new(176, 184, 198),
        Tone::Dim => Rgb::new(140, 150, 164),
        Tone::Alert => Rgb::new(255, 196, 92),
        Tone::Danger => Rgb::new(255, 96, 80),
        Tone::Good => Rgb::new(140, 220, 160),
    }
}

/// Everything one frame is made from.
pub struct ComposeInput<'a> {
    /// The fleet to show.
    pub view: &'a FleetView,
    /// Id of the selected session, if any.
    pub selected: Option<&'a str>,
    /// The rename editor, when open.
    pub rename: Option<&'a RenameState>,
    /// Short messages for the top row.
    pub notices: &'a [String],
    /// Now, in milliseconds since the epoch.
    pub now_ms: u64,
    /// UTC offset at an epoch second.
    pub offset_at: OffsetAt<'a>,
    /// Animation clock in milliseconds; unused by the text composer.
    pub t_ms: u64,
}

/// Builds frames and remembers where each session was drawn.
#[derive(Debug, Default)]
pub struct Composer {
    /// (id, column, row) of every session line in the last frame.
    positions: Vec<(String, i32, i32)>,
}

impl Composer {
    /// A composer that has drawn nothing yet.
    #[must_use]
    pub fn new() -> Composer {
        Composer::default()
    }

    /// The frame for `input` in a `cols` x `rows` window. `caps` is unused here.
    pub fn compose(&mut self, input: &ComposeInput, cols: u16, rows: u16, _caps: Caps) -> Frame {
        self.positions.clear();
        let mut canvas = Canvas::new(cols, rows);
        if cols < MIN_COLS || rows < MIN_ROWS {
            return canvas.frame;
        }
        let view = input.view;
        let bar = top_bar(view, input.now_ms, input.offset_at);
        let end = canvas.put(0, 1, &bar);
        canvas.notices(input.notices, end);
        let panel = rows - 2;
        for (row, ship) in (FIRST_ROW..panel).zip(&view.ships) {
            let selected = input.selected == Some(ship.id.as_str());
            let mark = if selected { "> " } else { "  " };
            let mut line: Vec<Seg> = vec![(mark.to_string(), Tone::Bright)];
            line.extend(ship_label(ship, input.now_ms, input.offset_at));
            canvas.put(row, 0, &line);
            self.positions.push((ship.id.clone(), 0, i32::from(row)));
        }
        canvas.panel(input, panel);
        canvas.frame
    }

    /// The session lines of the last frame as (id, 0, row), top to bottom.
    #[must_use]
    pub fn positions(&self) -> &[(String, i32, i32)] {
        &self.positions
    }
}

/// A frame being drawn, with text placement that never splits a wide char.
struct Canvas {
    /// The cells.
    frame: Frame,
}

impl Canvas {
    fn new(cols: u16, rows: u16) -> Canvas {
        let style = Style {
            fg: tone_rgb(Tone::Text),
            bg: BLACK,
            bold: false,
        };
        Canvas {
            frame: Frame::new(cols, rows, Cell::Glyph { ch: ' ', style }),
        }
    }

    /// Draws `segs` from `col` on `row`, cut with `…` at the right edge; returns the column
    /// after the last cell drawn.
    fn put(&mut self, row: u16, col: u16, segs: &[Seg]) -> u16 {
        let room = usize::from(self.frame.cols().saturating_sub(col));
        if room == 0 {
            return col;
        }
        let total: usize = segs.iter().map(|(t, _)| width(t)).sum();
        let cut = total > room;
        let budget = if cut { room - 1 } else { room };
        let mut used = 0;
        let mut at = col;
        let mut last = Tone::Text;
        'segs: for (text, tone) in segs {
            last = *tone;
            for ch in text.chars() {
                let w = width(ch.encode_utf8(&mut [0; 4]));
                if used + w > budget {
                    break 'segs;
                }
                self.glyph(at, row, ch, *tone, w == 2);
                used += w;
                at += if w == 2 { 2 } else { 1 };
            }
        }
        if cut {
            self.glyph(at, row, '…', last, false);
            at += 1;
        }
        at
    }

    /// One cell, plus its `Covered` partner for a wide char.
    fn glyph(&mut self, col: u16, row: u16, ch: char, tone: Tone, wide: bool) {
        let style = Style {
            fg: tone_rgb(tone),
            bg: BLACK,
            bold: tone.is_bold(),
        };
        self.frame.set(col, row, Cell::Glyph { ch, style });
        if wide {
            self.frame.set(col + 1, row, Cell::Covered);
        }
    }

    /// Right-aligns the notices on row 0 when at least `NOTICE_MIN` cells remain after `end`, with a blank cell between.
    fn notices(&mut self, notices: &[String], end: u16) {
        let cols = self.frame.cols();
        let remain = cols.saturating_sub(end);
        if notices.is_empty() || remain < NOTICE_MIN {
            return;
        }
        let cleaned: Vec<String> = notices.iter().map(|n| clean(n)).collect();
        // One blank cell keeps the notice from running into the bar.
        let room = remain - 1;
        let text = truncate(&cleaned.join(SEP), usize::from(room));
        let start = cols - u16::try_from(width(&text)).unwrap_or(room);
        self.put(0, start, &[(text, Tone::Alert)]);
    }

    /// The two panel rows starting at `top`: the selected session, or the idle words; an open
    /// rename replaces the second row.
    fn panel(&mut self, input: &ComposeInput, top: u16) {
        let view = input.view;
        let chosen = input
            .selected
            .and_then(|id| view.ships.iter().find(|s| s.id == id));
        let (first, mut second): (Vec<Seg>, Vec<Seg>) = if let Some(s) = chosen {
            let (one, two) = detail_lines(s, view, input.now_ms, input.offset_at);
            let mut first = vec![(clean(&s.name), Tone::Bright), (SEP.to_string(), Tone::Dim)];
            first.extend(one);
            (first, two)
        } else {
            let idle = "no Claude Code sessions running";
            (
                vec![("ccworld".to_string(), Tone::Bright)],
                vec![(idle.to_string(), Tone::Quiet)],
            )
        };
        if let Some(r) = input.rename {
            let name = view
                .ships
                .iter()
                .find(|s| s.id == r.id)
                .map_or(r.id.as_str(), |s| s.name.as_str());
            let text = format!("rename {}: {}▏", clean(name), clean(&r.buffer));
            second = vec![(text, Tone::Bright)];
        }
        self.put(top, 1, &first);
        self.put(top + 1, 1, &second);
    }
}

#[cfg(test)]
mod tests;
