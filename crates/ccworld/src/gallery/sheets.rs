//! Text art sheets: every gallery entry's real frames as palette-indexed pixel maps, so an
//! agent that must not open images can review the art. Run it with
//! `cargo run -p ccworld --features gallery --example gallery -- --sheets target/art-sheets`.
//!
//! Must not know: how any piece is drawn; frames come from the registry, so a sheet shows
//! exactly what the gallery's GIF shows.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use super::motion_sheets::render_motion;
use super::sheet_lookup::Lookup;
use super::sheet_sources::sources;
use super::{Entry, Rgb, RgbFrame, registry};

/// The command that writes the sheets, printed at the top of each one.
pub const COMMAND: &str =
    "cargo run -p ccworld --features gallery --example gallery -- --sheets target/art-sheets";
/// Symbols for colours, most frequent first; the first is the picture's background.
const SYMBOLS: &str =
    ".#@%&*+=-:;~ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789^_/\\|<>?!$";
/// Colours closer than this (squared distance, about 3 per channel) share one symbol, so a
/// smooth gradient does not use up the symbols that tell the sprite's shades apart.
const TOLERANCE: i32 = 27;
/// Pictures with more pixels than this show fewer frames, to keep the sheet readable.
const BIG_AREA: usize = 30_000;

/// The indexes of up to `want` frames out of `count`, evenly spread, first and last included.
pub(super) fn pick_frames(count: usize, want: usize) -> Vec<usize> {
    if count <= want {
        return (0..count).collect();
    }
    let last = want.saturating_sub(1).max(1);
    let mut out: Vec<usize> = (0..want).map(|i| i * (count - 1) / last).collect();
    out.dedup();
    out
}

/// The sort key of a colour, for deterministic ties.
fn key(c: Rgb) -> (u8, u8, u8) {
    (c.r, c.g, c.b)
}

/// Adds the colours of `row` to `counts`, one hash update per run of equal neighbours: art
/// is mostly flat runs, and an unoptimised build pays for every update.
fn count_run_lengths(counts: &mut HashMap<Rgb, usize>, row: &[Rgb]) {
    for run in row.chunk_by(|a, b| a == b) {
        if let Some(first) = run.first() {
            *counts.entry(*first).or_default() += run.len();
        }
    }
}

/// The most frequent colour over all the frames, ties going to the smaller colour.
pub(super) fn modal(frames: &[&RgbFrame]) -> Rgb {
    let mut counts: HashMap<Rgb, usize> = HashMap::new();
    for f in frames {
        count_run_lengths(&mut counts, &f.px);
    }
    counts
        .into_iter()
        .max_by_key(|(c, n)| (*n, std::cmp::Reverse(key(*c))))
        .map_or_default(|(c, _)| c)
}

/// A crop rectangle: `x0..x1` by `y0..y1`, end exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Crop {
    /// First column.
    pub x0: usize,
    /// First row.
    pub y0: usize,
    /// One past the last column.
    pub x1: usize,
    /// One past the last row.
    pub y1: usize,
}

/// The box around every pixel that is not `background` in any frame, plus one pixel each way
/// (kept inside the picture). A picture that is all background keeps its whole size.
pub(super) fn crop_box(frames: &[&RgbFrame], background: Rgb) -> Crop {
    let (width, height) = frames
        .first()
        .map_or((0, 0), |f| (usize::from(f.width), usize::from(f.height)));
    let mut found: Option<Crop> = None;
    for f in frames {
        for (row, line) in f.px.chunks(width.max(1)).enumerate() {
            // The first and last lit pixel of a row are all its box needs.
            let Some(left) = line.iter().position(|p| *p != background) else {
                continue;
            };
            let right = line.iter().rposition(|p| *p != background).unwrap_or(left);
            let (x0, x1) =
                found.map_or((left, right + 1), |h| (h.x0.min(left), h.x1.max(right + 1)));
            let (y0, y1) = found.map_or((row, row + 1), |h| (h.y0.min(row), h.y1.max(row + 1)));
            found = Some(Crop { x0, y0, x1, y1 });
        }
    }
    found.map_or(
        Crop {
            x0: 0,
            y0: 0,
            x1: width,
            y1: height,
        },
        |c| Crop {
            x0: c.x0.saturating_sub(1),
            y0: c.y0.saturating_sub(1),
            x1: (c.x1 + 1).min(width),
            y1: (c.y1 + 1).min(height),
        },
    )
}

/// Colours mapped to one character each.
pub(super) struct Palette {
    /// Colour, its symbol and how many pixels it stands for, most frequent first.
    pub entries: Vec<(Rgb, char, usize)>,
    /// Whether rarer colours were folded into the nearest listed one.
    pub merged: bool,
}

/// Squared distance between two colours.
fn distance(a: Rgb, b: Rgb) -> i32 {
    let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
    d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)
}

/// The rows of `crop` inside `f`, each cut to the crop's columns.
fn crop_rows(f: &RgbFrame, crop: Crop) -> impl Iterator<Item = &[Rgb]> {
    let (w, h) = (usize::from(f.width), usize::from(f.height));
    (crop.y0..crop.y1.min(h)).filter_map(move |y| f.px.get(y * w + crop.x0..y * w + crop.x1.min(w)))
}

impl Palette {
    /// The palette of every pixel in `crop` of every frame, with `background` first.
    pub(super) fn build(frames: &[&RgbFrame], crop: Crop, background: Rgb) -> Self {
        let mut counts: HashMap<Rgb, usize> = HashMap::new();
        for f in frames {
            for row in crop_rows(f, crop) {
                count_run_lengths(&mut counts, row);
            }
        }
        counts.entry(background).or_default();
        let mut ranked: Vec<(Rgb, usize)> = counts.into_iter().collect();
        ranked.sort_by_key(|(c, n)| (*c != background, std::cmp::Reverse(*n), key(*c)));
        let symbols: Vec<char> = SYMBOLS.chars().collect();
        let mut merged = false;
        let mut entries: Vec<(Rgb, char, usize)> = Vec::new();
        for (c, n) in ranked {
            let near = entries
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| distance(e.0, c))
                .map(|(at, e)| (at, distance(e.0, c)));
            match near {
                Some((at, d)) if d <= TOLERANCE || entries.len() >= symbols.len() => {
                    entries[at].2 += n;
                    merged = true;
                }
                _ => entries.push((c, symbols[entries.len()], n)),
            }
        }
        Self { entries, merged }
    }

    /// The symbol for `colour`: its own, or the nearest listed one.
    pub(super) fn symbol(&self, colour: Rgb) -> char {
        self.entries
            .iter()
            .find(|e| e.0 == colour)
            .or_else(|| self.entries.iter().min_by_key(|e| distance(e.0, colour)))
            .map_or('?', |e| e.1)
    }
}

/// `#rrggbb` for a colour.
pub(super) fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// One sheet's text for the entry `name` showing `frames`, which are the frames `picked` of
/// `total`.
pub(super) fn render(
    (name, title): (&str, &str),
    frames: &[&RgbFrame],
    (picked, total): (&[usize], usize),
) -> String {
    let background = modal(frames);
    let crop = crop_box(frames, background);
    let palette = Palette::build(frames, crop, background);
    let (w, h) = (crop.x1 - crop.x0, crop.y1 - crop.y0);
    let full = frames.first().map_or((0, 0), |f| (f.width, f.height));
    let mut out = format!("# art sheet: {name} ({title})\n# command: {COMMAND}\n");
    writeln!(
        out,
        "# size: {w}x{h} px, one character per pixel, cropped from {}x{} at x={} y={} (non-background box plus 1 px)",
        full.0, full.1, crop.x0, crop.y0
    )
    .ok();
    writeln!(out, "# frames shown: {picked:?} of {total} (0 is first)").ok();
    if palette.merged {
        writeln!(
            out,
            "# note: colours within 3/255 per channel share a symbol (their pixel counts are added), and past the last symbol the rarest take the nearest"
        )
        .ok();
    }
    writeln!(
        out,
        "# legend: char hex pixel-count (first char is the background)"
    )
    .ok();
    for (c, s, n) in &palette.entries {
        writeln!(out, "#   {s} {} {n}", hex(*c)).ok();
    }
    let mut symbols = Lookup::new(&palette);
    for (f, index) in frames.iter().zip(picked) {
        writeln!(out, "\n## {name} frame {index} of {total}, size {w}x{h}").ok();
        for y in crop.y0..crop.y1 {
            let at = y * usize::from(f.width);
            writeln!(out, "{}", symbols.text(&f.px[at + crop.x0..at + crop.x1])).ok();
        }
    }
    out
}

/// Writes one sheet per registry entry and `INDEX.txt` into `dir`; returns the sheet count.
pub fn run_sheets(dir: &Path) -> io::Result<usize> {
    write_sheets(dir, &registry(), fresh_frames)
}

/// The frames of `e`, rendered by the entry itself.
fn fresh_frames(e: &Entry) -> Vec<RgbFrame> {
    (e.frames)()
}

/// The work of `run_sheets` for `entries`, whose frames `frames_of` supplies.
pub(super) fn write_sheets(
    dir: &Path,
    entries: &[Entry],
    frames_of: impl Fn(&Entry) -> Vec<RgbFrame>,
) -> io::Result<usize> {
    fs::create_dir_all(dir)?;
    let mut index = format!(
        "# art sheets index\n# command: {COMMAND}\n# each sheet, then the source file:function that draws it\n\n# SHEETS (real size, a few frames each)\n"
    );
    let mut anims = String::from(
        "\n# ANIMATIONS (motion sheets: every tick listed with changed px and bbox, maps of the changed region)\n",
    );
    for e in entries {
        let all = frames_of(e);
        let big = all.first().is_some_and(|f| f.px.len() > BIG_AREA);
        let picked = pick_frames(all.len(), if big { 3 } else { 4 });
        let shown: Vec<&RgbFrame> = picked.iter().filter_map(|i| all.get(*i)).collect();
        let text = render((e.name, e.title), &shown, (&picked, all.len()));
        fs::write(dir.join(format!("{}.txt", e.name)), text)?;
        writeln!(index, "\n{}.txt  ({})", e.name, e.title).ok();
        for s in sources(e.name) {
            writeln!(index, "    crates/ccworld/src/{s}").ok();
        }
        if all.len() > 1 {
            let motion = render_motion(e.name, e.title, e.fps, &all);
            fs::write(dir.join(format!("{}.motion.txt", e.name)), motion)?;
            writeln!(
                anims,
                "\n{}.motion.txt  ({}): {} frames at {} ticks a second",
                e.name,
                e.title,
                all.len(),
                e.fps
            )
            .ok();
            for s in sources(e.name) {
                writeln!(anims, "    crates/ccworld/src/{s}").ok();
            }
        }
    }
    index.push_str(&anims);
    fs::write(dir.join("INDEX.txt"), index)?;
    Ok(entries.len())
}

#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod tests {
    use super::super::{Rgb, RgbFrame, registry};
    use super::{
        Crop, Palette, crop_box, hex, modal, pick_frames, render, run_sheets, write_sheets,
    };
    use crate::gallery::sheet_sources::sources;
    use crate::gallery::{rendered, samples};

    const A: Rgb = Rgb::new(0, 0, 0);
    const B: Rgb = Rgb::new(255, 0, 0);
    const C: Rgb = Rgb::new(0, 255, 16);

    fn frame(w: u16, px: &[Rgb]) -> RgbFrame {
        RgbFrame {
            width: w,
            height: u16::try_from(px.len()).unwrap_or(0) / w,
            px: px.to_vec(),
        }
    }

    #[test]
    fn frames_are_spread_evenly_and_keep_the_ends() {
        assert_eq!(pick_frames(3, 4), [0, 1, 2]);
        assert_eq!(pick_frames(0, 4), Vec::<usize>::new());
        assert_eq!(pick_frames(10, 4), [0, 3, 6, 9]);
        assert_eq!(pick_frames(40, 3), [0, 19, 39]);
        assert_eq!(pick_frames(5, 1), [0]);
    }

    #[test]
    fn the_modal_colour_wins_and_ties_go_to_the_smaller() {
        let f = frame(2, &[B, A, A, B]);
        assert_eq!(modal(&[&f]), A);
        let g = frame(2, &[C, C, B, B]);
        assert_eq!(modal(&[&g]), C);
    }

    #[test]
    fn the_crop_is_clamped_to_the_picture_and_unions_the_frames() {
        let mut one = vec![A; 20];
        one[0] = B;
        let mut two = vec![A; 20];
        two[19] = B;
        let (f, g) = (frame(5, &one), frame(5, &two));
        assert_eq!(
            crop_box(&[&f, &g], A),
            Crop {
                x0: 0,
                y0: 0,
                x1: 5,
                y1: 4
            }
        );
    }

    #[test]
    fn an_empty_picture_keeps_its_whole_size() {
        let f = frame(3, &[A; 6]);
        assert_eq!(
            crop_box(&[&f], A),
            Crop {
                x0: 0,
                y0: 0,
                x1: 3,
                y1: 2
            }
        );
    }

    #[test]
    fn the_background_gets_the_first_symbol_and_counts_are_exact() {
        let f = frame(2, &[B, A, A, C]);
        let crop = Crop {
            x0: 0,
            y0: 0,
            x1: 2,
            y1: 2,
        };
        let p = Palette::build(&[&f], crop, A);
        assert!(!p.merged);
        assert_eq!(p.entries[0], (A, '.', 2));
        assert_eq!(p.entries.len(), 3);
        assert_eq!(p.symbol(A), '.');
        assert_ne!(p.symbol(B), p.symbol(C));
        assert_eq!(p.entries.iter().map(|e| e.2).sum::<usize>(), 4);
    }

    #[test]
    fn too_many_colours_fold_into_the_nearest_listed_one() {
        let px: Vec<Rgb> = (0..=99)
            .map(|i| Rgb::new(i % 10 * 25, i / 10 * 25, 0))
            .collect();
        let f = frame(10, &px);
        let crop = Crop {
            x0: 0,
            y0: 0,
            x1: 10,
            y1: 10,
        };
        let p = Palette::build(&[&f], crop, A);
        assert!(p.merged);
        assert_eq!(p.entries.len(), super::SYMBOLS.chars().count());
        assert_eq!(p.entries.iter().map(|e| e.2).sum::<usize>(), 100);
        // A colour that lost its symbol is drawn as the nearest one.
        let dropped = px
            .iter()
            .find(|c| !p.entries.iter().any(|e| e.0 == **c))
            .copied()
            .unwrap_or(A);
        assert_ne!(dropped, A);
        let nearest = p
            .entries
            .iter()
            .min_by_key(|e| super::distance(e.0, dropped))
            .map(|e| e.1);
        assert_eq!(Some(p.symbol(dropped)), nearest);
    }

    #[test]
    fn near_identical_colours_share_a_symbol_and_add_their_counts() {
        let near = Rgb::new(1, 1, 1);
        let far = Rgb::new(9, 0, 0);
        let f = frame(2, &[A, A, near, far]);
        let crop = Crop {
            x0: 0,
            y0: 0,
            x1: 2,
            y1: 2,
        };
        let p = Palette::build(&[&f], crop, A);
        assert!(p.merged);
        assert_eq!(p.entries.len(), 2);
        assert_eq!(p.entries[0], (A, '.', 3));
        assert_eq!(p.symbol(near), '.');
        assert_ne!(p.symbol(far), '.');
    }

    #[test]
    fn hex_is_lower_case_and_padded() {
        assert_eq!(hex(C), "#00ff10");
    }

    #[test]
    fn a_sheet_names_the_piece_the_command_the_legend_and_the_pixels() {
        let mut px = vec![A; 16];
        px[5] = B;
        let f = frame(4, &px);
        let text = render(("demo", "Demo piece"), &[&f], (&[7], 9));
        assert!(text.starts_with("# art sheet: demo (Demo piece)\n# command: cargo run"));
        assert!(text.contains("# size: 3x3 px"));
        assert!(text.contains("# frames shown: [7] of 9"));
        assert!(text.contains("#   . #000000 8"));
        assert!(text.contains("#   # #ff0000 1"));
        assert!(text.contains("## demo frame 7 of 9, size 3x3\n...\n.#.\n...\n"));
    }

    #[test]
    fn every_registry_entry_has_sources_for_the_index() {
        for e in registry() {
            assert!(!sources(e.name).is_empty(), "{}: no sources", e.name);
        }
        assert_eq!(sources("no-such-entry").len(), 0);
    }

    #[test]
    fn run_sheets_draws_a_sheet_from_the_entry_s_own_render() {
        let dir = std::env::temp_dir().join(format!("ccworld-run-sheets-{}", std::process::id()));
        // A directory where the first entry's motion sheet goes stops the run after one
        // render: rendering the whole registry here would cost every mutation run that again.
        std::fs::create_dir_all(dir.join("test-pattern.motion.txt")).ok();
        assert!(run_sheets(&dir).is_err());
        let own = samples::test_pattern();
        let shown = [&own[0], &own[7], &own[15], &own[23]];
        let picked: (&[usize], usize) = (&[0, 7, 15, 23], 24);
        let sheet = std::fs::read_to_string(dir.join("test-pattern.txt")).unwrap_or_default();
        assert_eq!(
            sheet,
            render(("test-pattern", "Test pattern"), &shown, picked)
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_sheet_writer_writes_a_sheet_per_entry_and_an_index() {
        let dir = std::env::temp_dir().join(format!("ccworld-sheets-{}", std::process::id()));
        // The shared render, so that no entry is drawn twice in one test process.
        let n =
            write_sheets(&dir, &registry(), |e| rendered::frames_of(e.name).to_vec()).unwrap_or(0);
        assert_eq!(n, registry().len());
        let index = std::fs::read_to_string(dir.join("INDEX.txt")).unwrap_or_default();
        for e in registry() {
            assert!(index.contains(&format!("{}.txt", e.name)));
            assert!(dir.join(format!("{}.txt", e.name)).is_file());
        }
        assert!(index.contains("crates/ccworld/src/world/ship.rs:ship_sprite"));
        assert!(index.contains("# ANIMATIONS"));
        assert!(index.contains("flare-fire.motion.txt  (Flare and fire"));
        assert!(index.contains(" ticks a second"));
        assert!(dir.join("flare-fire.motion.txt").is_file());
        std::fs::remove_dir_all(&dir).ok();
    }
}
