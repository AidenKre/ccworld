//! Motion sheets: one text file per animation that lists, for every frame, how many pixels
//! changed and where, then draws the changed region as pixel maps for every Nth frame.
//!
//! Must not know: how any frame is drawn; it compares the frames the registry gives it.

use std::fmt::Write as _;

use super::sheet_lookup::Lookup;
use super::sheets::{COMMAND, Crop, Palette, hex, modal};
use super::{Rgb, RgbFrame};

/// Entries that get a map of every frame: the fire and the flags the owner flagged.
const EVERY_FRAME: [&str; 4] = ["flare-fire", "ship-states", "ship-gunports", "freeze-over"];
/// Most maps in a motion sheet, and for the entries in `EVERY_FRAME`.
const MAPS: usize = 24;
/// Most maps for an entry in `EVERY_FRAME`.
const MAPS_PRIORITY: usize = 90;
/// Characters of pixel maps a motion sheet aims for at most.
const BUDGET: usize = 400_000;

/// How many pixels differ between two same-sized frames, and the box round them.
pub(super) fn diff(before: &RgbFrame, after: &RgbFrame) -> (usize, Option<Crop>) {
    let width = usize::from(before.width).max(1);
    let mut changed = 0;
    let mut bbox: Option<Crop> = None;
    let rows = before.px.chunks(width).zip(after.px.chunks(width));
    for (row, (old, new)) in rows.enumerate() {
        // Most rows of a tick are untouched; one pass tells, and only the rest are searched.
        let differs = |pair: &(&Rgb, &Rgb)| pair.0 != pair.1;
        let n = old.iter().zip(new).filter(differs).count();
        let Some(left) = old.iter().zip(new).position(|p| differs(&p)) else {
            continue;
        };
        changed += n;
        let right = old
            .iter()
            .zip(new)
            .rposition(|p| differs(&p))
            .unwrap_or(left);
        bbox = Some(bbox.map_or(
            Crop {
                x0: left,
                y0: row,
                x1: right + 1,
                y1: row + 1,
            },
            |h| Crop {
                x0: h.x0.min(left),
                y0: h.y0.min(row),
                x1: h.x1.max(right + 1),
                y1: h.y1.max(row + 1),
            },
        ));
    }
    (changed, bbox)
}

/// The union of two optional boxes.
fn union(a: Option<Crop>, b: Option<Crop>) -> Option<Crop> {
    match (a, b) {
        (Some(a), Some(b)) => Some(Crop {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        }),
        (a, None) => a,
        (None, b) => b,
    }
}

/// The step between mapped frames and the mapped indexes: every `step`th of `count`, and the
/// last one too.
pub(super) fn map_ticks(count: usize, max_maps: usize) -> (usize, Vec<usize>) {
    let step = count.div_ceil(max_maps.max(1)).max(1);
    let mut ticks: Vec<usize> = (0..count).step_by(step).collect();
    if count > 0 && ticks.last() != Some(&(count - 1)) {
        ticks.push(count - 1);
    }
    (step, ticks)
}

/// A copy of `crop` of `f` as a picture of its own.
fn cut(f: &RgbFrame, crop: Crop) -> RgbFrame {
    let w = usize::from(f.width);
    let mut px = Vec::new();
    for y in crop.y0..crop.y1 {
        px.extend_from_slice(&f.px[y * w + crop.x0..y * w + crop.x1]);
    }
    RgbFrame {
        width: u16::try_from(crop.x1 - crop.x0).unwrap_or(0),
        height: u16::try_from(crop.y1 - crop.y0).unwrap_or(0),
        px,
    }
}

/// The box as text for a tick line.
fn show(bbox: Option<Crop>) -> String {
    bbox.map_or("none".to_string(), |b| {
        format!("x={}..{} y={}..{}", b.x0, b.x1 - 1, b.y0, b.y1 - 1)
    })
}

/// One line per tick change and one for the wrap, the box round everything that moved, and how
/// many ticks changed nothing.
fn tick_lines(frames: &[RgbFrame]) -> (String, Option<Crop>, usize) {
    let mut lines = String::new();
    let mut moved: Option<Crop> = None;
    let mut still = 0;
    for (i, pair) in frames.windows(2).enumerate() {
        let (n, bbox) = diff(&pair[0], &pair[1]);
        moved = union(moved, bbox);
        still += usize::from(n == 0);
        let at = show(bbox);
        writeln!(
            lines,
            "tick {:3} -> {:3}  changed px: {n}, bbox: {at}",
            i,
            i + 1
        )
        .ok();
    }
    if let (Some(first), Some(last)) = (frames.first(), frames.last()) {
        let (n, bbox) = diff(last, first);
        let at = show(bbox);
        writeln!(
            lines,
            "wrap {:3} -> {:3}  changed px: {n}, bbox: {at}  (0 means the cycle closes)",
            frames.len() - 1,
            0
        )
        .ok();
    }
    (lines, moved, still)
}

/// The text of `name`'s motion sheet: `frames` shown at `fps` ticks a second.
pub(super) fn render_motion(name: &str, title: &str, fps: u16, frames: &[RgbFrame]) -> String {
    let count = frames.len();
    let (w, h) = frames
        .first()
        .map_or((0, 0), |f| (usize::from(f.width), usize::from(f.height)));
    let (lines, moved, still) = tick_lines(frames);
    let crop = moved.map_or(
        Crop {
            x0: 0,
            y0: 0,
            x1: w,
            y1: h,
        },
        |c| Crop {
            x0: c.x0.saturating_sub(1),
            y0: c.y0.saturating_sub(1),
            x1: (c.x1 + 1).min(w),
            y1: (c.y1 + 1).min(h),
        },
    );
    let area = ((crop.x1 - crop.x0) * (crop.y1 - crop.y0)).max(1);
    let cap = if EVERY_FRAME.contains(&name) {
        MAPS_PRIORITY
    } else {
        MAPS
    };
    let (step, ticks) = map_ticks(count, cap.min(BUDGET / area).max(3));
    let ticks = if moved.is_none() { vec![0] } else { ticks };
    let shown: Vec<RgbFrame> = ticks
        .iter()
        .filter_map(|i| frames.get(*i))
        .map(|f| cut(f, crop))
        .collect();
    let refs: Vec<&RgbFrame> = shown.iter().collect();
    let whole = Crop {
        x0: 0,
        y0: 0,
        x1: crop.x1 - crop.x0,
        y1: crop.y1 - crop.y0,
    };
    let palette = Palette::build(&refs, whole, modal(&refs));
    let mut out = format!("# motion sheet: {name} ({title})\n# command: {COMMAND}\n");
    writeln!(
        out,
        "# {count} frames at {fps} ticks a second ({}.{:02} s per cycle); {still} ticks change nothing",
        count * 100 / usize::from(fps.max(1)) / 100,
        count * 100 / usize::from(fps.max(1)) % 100
    )
    .ok();
    writeln!(
        out,
        "# maps: every {step} tick(s), last included: {ticks:?}; changed region only, x={}..{} y={}..{} of the {w}x{h} picture (changed box plus 1 px)",
        crop.x0, crop.x1 - 1, crop.y0, crop.y1 - 1
    )
    .ok();
    writeln!(
        out,
        "# legend: char hex pixel-count (first char is the background)"
    )
    .ok();
    for (c, s, n) in &palette.entries {
        writeln!(out, "#   {s} {} {n}", hex(*c)).ok();
    }
    writeln!(out, "\n## per tick changes\n{lines}").ok();
    let mut symbols = Lookup::new(&palette);
    for (f, i) in shown.iter().zip(&ticks) {
        writeln!(
            out,
            "## {name} tick {i} of {count}, size {}x{}",
            f.width, f.height
        )
        .ok();
        for row in f.px.chunks(usize::from(f.width).max(1)) {
            writeln!(out, "{}", symbols.text(row)).ok();
        }
        writeln!(out).ok();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{Rgb, RgbFrame};
    use super::{Crop, cut, diff, map_ticks, render_motion};

    const A: Rgb = Rgb::new(0, 0, 0);
    const B: Rgb = Rgb::new(255, 0, 0);

    fn frame(lit: &[usize]) -> RgbFrame {
        let mut px = vec![A; 20];
        for i in lit {
            px[*i] = B;
        }
        RgbFrame {
            width: 5,
            height: 4,
            px,
        }
    }

    #[test]
    fn a_diff_counts_pixels_and_boxes_them() {
        let (n, bbox) = diff(&frame(&[]), &frame(&[6, 13]));
        assert_eq!(n, 2);
        assert_eq!(
            bbox,
            Some(Crop {
                x0: 1,
                y0: 1,
                x1: 4,
                y1: 3
            })
        );
        assert_eq!(diff(&frame(&[3]), &frame(&[3])), (0, None));
    }

    #[test]
    fn a_single_changed_pixel_is_boxed_to_exactly_itself() {
        let (n, bbox) = diff(&frame(&[]), &frame(&[13]));
        assert_eq!(n, 1);
        assert_eq!(
            bbox,
            Some(Crop {
                x0: 3,
                y0: 2,
                x1: 4,
                y1: 3
            })
        );
    }

    #[test]
    fn a_diff_counts_every_change_in_a_row_and_boxes_the_outermost() {
        // Row 1 of the 5-wide frame, columns 1, 3 and 4 lit; column 2 is left as it was.
        let (n, bbox) = diff(&frame(&[7]), &frame(&[6, 7, 8, 9]));
        assert_eq!(n, 3);
        assert_eq!(
            bbox,
            Some(Crop {
                x0: 1,
                y0: 1,
                x1: 5,
                y1: 2
            })
        );
    }

    #[test]
    fn ticks_step_evenly_and_always_end_on_the_last() {
        assert_eq!(map_ticks(5, 24), (1, vec![0, 1, 2, 3, 4]));
        assert_eq!(map_ticks(10, 3), (4, vec![0, 4, 8, 9]));
        assert_eq!(map_ticks(9, 3), (3, vec![0, 3, 6, 8]));
        assert_eq!(map_ticks(0, 3), (1, vec![]));
    }

    #[test]
    fn a_cut_is_the_box_as_its_own_picture() {
        let f = cut(
            &frame(&[6]),
            Crop {
                x0: 1,
                y0: 1,
                x1: 3,
                y1: 3,
            },
        );
        assert_eq!((f.width, f.height), (2, 2));
        assert_eq!(f.px, [B, A, A, A]);
    }

    #[test]
    fn the_sheet_lists_each_tick_the_wrap_and_the_changed_region() {
        let frames = [frame(&[6]), frame(&[7]), frame(&[6])];
        let text = render_motion("demo", "Demo", 5, &frames);
        assert!(text.contains("# 3 frames at 5 ticks a second (0.60 s per cycle); 0 ticks"));
        assert!(text.contains("tick   0 ->   1  changed px: 2, bbox: x=1..2 y=1..1"));
        assert!(text.contains("tick   1 ->   2  changed px: 2"));
        assert!(text.contains("wrap   2 ->   0  changed px: 0, bbox: none"));
        assert!(text.contains("x=0..3 y=0..2 of the 5x4 picture"));
        assert!(text.contains("## demo tick 2 of 3, size 4x3\n"));
        assert!(text.contains("\n.#..\n") || text.contains("\n..#.\n"));
    }

    #[test]
    fn a_still_animation_shows_one_map() {
        let frames = [frame(&[1]), frame(&[1])];
        let text = render_motion("still", "Still", 2, &frames);
        assert!(text.contains("1 ticks change nothing"));
        assert!(text.contains("[0]"));
        assert_eq!(text.matches("## still tick").count(), 1);
    }

    #[test]
    fn the_fire_and_flag_entries_map_every_frame() {
        let frames: Vec<RgbFrame> = (0..30).map(|i| frame(&[i % 20])).collect();
        let plain = render_motion("demo", "Demo", 5, &frames);
        assert_eq!(plain.matches("## demo tick").count(), 16);
        let fire = render_motion("flare-fire", "Fire", 5, &frames);
        assert_eq!(fire.matches("## flare-fire tick").count(), 30);
        assert!(fire.contains("# legend: char hex pixel-count"));
        assert!(fire.contains(&super::hex(B)));
    }
}
