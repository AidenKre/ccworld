//! Where the picture is in a window, for the rules that read the top bar, the labels and the
//! panel: the whole screen for a hand-built one, and for the app's own window the place the
//! drawn cells show, held to the size and centring the app promises.
//!
//! Must not know: sessions, or how a run is driven.

use std::collections::HashSet;

use ccworld::prefs::Prefs;
use ccworld::ui::compose::{Fit, fit};
use ccworld::ui::labels::{COLS, ROWS};
use ccworld::ui::settings::{ScreenInfo, SettingsScreen};
use ccworld_term::testutil::Screen;
use ccworld_term::{Caps, Cell, Frame, Rgb, Style};

/// A block of cells: where it starts and how big it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    /// First column.
    pub(crate) col: usize,
    /// First row.
    pub(crate) row: usize,
    /// Width in cells.
    pub(crate) cols: usize,
    /// Height in cells.
    pub(crate) rows: usize,
}

impl Rect {
    /// The whole of a `cols` x `rows` screen.
    pub(crate) fn whole((cols, rows): (usize, usize)) -> Rect {
        Rect {
            col: 0,
            row: 0,
            cols,
            rows,
        }
    }

    /// The row of the panel's title; its other two rows follow.
    pub(crate) fn panel(self) -> usize {
        self.row + self.rows.saturating_sub(3)
    }
}

/// What the window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Placed {
    /// The picture, with its top bar, labels and panel, in this block.
    Picture(Rect),
    /// The window is too small and shows only its notice.
    Notice,
}

/// What the window of `size` shows on a terminal that supports `caps`, with the settings screen
/// `settings` open or not. The app says whether the picture fits and how big it is;
/// the cells drawn say where it stands, and it must be centred.
pub(crate) fn locate(
    screen: &Screen,
    size: (usize, usize),
    settings: bool,
    caps: Caps,
) -> Result<Placed, String> {
    let (cols, rows) = size;
    let wide = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let k = match fit(wide(cols), wide(rows), caps) {
        Fit::TooSmall => return notice_only(screen, size, settings).map(|()| Placed::Notice),
        Fit::Coarse => 1,
        Fit::Fine => 2,
    };
    let want = (usize::from(COLS) * k, usize::from(ROWS) * k);
    let Some(drawn) = painted(screen, cols) else {
        return Err(format!(
            "rule 4: nothing is drawn in a {cols} x {rows} window that fits the picture"
        ));
    };
    let (left, right) = (drawn.col, cols - drawn.col - drawn.cols);
    let (top, bottom) = (drawn.row, rows - drawn.row - drawn.rows);
    if (drawn.cols, drawn.rows) != want || left.abs_diff(right) > 1 || top.abs_diff(bottom) > 1 {
        return Err(format!(
            "rule 4: the picture is {} x {} at ({left}, {top}) in a {cols} x {rows} window, \
             expected {} x {} centred",
            drawn.cols, drawn.rows, want.0, want.1
        ));
    }
    Ok(Placed::Picture(drawn))
}

/// Whether a cell is more than a blank on black.
fn is_drawn(cell: &ccworld_term::testutil::Shown) -> bool {
    let black = Rgb::new(0, 0, 0);
    cell.is_some_and(|(ch, style, _)| ch != ' ' || style.bg != black)
}

/// The smallest block holding every drawn cell of a screen `cols` wide.
fn painted(screen: &Screen, cols: usize) -> Option<Rect> {
    let mut seen: Option<(usize, usize, usize, usize)> = None;
    for (i, _) in screen
        .cells()
        .iter()
        .enumerate()
        .filter(|(_, c)| is_drawn(c))
    {
        let (row, col) = (i / cols.max(1), i % cols.max(1));
        let (c0, r0, c1, r1) = seen.unwrap_or((col, row, col, row));
        seen = Some((c0.min(col), r0.min(row), c1.max(col), r1.max(row)));
    }
    seen.map(|(c0, r0, c1, r1)| Rect {
        col: c0,
        row: r0,
        cols: c1 - c0 + 1,
        rows: r1 - r0 + 1,
    })
}

/// What the settings screen draws over a blank `cols` x `rows` window, as the app draws it: the
/// cells it touches with their glyph, and which of those are fixed text (the box's frame and key
/// line, or the whole of its own notice) rather than values that follow the preferences.
fn settings_draw((cols, rows): (usize, usize)) -> (Vec<(usize, char)>, HashSet<usize>) {
    let black = Rgb::new(0, 0, 0);
    let plain = Style {
        fg: black,
        bg: black,
        bold: false,
    };
    let wide = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let empty = Cell::Glyph {
        ch: ' ',
        style: plain,
    };
    let mut frame = Frame::new(wide(cols), wide(rows), empty);
    let info = ScreenInfo {
        path: "",
        home: "",
        problem: None,
        hints: &[],
    };
    SettingsScreen::open(&Prefs::default()).draw(&mut frame, &info);
    let mut cells = Vec::new();
    for row in 0..wide(rows) {
        for col in 0..wide(cols) {
            let at = usize::from(row) * cols + usize::from(col);
            match frame.get(col, row) {
                Some(Cell::Glyph { ch, style }) if ch != ' ' || style.bg != black => {
                    cells.push((at, ch));
                }
                _ => {}
            }
        }
    }
    let boxed = cells.iter().any(|(_, ch)| *ch == '┌');
    // The key line is the one row of the box that holds only fixed words.
    let key_row = cells
        .iter()
        .find(|(_, ch)| *ch == '·')
        .map(|(at, _)| at / cols.max(1));
    let fixed = cells
        .iter()
        .filter(|(at, ch)| !boxed || "┌┐└┘─│".contains(*ch) || Some(at / cols.max(1)) == key_row)
        .map(|(at, _)| *at)
        .collect();
    (cells, fixed)
}

/// A window too small for the picture shows its notice on the middle row and nothing else. With
/// the settings open, the app lays the settings screen over that (its box, or its own notice
/// when the box does not fit): the screen's frame and key line must be there as the app draws
/// them, and the rest of the window shows only what is left of the notice. Closed, nothing of
/// the screen may be drawn. A row narrower than the notice shows the start of it.
fn notice_only(
    screen: &Screen,
    (cols, rows): (usize, usize),
    settings: bool,
) -> Result<(), String> {
    let middle = rows / 2;
    let (cells, fixed) = if settings {
        settings_draw((cols, rows))
    } else {
        (Vec::new(), HashSet::new())
    };
    let covered: HashSet<usize> = cells.iter().map(|(at, _)| *at).collect();
    for (at, ch) in &cells {
        let shown = screen.cells().get(*at).copied().flatten().map(|c| c.0);
        if fixed.contains(at) && shown != Some(*ch) {
            return Err(format!(
                "rule 4: the settings screen is open in a too-small window and {ch:?} is missing at \
                 row {}, column {}",
                at / cols.max(1),
                at % cols.max(1)
            ));
        }
    }
    let uncovered =
        |i: usize, c: &ccworld_term::testutil::Shown| is_drawn(c) && !covered.contains(&i);
    let stray = screen
        .cells()
        .iter()
        .enumerate()
        .find(|(i, c)| uncovered(*i, c) && i / cols.max(1) != middle);
    if let Some((i, _)) = stray {
        return Err(format!(
            "rule 4: a too-small window draws more than its notice, at row {}",
            i / cols.max(1)
        ));
    }
    let said: String = screen
        .cells()
        .iter()
        .enumerate()
        .skip(middle * cols)
        .take(cols)
        .map(|(i, c)| match c {
            Some((ch, _, _)) if uncovered(i, c) => *ch,
            _ => ' ',
        })
        .collect();
    let want = "window too small";
    let whole = said.trim().to_owned();
    let hidden = (middle * cols..(middle + 1) * cols).any(|i| covered.contains(&i));
    // What the screen leaves of the notice: its start before the box, its end after it.
    let words = "window too small: need x, have 0123456789";
    let ok = if whole.is_empty() {
        hidden
    } else if hidden {
        whole.chars().all(|c| c == ' ' || words.contains(c))
    } else {
        whole.starts_with(want) || want.starts_with(&whole)
    };
    if !ok {
        return Err(format!(
            "rule 4: a too-small window does not say so on its middle row: {said:?}"
        ));
    }
    Ok(())
}
