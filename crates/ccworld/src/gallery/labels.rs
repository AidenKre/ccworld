//! Gallery entries for the label grid: ship labels hanging at fixed spots under their hulls and
//! overlapping where ships pass, and the selection marker's cells following the selection.
//!
//! Must not know: sessions or the real ship art; ships here are plain blocks.

use ccworld_term::{Cell, Frame, Style};

use super::{Entry, Rgb, RgbFrame, raster};
use crate::ui::labels::{
    COVERED, LabelAnchor, MIN_COLS, MIN_ROWS, RESERVED, TextGrid, place_labels,
};
use crate::ui::marker::{LIT, Marker};
use crate::ui::text::{Seg, Tone};
use crate::world::extent::Rect;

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
/// Frames the crowd of blocked ships is held for.
pub(super) const CROWD_FRAMES: usize = 12;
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
            what_it_shows: "Two ships sail across the harbour and pass each other and a third \
                that lies still. Each label stays under its own hull, two lines when the \
                words do not fit one, and where hulls pass the labels lie over one another. \
                Then three limited ships lie side by side with long labels, and at the end ten \
                blocked ships with agents crowd one spot.",
            check: &[
                "no label ever moves but with its own ship: it stays under the hull at the \
                    same distance, left-aligned with it, in every frame",
                "when the ships pass, their labels lie over one another and the later one \
                    reads whole; nothing slides to a free row",
                "a label that does not fit 18 cells goes on two lines, the name first: \
                    `alpha` over `12k/min · 3 agents`",
                "after the drift, three limited ships lie 24 cells apart: each label keeps \
                    its own place, `documentation-sites` whole past the 18 cells into the free \
                    water, `limit` on the second line",
                "in the last frames the labels of ten blocked ships lie over one another \
                    from the same row: only the last is whole, `permission 2m · 3…`",
            ],
            fps: 8,
            scale: 1,
            frames: overlap_frames,
        },
        Entry {
            name: "selection-clearance",
            title: "Labels keep clear of the selection marker",
            what_it_shows: "Three ships side by side with their labels; the cells the \
                selection marker's four brackets lie on, drawn as solid blocks, move from one \
                ship to the next.",
            check: &[
                "exactly one ship has four groups of blocks, one at each corner of its hull, in every frame",
                "the groups sit just outside the hull, at its top and waterline",
                "no label, its own or a neighbour's, has a letter on a block",
                "the blocks jump straight to the next ship, with no trail left behind",
            ],
            fps: 4,
            scale: 1,
            frames: selection_frames,
        },
    ]
}

/// The anchor of the label of a hull of `HULL_W` cells starting at `col`: one cell in from the
/// hull's left edge, under its waterline.
fn hull_anchor(col: i32) -> LabelAnchor {
    LabelAnchor {
        left: (col + 1) * CELL.0,
        below: (HULL_TOP + HULL_H) * CELL.1,
        room: None,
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
    let mut frame = Frame::new(MIN_COLS, MIN_ROWS, sea);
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
        } else if ch == RESERVED {
            // The cells of the selection marker, as solid blocks: no label may touch them.
            let solid = Style {
                fg: LIT,
                bg: LIT,
                bold: false,
            };
            Cell::Glyph {
                ch: ' ',
                style: solid,
            }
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

/// `segs` with the number of agents after it, as a ship with subagents is labelled.
fn crewed(mut segs: Vec<Seg>, agents: &str) -> Vec<Seg> {
    segs.push((" · ".to_string(), Tone::Dim));
    segs.push((agents.to_string(), Tone::Text));
    segs
}

/// The columns of the left and right ship at step `i` of `steps` and back, so the cycle loops:
/// they cross the middle of the harbour, and each other, at the middle of the run.
fn drift(i: i32, steps: i32) -> (i32, i32) {
    let half = steps / 2;
    let t = if i <= half { i } else { steps - i };
    (8 + t * 104 / half, 112 - t * 104 / half)
}

/// Frames of the plan limit: three limited ships side by side, whose "name limit" is wider than
/// the 18 cells of a label, so the name has the first line and runs into the cells free of others.
fn plan_limit_frames() -> Vec<RgbFrame> {
    let cols = [30, 54, 78];
    let boxes = cols.map(hull_anchor);
    let labels = [
        "orders-api-service",
        "web-frontend-proxy",
        "documentation-sites",
    ]
    .map(|n| {
        vec![
            (n.to_string(), Tone::Quiet),
            (" limit".to_string(), Tone::Quiet),
        ]
    });
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    place_labels(&mut grid, &boxes, &labels, CELL, None);
    vec![picture(&grid, &cols); LIMIT_FRAMES]
}

/// Frames of the crowd: ten blocked ships three cells apart, each with three agents.
fn crowd_frames() -> Vec<RgbFrame> {
    let cols: [i32; 10] = std::array::from_fn(|i| 40 + 3 * i32::try_from(i).unwrap_or(0));
    let boxes = cols.map(hull_anchor);
    let labels: [Vec<Seg>; 10] = std::array::from_fn(|i| {
        let blocked = vec![
            (format!("ship-{i}"), Tone::Bright),
            (" permission 2m".to_string(), Tone::Alert),
        ];
        crewed(blocked, "3 agents")
    });
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    place_labels(&mut grid, &boxes, &labels, CELL, None);
    vec![picture(&grid, &cols); CROWD_FRAMES]
}

/// Frames of two ships sailing across the harbour past a third, standing at column 60, and back,
/// then the plan limit fleet and the crowd.
fn overlap_frames() -> Vec<RgbFrame> {
    let steps = 40;
    let drift_frames = (0..steps)
        .map(|i| {
            let (left, right) = drift(i, steps);
            let cols = [left, 60, right];
            let boxes = cols.map(hull_anchor);
            let labels = [
                crewed(label("alpha", "12k/min"), "3 agents"),
                label("beta", "done 3m"),
                label("gamma", "idle"),
            ];
            let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
            place_labels(&mut grid, &boxes, &labels, CELL, None);
            picture(&grid, &cols)
        })
        .collect::<Vec<_>>();
    [drift_frames, plan_limit_frames(), crowd_frames()].concat()
}

/// Frames of the selection moving over three ships, held four frames each.
fn selection_frames() -> Vec<RgbFrame> {
    let cols = [10, 55, 100];
    let boxes = cols.map(hull_anchor);
    let labels = [
        label("alpha", "12k/min"),
        label("beta", "done 3m"),
        label("gamma", "idle"),
    ];
    (0..cols.len() * SELECTION_HOLD)
        .map(|i| {
            let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
            place_labels(&mut grid, &boxes, &labels, CELL, None);
            let col = cols[i / SELECTION_HOLD];
            let body = Rect {
                x0: col * CELL.0,
                y0: HULL_TOP * CELL.1,
                x1: (col + HULL_W) * CELL.0,
                y1: (HULL_TOP + HULL_H) * CELL.1,
            };
            Marker::round(body, 1, (CELL.1, 36 * CELL.1)).reserve(&mut grid, CELL);
            picture(&grid, &cols)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{Rgb, RgbFrame};
    use super::{
        HULL, MIN_COLS, MIN_ROWS, SEA, TextGrid, entries, overlap_frames, picture,
        selection_frames, tone_rgb,
    };
    use crate::ui::marker::LIT;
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
    fn labels_stay_on_their_rows_while_the_ships_overlap() {
        let frames = overlap_frames();
        assert_eq!(frames.len(), 64);
        // Alpha's label has two lines; beta's and gamma's one.
        assert_eq!(text_rows(&frames[0]), vec![16, 17]);
        // Ships stacked on the middle one: the labels lie over one another on the same rows.
        let rows = text_rows(&frames[10]);
        assert_eq!(rows, vec![16, 17]);
        assert!(rows.iter().all(|&r| (1..=36).contains(&r)));
        assert_eq!(text_rows(&frames[19]), vec![16, 17]);
    }

    #[test]
    fn the_plan_limit_fleet_cuts_its_long_labels_to_their_own_places() {
        let frames = overlap_frames();
        let last = &frames[51];
        // Each name on the first row, `limit` on the second.
        assert_eq!(text_rows(last), vec![16, 17]);
        let quiet = tone_rgb(Tone::Quiet);
        let first_in = |row: u16| (0..last.width).find(|&x| at(last, x, row * 9 + 4) == quiet);
        assert!(first_in(16).is_some() && first_in(17).is_some());
        // The first label is at column 31, one cell in from its hull, on both rows.
        assert!(first_in(16).is_some_and(|x| x / 6 >= 31));
        assert!(first_in(17).is_some_and(|x| x / 6 >= 31));
    }

    #[test]
    fn the_crowd_lies_over_itself_on_two_rows_and_the_last_label_is_whole() {
        let last = overlap_frames().pop().expect("frames");
        let ink = |f: &RgbFrame, tone| f.px.iter().filter(|&&p| p == tone_rgb(tone)).count();
        // One reason on its own, to count its pixels.
        let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
        let one = [("permission 2m".to_string(), Tone::Alert)];
        grid.put(0, 1, &one);
        let one = picture(&grid, &[]);
        // The ten labels' reasons lie over one another, three cells apart: all of the last
        // one, a few letters of each before it.
        assert!(ink(&last, Tone::Alert) > ink(&one, Tone::Alert));
        assert!(ink(&last, Tone::Alert) < 10 * ink(&one, Tone::Alert));
        // Cell rows holding alert text: the second row only; the names take the first.
        let alert = tone_rgb(Tone::Alert);
        let rows: Vec<u16> = (0..last.height / 9)
            .filter(|&r| (0..last.width).any(|x| (0..9).any(|y| at(&last, x, r * 9 + y) == alert)))
            .collect();
        assert_eq!(rows, vec![17]);
    }

    #[test]
    fn the_selection_marker_sits_on_one_ship_at_a_time() {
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
        let alert = LIT;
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
        assert_eq!(names, ["labels-overlap", "selection-clearance"]);
        assert_eq!(entries().len(), 2);
    }
}
