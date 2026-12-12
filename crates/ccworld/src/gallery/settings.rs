//! The gallery entry for the settings screen: it opens over a coarse frame, the selection
//! moves, the values change, the keeper's safety goes off and it closes.
//!
//! Must not know: how the frames become a GIF, where settings are stored.

use ccworld_term::{Cell, Frame, Key, Style};

use super::{Entry, Rgb, RgbFrame, raster};
use crate::prefs::Prefs;
use crate::ui::settings::{ScreenInfo, SettingsScreen};

/// Window size of every frame, in cells.
const SIZE: (u16, u16) = (80, 20);
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 9);
/// The coarse picture's sea.
const SEA: Rgb = Rgb::new(10, 24, 44);
/// The text standing in for the picture.
const INK: Rgb = Rgb::new(120, 150, 190);

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "settings-screen",
        title: "Settings screen",
        what_it_shows: "The settings screen opening over a frame, the selection moving, sea \
            ice cycling through its three values, the ice start stepping from 75% to 80%, \
            notifications turning off, the clock changing from 24-hour to 12-hour time, the \
            snow stepping from normal to heavy, the keeper's safety turning off and the screen closing.",
        check: &[
            "the words are plain, with no harbour vocabulary",
            "the selected row is obvious: a marker, and brighter bold text",
            "the file path is shown under the rows, with the home folder as a tilde",
            "values change in place, on the same row, without the box moving; the ice start, \
             under the sea-ice row, reads as a percentage, and the clock row reads 24-hour \
             (13:05) and then 12-hour (1:05 PM), and the snow row reads normal and then heavy",
            "turning keeper safety off shows a one-line warning under it",
            "after closing, nothing behind the box is damaged",
        ],
        fps: 1,
        scale: 2,
        frames,
    }]
}

/// A frame with a few lines of text standing in for the real picture.
fn behind() -> Frame {
    let sea = Style {
        fg: INK,
        bg: SEA,
        bold: false,
    };
    let mut f = Frame::new(
        SIZE.0,
        SIZE.1,
        Cell::Glyph {
            ch: ' ',
            style: sea,
        },
    );
    for row in 0..SIZE.1 {
        let text =
            format!("api-server  working  {row:>2}  ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~");
        for (col, ch) in (0..SIZE.0).zip(text.chars()) {
            f.set(col, row, Cell::Glyph { ch, style: sea });
        }
    }
    f
}

/// The screen over the background, as a picture.
fn shot(screen: Option<&SettingsScreen>) -> RgbFrame {
    let mut f = behind();
    if let Some(s) = screen {
        let hints = [None, None];
        let info = ScreenInfo {
            path: "/srv/h/.config/ccworld/settings.json",
            home: "/srv/h",
            problem: None,
            hints: &hints,
        };
        s.draw(&mut f, &info);
    }
    raster(&f, CELL.0, CELL.1)
}

/// Before, open, sea ice through its values, the ice start a step up, notifications off,
/// the clock in 12-hour time, the snow heavy, keeper safety off, closed.
fn frames() -> Vec<RgbFrame> {
    let mut s = SettingsScreen::open(&Prefs::default());
    let mut out = vec![shot(None), shot(Some(&s))];
    for key in [
        Key::Char('l'),
        Key::Char('l'),
        Key::Char('l'),
        Key::Char('j'),
        Key::Char('l'),
        Key::Char('j'),
        Key::Char('l'),
        Key::Char('j'),
        Key::Char('l'),
        Key::Char('j'),
        Key::Char('l'),
        Key::Char('j'),
        Key::Char('l'),
    ] {
        s.key(key);
        out.push(shot(Some(&s)));
    }
    s.key(Key::Esc);
    out.push(shot(None));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_open_change_and_close_cleanly() {
        let f = frames();
        assert_eq!(f.len(), 16);
        assert_eq!(f[0], f[15], "closing leaves the picture as it was");
        assert_ne!(f[0], f[1]);
        for pair in f[1..15].windows(2) {
            assert_ne!(pair[0], pair[1], "every step changes the picture");
        }
        assert!(f.iter().all(|x| x.width == SIZE.0 * CELL.0));
    }
}
