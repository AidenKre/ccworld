//! Where the picture is in a window, for the rules that read the top bar, the labels and the
//! panel: the whole screen for a hand-built one, and for the app's own window the place the
//! drawn cells show, held to the size and centring the app promises.
//!
//! Must not know: sessions, or how a run is driven.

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

/// What the window of `size` shows. The app says whether the picture fits and how big it is;
/// the cells drawn say where it stands, and it must be centred.
pub(crate) fn locate(screen: &Screen, size: (usize, usize)) -> Result<Placed, String> {
    let (cols, rows) = size;
    let wide = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let k = match fit(wide(cols), wide(rows), Caps::default()) {
        Fit::TooSmall => return notice_only(screen, size).map(|()| Placed::Notice),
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

/// The notice the settings screen shows in a frame too small for its box, as the app draws it:
/// one row is too short, so the screen draws its notice, and the text is read back.
fn settings_notice() -> String {
    let black = Rgb::new(0, 0, 0);
    let plain = Style {
        fg: black,
        bg: black,
        bold: false,
    };
    let mut frame = Frame::new(
        200,
        1,
        Cell::Glyph {
            ch: ' ',
            style: plain,
        },
    );
    let info = ScreenInfo {
        path: "",
        home: "",
        problem: None,
        hints: &[],
    };
    SettingsScreen::open(&Prefs::default()).draw(&mut frame, &info);
    (0..200)
        .filter_map(|c| match frame.get(c, 0) {
            Some(Cell::Glyph { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// A window too small for the picture shows its notice on the middle row and nothing else. With
/// the settings open in a frame too small for their box, the settings notice stands in the
/// notice's place and is the only thing drawn. A row narrower than the notice shows the start of
/// it.
fn notice_only(screen: &Screen, (cols, rows): (usize, usize)) -> Result<(), String> {
    let middle = rows / 2;
    let stray = screen
        .cells()
        .iter()
        .enumerate()
        .find(|(i, c)| is_drawn(c) && i / cols.max(1) != middle);
    if let Some((i, _)) = stray {
        return Err(format!(
            "rule 4: a too-small window draws more than its notice, at row {}",
            i / cols.max(1)
        ));
    }
    let said = u16::try_from(middle).map_or_else(|_| String::new(), |r| screen.row_text(r));
    let want = "window too small";
    let shown = said.trim();
    let own = settings_notice();
    let says = shown.starts_with(want) || want.starts_with(shown) || own.starts_with(shown);
    if shown.is_empty() || !says {
        return Err(format!(
            "rule 4: a too-small window does not say so on its middle row: {said:?}"
        ));
    }
    Ok(())
}
