//! Gallery entry that flips between the reference picture's coarse block means and the Rust
//! scene's, so a misplaced or mis-coloured block blinks.
//!
//! Must not know: how the scene is painted beyond `Scene`'s calls; it reads the same table as
//! `tests/art_scene.rs`.

use super::{Entry, Rgb, RgbFrame};
use crate::world::canvas::Canvas;
use crate::world::scene::{Scene, SceneInput};

/// The reference table: a comment line, then rows of `rrggbb` tokens.
const TABLE: &str = include_str!("../../tests/data/scene-k1-blocks.txt");
/// Pixels on a block side.
const SIDE: usize = 8;
/// Block columns.
const COLS: usize = 34;
/// Block rows.
const ROWS: usize = 20;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "scene-vs-reference",
        title: "Scene vs reference",
        what_it_shows: "The reference picture's coarse block colours, then the Rust scene's, \
            one second each, with no ships: a block that differs blinks.",
        check: &[
            "the island sits in the middle with the lighthouse on top in both frames",
            "the pale aurora band lies under the top rows in both frames",
            "the snow-white land and the dark sea are in the same places",
            "no block jumps in brightness or hue between the two frames",
        ],
        fps: 1,
        scale: 2,
        frames,
    }]
}

/// The reference blocks, then the scene's, each as a full-size picture.
fn frames() -> Vec<RgbFrame> {
    let reference: Vec<Rgb> = TABLE.lines().skip(1).flat_map(row).collect();
    let mut scene = Scene::new(1);
    let input = SceneInput {
        t_ms: 0,
        ships: &[],
        spotlight: None,
        alarm: false,
    };
    let canvas = scene.paint(&input).0;
    let rust: Vec<Rgb> = (0..ROWS * COLS)
        .map(|i| mean(canvas, i % COLS, i / COLS))
        .collect();
    vec![blocks(&reference), blocks(&rust)]
}

/// One table line as colours; a bad token is black.
fn row(line: &str) -> Vec<Rgb> {
    line.split(' ')
        .map(|t| {
            let part = |i: usize| {
                t.get(i..i + 2)
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                    .unwrap_or(0)
            };
            Rgb {
                r: part(0),
                g: part(2),
                b: part(4),
            }
        })
        .collect()
}

/// The integer mean colour of one block of the canvas.
fn mean(canvas: &Canvas, bx: usize, by: usize) -> Rgb {
    let mut sum = [0u32; 3];
    let at = |v: usize, b: usize| i32::try_from(b * SIDE + v).unwrap_or(0);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let c = canvas.get(at(x, bx), at(y, by)).unwrap_or_default();
            for (s, v) in sum.iter_mut().zip([c.r, c.g, c.b]) {
                *s += u32::from(v);
            }
        }
    }
    let [r, g, b] = sum.map(|s| u8::try_from(s / 64).unwrap_or(u8::MAX));
    Rgb { r, g, b }
}

/// A picture of the blocks, each filled with its colour.
fn blocks(colours: &[Rgb]) -> RgbFrame {
    let (w, h) = (COLS * SIDE, ROWS * SIDE);
    let px = (0..h * w)
        .map(|i| {
            let (x, y) = (i % w / SIDE, i / w / SIDE);
            colours.get(y * COLS + x).copied().unwrap_or_default()
        })
        .collect();
    RgbFrame {
        width: u16::try_from(w).unwrap_or(0),
        height: u16::try_from(h).unwrap_or(0),
        px,
    }
}

#[cfg(test)]
mod tests {
    use super::{COLS, ROWS, Rgb, SIDE, blocks, entries, frames, mean};
    use crate::world::canvas::Canvas;
    use crate::world::scene::{Scene, SceneInput};

    #[test]
    fn two_full_size_frames_the_first_read_from_the_table() {
        let f = frames();
        assert_eq!(f.len(), 2);
        assert_eq!(usize::from(f[0].width), COLS * SIDE);
        assert_eq!(usize::from(f[0].height), ROWS * SIDE);
        assert_eq!(f[0].px.len(), f[1].px.len());
        assert_eq!(
            f[0].px[0],
            Rgb {
                r: 0x08,
                g: 0x0b,
                b: 0x18
            }
        );
        assert_ne!(f[1].px[0], Rgb::default(), "the scene's block is painted");
    }

    /// A colour that differs for every block position.
    fn tint(bx: usize, by: usize) -> Rgb {
        Rgb {
            r: u8::try_from(bx * 7).unwrap_or(0),
            g: u8::try_from(by * 11).unwrap_or(0),
            b: u8::try_from(bx + by * 3).unwrap_or(0),
        }
    }

    #[test]
    fn the_entry_is_one_slow_flip() {
        let all = entries();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "scene-vs-reference");
        assert_eq!((all[0].fps, all[0].scale), (1, 2));
    }

    #[test]
    fn mean_reads_its_own_block_and_floors_the_sum() {
        let mut c = Canvas::new(272, 160);
        for by in 0..ROWS {
            for bx in 0..COLS {
                for y in 0..SIDE {
                    for x in 0..SIDE {
                        let at = |v: usize, b: usize| i32::try_from(b * SIDE + v).unwrap_or(0);
                        c.set(at(x, bx), at(y, by), tint(bx, by));
                    }
                }
            }
        }
        for (bx, by) in [(0, 0), (2, 3), (3, 2), (33, 19), (17, 9)] {
            assert_eq!(mean(&c, bx, by), tint(bx, by));
        }
        // One bright pixel in a block adds 255/64 = 3 after flooring.
        c.set(
            8,
            8,
            Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
        );
        let m = mean(&c, 1, 1);
        let t = tint(1, 1);
        assert_eq!(m.r, t.r + (255 - t.r) / 64);
    }

    #[test]
    fn blocks_fill_each_square_with_its_colour() {
        let colours: Vec<Rgb> = (0..ROWS * COLS).map(|i| tint(i % COLS, i / COLS)).collect();
        let f = blocks(&colours);
        let w = usize::from(f.width);
        for (x, y) in [
            (0, 0),
            (7, 7),
            (8, 0),
            (0, 8),
            (43, 58),
            (271, 159),
            (135, 79),
        ] {
            assert_eq!(f.px[y * w + x], tint(x / SIDE, y / SIDE), "pixel {x},{y}");
        }
    }

    #[test]
    fn the_second_frame_is_the_scene_block_by_block() {
        let mut scene = Scene::new(1);
        let input = SceneInput {
            t_ms: 0,
            ships: &[],
            spotlight: None,
            alarm: false,
        };
        let canvas = scene.paint(&input).0;
        let f = frames();
        let w = usize::from(f[1].width);
        for (bx, by) in [(0, 0), (5, 7), (7, 5), (33, 19), (17, 9), (20, 2)] {
            assert_eq!(
                f[1].px[by * SIDE * w + bx * SIDE],
                mean(canvas, bx, by),
                "block {bx},{by}"
            );
        }
    }
}
