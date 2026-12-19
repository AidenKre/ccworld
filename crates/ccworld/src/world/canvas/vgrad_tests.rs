//! `Canvas::vgrad` writes each row as a slice. It must leave the pixels, the blocks a tracked
//! canvas reports and puts back, and the name of the state of an untracked one, as a write of
//! each pixel does.

use ccworld_term::Rgb;

use super::*;

const RED: Rgb = Rgb::new(255, 0, 0);
const BLUE: Rgb = Rgb::new(0, 0, 255);
const GREY: Rgb = Rgb::new(90, 90, 90);

/// The gradient as it was written: a `set` for every pixel of every row.
fn vgrad_reference(c: &mut Canvas, y0: i32, y1: i32, stops: &[(Alpha, Rgb)]) {
    let span = (i64::from(y1) - i64::from(y0) - 1).max(1);
    for y in y0.max(0)..y1.min(c.h) {
        let t = ((i64::from(y) - i64::from(y0)) * FULL / span).clamp(0, FULL);
        let Some(colour) = gradient_colour(stops, t) else {
            return;
        };
        for x in 0..c.w {
            c.set(x, y, colour);
        }
    }
}

/// The (row of cells, block) pairs `c` reports as changed to a reader that was told `seen`.
fn changed(c: &Canvas, seen: Option<Seen>) -> Vec<(usize, usize)> {
    let changes = c.changes(seen).unwrap();
    let across = usize::try_from(c.width()).unwrap().div_ceil(8);
    let down = usize::try_from(c.height()).unwrap().div_ceil(4);
    (0..down)
        .flat_map(|row| (0..across).map(move |at| (row, at)))
        .filter(|&(row, at)| changes.block(row, at))
        .collect()
}

/// A canvas of `w` x `h` pixels of patterned colour that tracks, was made equal to the
/// returned base twice, and whose changes were taken; or one that does not track and was made
/// equal to the base, so that its state has a name.
fn settled(w: i32, h: i32, tracked: bool) -> (Canvas, Canvas, Option<Seen>) {
    let mut base = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            base.set(
                x,
                y,
                Rgb::new(u8::try_from((x * 7 + y) % 251).unwrap(), 5, 9),
            );
        }
    }
    assert!(base.copy_from(&Canvas::new(w, h)));
    let mut c = Canvas::new(w, h);
    if tracked {
        c.track();
    }
    assert!(c.copy_from(&base));
    assert!(c.copy_from(&base));
    let seen = c.take_changes();
    (c, base, seen)
}

/// A canvas, what its reader was last told, and the base it was made equal to.
type Held<'a> = (&'a mut Canvas, Option<Seen>, &'a Canvas);

/// Whether `fast` is `slow` in everything a reader or a copy can tell, both having been made
/// equal to a base before: the numbers that name a state differ between two canvases, so only
/// whether there is one is compared.
fn same(fast: &mut Held, slow: &mut Held, case: &str) {
    for after in [false, true] {
        let tag = format!("{case} {}", if after { "put back" } else { "painted" });
        assert!(*fast.0 == *slow.0, "pixels {tag}");
        assert_eq!(fast.0.stamp == 0, slow.0.stamp == 0, "stamp {tag}");
        if fast.0.track.is_some() {
            assert_eq!(
                changed(fast.0, fast.1),
                changed(slow.0, slow.1),
                "changes {tag}"
            );
        }
        // Putting back what was written gives the base again only if the same blocks were
        // noted.
        assert!(fast.0.copy_from(fast.2) && slow.0.copy_from(slow.2));
    }
}

#[test]
fn rows_written_as_slices_are_those_written_a_pixel_at_a_time() {
    let stop_lists: [&[(Alpha, Rgb)]; 5] = [
        &[],
        &[(100, RED)],
        &[(0, RED), (256, BLUE)],
        &[(30, RED), (128, GREY), (200, BLUE)],
        &[(256, BLUE), (0, RED)],
    ];
    let (mut tested, mut painted) = (0, 0);
    for w in [0, 1, 2, 7, 8, 9, 15, 16, 17, 33] {
        for h in [0, 1, 2, 4, 5, 9] {
            for tracked in [false, true] {
                for (y0, y1) in [
                    (0, h),
                    (1, h - 1),
                    (-3, h + 4),
                    (-2, 1),
                    (h - 1, h + 5),
                    (2, 2),
                    (3, 1),
                    (i32::MIN, i32::MAX),
                    (i32::MAX, i32::MIN),
                    (i32::MIN, 3),
                    (1, i32::MAX),
                ] {
                    for stops in stop_lists {
                        let (mut fast, base, fast_seen) = settled(w, h, tracked);
                        let (mut slow, slow_base, slow_seen) = settled(w, h, tracked);
                        fast.vgrad(y0, y1, stops);
                        vgrad_reference(&mut slow, y0, y1, stops);
                        painted += usize::from(fast != base);
                        let case = format!("{w}x{h} tracked {tracked} {y0}..{y1} {stops:?}");
                        same(
                            &mut (&mut fast, fast_seen, &base),
                            &mut (&mut slow, slow_seen, &slow_base),
                            &case,
                        );
                        tested += 1;
                    }
                }
            }
        }
    }
    assert_eq!(tested, 10 * 6 * 2 * 11 * 5);
    assert!(painted > 1_000, "{painted} paints changed a canvas");
}

#[test]
fn a_tracked_canvas_notes_only_the_blocks_of_the_rows_painted() {
    let (mut c, base, seen) = settled(20, 12, true);
    c.vgrad(5, 7, &[(0, RED), (256, BLUE)]);
    // Rows 5 and 6 lie in the second row of blocks; three blocks across 20 pixels.
    assert_eq!(changed(&c, seen), vec![(1, 0), (1, 1), (1, 2)]);
    assert!(c.copy_from(&base));
    assert_eq!(c.get(3, 5), base.get(3, 5));
}

#[test]
fn an_untracked_canvas_loses_the_name_of_its_state_when_a_row_is_painted_and_not_before() {
    for (w, h, stops, painted) in [
        (4, 4, &[(0, RED)][..], true),
        (0, 4, &[(0, RED)][..], false),
        (4, 4, &[][..], false),
    ] {
        let (mut c, _, _) = settled(w, h, false);
        let name = c.stamp;
        assert_ne!(name, 0);
        c.vgrad(0, 4, stops);
        assert_eq!(c.stamp == 0, painted, "{w}x{h}");
    }
}

/// The gradient as rows were once written: each row of the canvas set by `[Rgb]::fill`.
fn vgrad_by_fill(c: &mut Canvas, y0: i32, y1: i32, stops: &[(Alpha, Rgb)]) {
    let span = (i64::from(y1) - i64::from(y0) - 1).max(1);
    let w = usize::try_from(c.w).unwrap();
    for y in y0.max(0)..y1.min(c.h) {
        let t = ((i64::from(y) - i64::from(y0)) * FULL / span).clamp(0, FULL);
        let colour = gradient_colour(stops, t).unwrap();
        let start = usize::try_from(y).unwrap() * w;
        c.px[start..start + w].fill(colour);
    }
}

#[test]
fn rows_written_by_doubling_are_those_written_by_fill_at_every_width_and_height() {
    let stops = [(30, RED), (128, GREY), (200, BLUE)];
    for w in [1, 2, 3, 4, 5, 7, 8, 15, 16, 17, 63, 64, 65, 1360] {
        for h in [1, 2, 3, 100, 800] {
            let mut fast = Canvas::new(w, h);
            let mut slow = Canvas::new(w, h);
            fast.vgrad(0, h, &stops);
            vgrad_by_fill(&mut slow, 0, h, &stops);
            assert!(fast == slow, "{w}x{h}");
            // A gradient of more than one colour was written, so the rows differ.
            assert!(h < 3 || fast.get(0, 0) != fast.get(0, h - 1), "{w}x{h}");
        }
    }
}

#[test]
fn a_doubling_fill_sets_every_pixel_of_any_length_and_none_beyond() {
    let (old, new) = (Rgb::new(1, 2, 3), Rgb::new(200, 100, 50));
    for len in 0..=70 {
        let mut buffer = vec![old; len + 2];
        fill::fill_doubling(&mut buffer[1..=len], new);
        assert!(buffer[1..=len].iter().all(|&p| p == new), "inside {len}");
        assert_eq!((buffer[0], buffer[len + 1]), (old, old), "outside {len}");
    }
}
