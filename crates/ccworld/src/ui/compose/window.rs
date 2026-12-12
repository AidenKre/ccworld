//! The plain windows: the black one a picture is drawn on, the message of a window too small
//! for it, and the scene kept for a window's size.
//!
//! Must not know: the fleet, or the picture.

use ccworld_term::{Cell, Frame, Style};

use super::{BLACK, tone_rgb};
use crate::ui::labels::{MIN_COLS, MIN_ROWS};
use crate::ui::text::Tone;
use crate::world::geo::View;
use crate::world::scene::Scene;

/// An all-black window.
pub(super) fn blank(cols: u16, rows: u16) -> Frame {
    let style = Style {
        fg: tone_rgb(Tone::Text),
        bg: BLACK,
        bold: false,
    };
    Frame::new(cols, rows, Cell::Glyph { ch: ' ', style })
}

/// A black window with the size message on its middle row.
pub(super) fn too_small(cols: u16, rows: u16) -> Frame {
    let mut frame = blank(cols, rows);
    let text = format!("window too small: need {MIN_COLS} x {MIN_ROWS}, have {cols} x {rows}");
    let len = u16::try_from(text.len()).unwrap_or(u16::MAX);
    let start = cols.saturating_sub(len) / 2;
    let style = Style {
        fg: tone_rgb(Tone::Text),
        bg: BLACK,
        bold: false,
    };
    for (col, ch) in (start..cols).zip(text.chars()) {
        frame.set(col, rows / 2, Cell::Glyph { ch, style });
    }
    frame
}

/// The scene of a window `size` in cells, built when there is none or it was for another size.
pub(super) fn scene_for(held: &mut Option<((u16, u16), Scene)>, size: (u16, u16)) -> &mut Scene {
    let current = held.take().filter(|(was, _)| *was == size);
    let (_, scene) = held
        .insert(current.unwrap_or_else(|| (size, Scene::for_view(View::sized(size.0, size.1)))));
    scene
}
