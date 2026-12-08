//! Gallery entries for the label grid: ship labels finding free rows, and the selection
//! brackets following the selection.
//!
//! Must not know: sessions or the real ship art; ships here are plain blocks.

use ccworld_term::{Cell, Frame, Style};

use super::{Entry, Rgb, RgbFrame, raster};
use crate::ui::labels::{COLS, COVERED, LabelBox, ROWS, TextGrid, corners, place_labels};
use crate::ui::text::{Seg, Tone};

/// One label cell in picture pixels, as the real screen uses at its smallest scale.
const CELL: (i32, i32) = (2, 4);
/// Pixels per cell in the gallery picture.
const CELL_PX: (u16, u16) = (6, 9);
/// The water behind everything.
const SEA: Rgb = Rgb::new(10, 24, 44);
/// Hull colour.
const HULL: Rgb = Rgb::new(120, 90, 60);
/// Hull width in cells.
const HULL_W: i32 = 14;
/// Top row of the hulls.
const HULL_TOP: i32 = 12;
/// Hull height in rows; the waterline is the row after.
const HULL_H: i32 = 3;
/// Frames the plan-limit fleet is held for.
pub(super) const LIMIT_FRAMES: usize = 12;
/// Frames the selection stays on each ship.
pub(super) const SELECTION_HOLD: usize = 4;

/// The colour of each tone, standing in for the real palette.
fn tone_rgb(t: Tone) -> Rgb {
    match t {
        Tone::Text => Rgb::new(200, 205, 215),
        Tone::Bright => Rgb::new(255, 255, 255),
        Tone::Quiet => Rgb::new(140, 150, 170),
        Tone::Dim => Rgb::new(90, 100, 120),
        Tone::Alert => Rgb::new(255, 200, 60),
        Tone::Danger => Rgb::new(255, 90, 90),
        Tone::Good => Rgb::new(110, 220, 130),
    }
}

/// The gallery entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "labels-overlap",
            title: "Labels overlap",
            what_it_shows: "Two ships sail towards a third, all on the same line. Their \
                labels move to free rows instead of overlapping, then return. At the end \
                three limited ships lie side by side with long labels.",
            check: &[
                "no two labels ever touch or overlap, in any frame",
                "a label that cannot sit just below its hull moves to the next row down, \
                    then the row above",
                "each label stays under its own ship, left-aligned with the hull",
                "labels return to the row below the hull once the ships are apart",
                "no label strays onto the top row or the bottom rows",
                "in the last frames, three limited ships lie 24 cells apart: their long \
                    labels never touch or run into each other, each keeps an empty cell on \
                    either side, and a name stays under its own ship",
            ],
            fps: 8,
            scale: 1,
            frames: overlap_frames,
        },
        Entry {
            name: "selection-corners",
            title: "Selection corners",
            what_it_shows: "Three ships side by side; the corner brackets move from one to \
                the next as the selection changes.",
            check: &[
                "exactly one ship has brackets in every frame",
                "the brackets sit just outside the hull, at its top and waterline",
                "the brackets are drawn in the alert colour, bold",
                "the brackets jump straight to the next ship, with no trail left behind",
            ],
            fps: 4,
            scale: 1,
            frames: selection_frames,
        },
    ]
}

/// A hull of `HULL_W` cells starting at `col`, as a pixel box for the label grid.
fn hull_box(col: i32) -> LabelBox {
    LabelBox {
        x0: col * CELL.0,
        top: HULL_TOP * CELL.1,
        x1: (col + HULL_W) * CELL.0,
        waterline: (HULL_TOP + HULL_H) * CELL.1,
        above: false,
    }
}

/// The text grid turned into pixels over the sea, with the hulls drawn first.
fn picture(grid: &TextGrid, hulls: &[i32]) -> RgbFrame {
    let sea = Cell::Glyph {
        ch: ' ',
        style: Style {
            fg: SEA,
            bg: SEA,
            bold: false,
        },
    };
    let mut frame = Frame::new(COLS, ROWS, sea);
    let hull = Cell::Glyph {
        ch: ' ',
        style: Style {
            fg: HULL,
            bg: HULL,
            bold: false,
        },
    };
    for &col in hulls {
        for row in HULL_TOP..HULL_TOP + HULL_H {
            for c in col..col + HULL_W {
                if let (Ok(c), Ok(r)) = (u16::try_from(c), u16::try_from(row)) {
                    frame.set(c, r, hull);
                }
            }
        }
    }
    for (col, row, ch, tone) in grid.cells() {
        let style = Style {
            fg: tone_rgb(tone),
            bg: SEA,
            bold: tone.is_bold(),
        };
        let cell = if ch == COVERED {
            Cell::Covered
        } else {
            Cell::Glyph { ch, style }
        };
        frame.set(col, row, cell);
    }
    raster(&frame, CELL_PX.0, CELL_PX.1)
}

/// A label of the ship's name in bright text and a figure in a quiet tone.
fn label(name: &str, figure: &str) -> Vec<Seg> {
    vec![
        (name.to_string(), Tone::Bright),
        (format!(" {figure}"), Tone::Quiet),
    ]
}

/// The columns of the left and right ship at step `i` of `steps` and back, so the cycle loops.
fn drift(i: i32, steps: i32) -> (i32, i32) {
    let half = steps / 2;
    let t = if i <= half { i } else { steps - i };
    (8 + t * 5 / 2, 112 - t * 5 / 2)
}

/// Frames of the plan limit: three limited ships side by side, as long a label as a slot is wide.
fn plan_limit_frames() -> Vec<RgbFrame> {
    let cols = [30, 54, 78];
    let boxes = cols.map(hull_box);
    let labels = ["api", "web", "docs"].map(|n| {
        vec![
            (n.to_string(), Tone::Quiet),
            (" limit · resets 13:05".to_string(), Tone::Quiet),
        ]
    });
    let mut grid = TextGrid::new(COLS, ROWS);
    place_labels(&mut grid, &boxes, &labels, CELL, None);
    vec![picture(&grid, &cols); LIMIT_FRAMES]
}

/// Frames of two ships drifting onto a third, standing at column 60, and back, then the plan
/// limit fleet.
fn overlap_frames() -> Vec<RgbFrame> {
    let steps = 40;
    let drift_frames = (0..steps)
        .map(|i| {
            let (left, right) = drift(i, steps);
            let cols = [left, 60, right];
            let boxes = cols.map(hull_box);
            let labels = [
                label("alpha", "212 t/s"),
                label("beta", "done 3m"),
                label("gamma", "idle"),
            ];
            let mut grid = TextGrid::new(COLS, ROWS);
            place_labels(&mut grid, &boxes, &labels, CELL, None);
            picture(&grid, &cols)
        })
        .collect::<Vec<_>>();
    [drift_frames, plan_limit_frames()].concat()
}

/// Frames of the selection moving over three ships, held four frames each.
fn selection_frames() -> Vec<RgbFrame> {
    let cols = [10, 55, 100];
    let boxes = cols.map(hull_box);
    let labels = [
        label("alpha", "212 t/s"),
        label("beta", "done 3m"),
        label("gamma", "idle"),
    ];
    (0..cols.len() * SELECTION_HOLD)
        .map(|i| {
            let mut grid = TextGrid::new(COLS, ROWS);
            place_labels(&mut grid, &boxes, &labels, CELL, None);
            corners(&mut grid, &boxes[i / SELECTION_HOLD], CELL);
            picture(&grid, &cols)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{Rgb, RgbFrame};
    use super::{HULL, SEA, entries, overlap_frames, selection_frames, tone_rgb};
    use crate::ui::text::Tone;

    fn at(f: &RgbFrame, x: u16, y: u16) -> Rgb {
        f.px[usize::from(y) * usize::from(f.width) + usize::from(x)]
    }

    /// The pixel rows (in cell rows of 9) that hold any non-sea, non-hull pixel.
    fn text_rows(f: &RgbFrame) -> Vec<u16> {
        (0..f.height / 9)
            .filter(|&r| {
                (0..f.width).any(|x| {
                    (0..9).any(|dy| {
                        let p = at(f, x, r * 9 + dy);
                        p != SEA && p != HULL
                    })
                })
            })
            .collect()
    }

    #[test]
    fn labels_move_to_free_rows_while_the_ships_overlap() {
        let frames = overlap_frames();
        assert_eq!(frames.len(), 52);
        assert_eq!(text_rows(&frames[0]), vec![16]);
        // Ships stacked on the middle one: three labels in three different rows.
        let rows = text_rows(&frames[20]);
        // None goes above: that row lies on the ships.
        assert_eq!(rows, vec![16, 17, 18]);
        assert_eq!(rows.iter().copied().min(), Some(16));
        assert!(rows.iter().all(|&r| (1..=36).contains(&r)));
    }

    #[test]
    fn the_plan_limit_fleet_keeps_its_long_labels_apart() {
        let frames = overlap_frames();
        let last = frames.last().expect("frames");
        // The middle label cannot sit beside the first without touching it: it drops a row.
        assert_eq!(text_rows(last), vec![16, 17]);
        let quiet = tone_rgb(Tone::Quiet);
        let first_in = |row: u16| (0..last.width).find(|&x| at(last, x, row * 9 + 4) == quiet);
        assert!(first_in(16).is_some() && first_in(17).is_some());
        // Left to right on row 17 the middle label starts under its own hull, at column 55.
        assert!(first_in(17).is_some_and(|x| x / 6 >= 55));
    }

    #[test]
    fn the_selection_brackets_sit_on_one_ship_at_a_time() {
        let frames = selection_frames();
        assert_eq!(frames.len(), 12);
        // Ship one's hull: columns 10 to 23, rows 12 to 14, so pixels x 60..144, y 108..135.
        let f = &frames[4];
        assert_eq!(at(f, 60, 108), HULL);
        assert_eq!(at(f, 143, 134), HULL);
        assert_eq!(at(f, 59, 108), SEA);
        assert_eq!(at(f, 144, 134), SEA);
        assert_eq!(at(f, 60, 107), SEA);
        assert_eq!(at(f, 60, 135), SEA);
        let alert = tone_rgb(Tone::Alert);
        let has_alert = |f: &RgbFrame, x0: u16, x1: u16| {
            (x0..x1).any(|x| (0..f.height).any(|y| at(f, x, y) == alert))
        };
        // Ship columns 10, 55, 100 are 60, 330 and 600 pixels from the left.
        assert!(has_alert(&frames[0], 0, 200) && !has_alert(&frames[0], 200, 816));
        assert!(has_alert(&frames[4], 250, 500) && !has_alert(&frames[4], 0, 200));
        assert!(has_alert(&frames[8], 560, 816) && !has_alert(&frames[8], 0, 500));
    }

    #[test]
    fn the_entries_are_named() {
        let names: Vec<&str> = entries().iter().map(|e| e.name).collect();
        assert_eq!(names, ["labels-overlap", "selection-corners"]);
        assert_eq!(entries().len(), 2);
    }
}
