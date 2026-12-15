//! Tests of the write tracking: which blocks each way of writing marks, what putting a canvas
//! back from its base touches, and when a reader's memory of a canvas can no longer be used.

use ccworld_term::Rgb;

use super::*;

const RED: Rgb = Rgb::new(255, 0, 0);
const BLUE: Rgb = Rgb::new(0, 0, 255);

/// A tracked canvas of `w` x `h` pixels made equal to a black base, whose changes were taken.
fn settled(w: i32, h: i32) -> (Canvas, Canvas, Option<Seen>) {
    let mut base = Canvas::new(w, h);
    // A copy names the state of `base`.
    assert!(base.copy_from(&Canvas::new(w, h)));
    let mut c = Canvas::new(w, h);
    c.track();
    // The first copy is the whole one; the second finds `base` unchanged.
    assert!(c.copy_from(&base));
    assert!(c.copy_from(&base));
    let seen = c.take_changes();
    (c, base, seen)
}

/// A way of writing: its name, the blocks it must mark and the write.
type Case = (&'static str, Vec<(usize, usize)>, Box<dyn Fn(&mut Canvas)>);

/// The (row of cells, block) pairs `c` reports as changed to a reader that was told `seen`.
fn changed(c: &Canvas, seen: Option<Seen>) -> Option<Vec<(usize, usize)>> {
    let changes = c.changes(seen)?;
    let blocks = usize::try_from(c.width())
        .unwrap()
        .div_ceil(2 * BLOCK_CELLS);
    let rows = usize::try_from(c.height()).unwrap().div_ceil(4);
    let mut found = Vec::new();
    for row in 0..rows {
        for block in 0..blocks {
            if changes.block(row, block) {
                found.push((row, block));
            }
        }
    }
    Some(found)
}

#[test]
fn a_canvas_that_does_not_track_reports_nothing() {
    let mut c = Canvas::new(32, 8);
    assert!(c.changes(None).is_none());
    assert!(c.take_changes().is_none());
    c.set(1, 1, RED);
    assert!(c.changes(None).is_none());
}

#[test]
fn a_new_tracker_calls_every_block_changed_but_gives_no_changes_to_a_stranger() {
    let mut c = Canvas::new(32, 8);
    c.track();
    assert!(c.changes(None).is_none());
    let seen = c.take_changes();
    assert!(seen.is_some());
    let mut other = Canvas::new(32, 8);
    other.track();
    assert!(other.changes(seen).is_none());
}

#[test]
fn a_quiet_canvas_has_no_changed_block_after_its_changes_were_taken() {
    let (c, _, seen) = settled(32, 8);
    assert_eq!(changed(&c, seen), Some(vec![]));
}

#[test]
fn changed_block_columns_stop_at_the_requested_row_prefix() {
    // The 131-block stride puts row 1's blocks 60 and 61 on either side of a word boundary.
    let (mut c, _, seen) = settled(1041, 12);
    for (row, block) in [
        (0, 0),
        (0, 63),
        (0, 128),
        (0, 130),
        (1, 0),
        (1, 60),
        (1, 61),
    ] {
        c.set(8 * block, 4 * row, RED);
    }
    let changes = c.changes(seen).unwrap();
    assert_eq!(
        changes.blocks(0, 131).collect::<Vec<_>>(),
        [0, 63, 128, 130]
    );
    assert_eq!(changes.blocks(0, 130).collect::<Vec<_>>(), [0, 63, 128]);
    assert_eq!(changes.blocks(1, 131).collect::<Vec<_>>(), [0, 60, 61]);
    assert!(changes.blocks(1, 0).next().is_none());
    assert!(changes.blocks(2, 131).next().is_none());
}

#[test]
fn changes_are_given_only_to_the_reader_that_took_the_last() {
    let (mut c, _, seen) = settled(32, 8);
    let later = c.take_changes();
    assert_ne!(seen, later);
    assert!(c.changes(seen).is_none());
    assert_eq!(changed(&c, later), Some(vec![]));
}

#[test]
fn each_way_of_writing_marks_the_blocks_it_wrote() {
    // 8 pixels across a block, 4 down: blocks (row, block) of a 32 x 12 canvas are 3 x 4.
    let cases: Vec<Case> = vec![
        ("set", vec![(1, 2)], Box::new(|c| c.set(17, 5, RED))),
        (
            "set at a block's last pixel",
            vec![(0, 0)],
            Box::new(|c| c.set(7, 3, RED)),
        ),
        (
            "blend",
            vec![(2, 3)],
            Box::new(|c| c.blend(24, 8, RED, 128)),
        ),
        ("add", vec![(0, 1)], Box::new(|c| c.add(8, 0, RED, 128))),
        (
            "hline across two blocks",
            vec![(1, 0), (1, 1)],
            Box::new(|c| c.hline(5, 9, 4, RED, 256)),
        ),
        (
            "rect over two rows of blocks",
            vec![(0, 3), (1, 3)],
            Box::new(|c| c.rect((26, 2), (28, 5), RED, 256)),
        ),
        (
            "line",
            vec![(0, 0), (0, 1)],
            Box::new(|c| c.line((6, 0), (9, 0), RED, 256)),
        ),
        (
            "paste",
            vec![(2, 1)],
            Box::new(|c| c.paste(&[Some(RED)], 1, (8, 9))),
        ),
        (
            "a layer's run, clipped",
            vec![(1, 3)],
            Box::new(|c| {
                let layer = Layer::from_pixels([Some(BLUE); 6], 6);
                c.lay(&layer, (28, 6));
            }),
        ),
        (
            "a copied block",
            vec![(1, 1), (2, 1)],
            Box::new(|c| {
                let mut from = Canvas::new(32, 12);
                from.rect((0, 0), (31, 11), BLUE, 256);
                c.copy_block(&from, (10, 6), (2, 3));
            }),
        ),
        (
            "a copied cell",
            vec![(2, 2)],
            Box::new(|c| {
                let mut from = Canvas::new(32, 12);
                from.rect((0, 0), (31, 11), BLUE, 256);
                c.copy_cell(&from, 9, 2);
            }),
        ),
    ];
    for (name, want, write) in cases {
        let (mut c, _, seen) = settled(32, 12);
        write(&mut c);
        assert_eq!(changed(&c, seen), Some(want), "{name}");
    }
}

#[test]
fn a_write_outside_the_canvas_marks_nothing() {
    let (mut c, _, seen) = settled(32, 12);
    c.set(-1, 0, RED);
    c.set(0, 12, RED);
    c.hline(40, 50, 3, RED, 256);
    c.rect((40, 0), (50, 5), RED, 256);
    assert_eq!(changed(&c, seen), Some(vec![]));
}

/// Every block of a canvas of 40 x 16 pixels, in the order `changed` finds them.
fn all_of_40_by_16() -> Vec<(usize, usize)> {
    (0..4)
        .flat_map(|row| (0..5).map(move |block| (row, block)))
        .collect()
}

/// A base of 40 x 16 pixels that is named, as a canvas made by a copy is.
fn named_base() -> Canvas {
    let mut drawn = Canvas::new(40, 16);
    drawn.rect((0, 0), (39, 15), BLUE, 256);
    drawn.set(3, 3, RED);
    let mut base = Canvas::new(40, 16);
    assert!(base.copy_from(&drawn));
    base
}

#[test]
fn copying_from_the_same_base_puts_back_only_what_was_written_and_gives_the_same_pixels() {
    let base = named_base();
    let mut c = Canvas::new(40, 16);
    c.track();
    assert!(c.copy_from(&base));
    let seen = c.take_changes();
    c.set(18, 9, RED);
    c.rect((33, 0), (39, 1), RED, 256);
    assert!(c.copy_from(&base));
    assert_eq!(c, base);
    // Restored blocks are changed for the reader, the rest are not.
    assert_eq!(changed(&c, seen), Some(vec![(0, 4), (2, 2)]));
    let after = c.take_changes();
    assert_eq!(changed(&c, after), Some(vec![]));
}

#[test]
fn a_base_that_changed_is_copied_whole() {
    let mut base = named_base();
    let mut c = Canvas::new(40, 16);
    c.track();
    assert!(c.copy_from(&base));
    for change in 0..4 {
        let seen = c.take_changes();
        match change {
            0 => base.set(1, 1, RED),
            1 => base.lay(&Layer::from_pixels([Some(BLUE)], 1), (30, 12)),
            2 => base.copy_block(&Canvas::new(40, 16), (0, 0), (1, 1)),
            _ => base.copy_cell(&Canvas::new(40, 16), 1, 1),
        }
        c.set(20, 8, RED);
        assert!(c.copy_from(&base));
        assert_eq!(c, base, "change {change}");
        assert_eq!(
            changed(&c, seen),
            Some(all_of_40_by_16()),
            "change {change}"
        );
    }
}

#[test]
fn a_canvas_made_equal_to_a_base_once_is_changed_everywhere_for_a_reader_that_was_behind() {
    let base = named_base();
    let mut c = Canvas::new(40, 16);
    c.track();
    let seen = c.take_changes();
    assert!(c.copy_from(&base));
    assert_eq!(changed(&c, seen), Some(all_of_40_by_16()));
    let now = c.take_changes();
    assert_eq!(changed(&c, now), Some(vec![]));
    assert!(c.copy_from(&base));
    assert_eq!(changed(&c, now), Some(vec![]));
    assert_ne!(now, seen);
}

#[test]
fn copying_a_canvas_of_another_size_changes_nothing() {
    let (mut c, _, seen) = settled(32, 12);
    assert!(!c.copy_from(&Canvas::new(32, 8)));
    assert_eq!(changed(&c, seen), Some(vec![]));
}

#[test]
fn a_clone_holds_the_pixels_but_does_not_track_and_equality_looks_at_pixels_only() {
    let (mut c, _, _) = settled(32, 12);
    c.set(3, 3, RED);
    let copy = c.clone();
    assert_eq!(copy, c);
    assert!(copy.changes(None).is_none());
    let mut plain = Canvas::new(32, 12);
    plain.set(3, 3, RED);
    assert_eq!(plain, c);
    plain.set(4, 3, RED);
    assert_ne!(plain, c);
}

#[test]
fn a_canvas_that_is_not_a_multiple_of_a_block_covers_its_last_partial_block() {
    let (mut c, base, seen) = settled(21, 10);
    c.set(20, 9, RED);
    assert_eq!(changed(&c, seen), Some(vec![(2, 2)]));
    assert!(c.copy_from(&base));
    assert_eq!(c, base);
}

#[test]
fn a_block_is_a_row_of_cells_that_many_across() {
    assert_eq!(BLOCK_SIZE, (i32::try_from(2 * BLOCK_CELLS).unwrap(), 4));
}

#[test]
fn a_clone_before_and_after_a_write_of_a_tracked_canvas_is_not_taken_for_the_same_state() {
    let base = named_base();
    let mut a = Canvas::new(40, 16);
    a.track();
    assert!(a.copy_from(&base));
    let before = a.clone();
    a.set(18, 9, RED);
    let after = a.clone();
    let mut b = Canvas::new(40, 16);
    b.track();
    assert!(b.copy_from(&before));
    assert!(b.copy_from(&after));
    assert_eq!(b, after);
}

#[test]
fn a_tracked_canvas_as_the_source_of_a_copy_is_not_taken_for_the_same_state_after_a_write() {
    let base = named_base();
    let mut a = Canvas::new(40, 16);
    a.track();
    assert!(a.copy_from(&base));
    let mut b = Canvas::new(40, 16);
    b.track();
    assert!(b.copy_from(&a));
    a.set(18, 9, RED);
    assert!(b.copy_from(&a));
    assert_eq!(b, a);
}

#[test]
fn a_scratch_is_put_back_by_the_next_copy_and_is_no_change_for_a_reader() {
    let (mut c, base, seen) = settled(32, 16);
    c.set(3, 3, RED);
    c.scratch(|c| {
        c.set(20, 9, BLUE);
        c.vgrad(0, 15, &[]);
        c.set(30, 14, BLUE);
    });
    assert_eq!(c.get(20, 9), Some(BLUE));
    assert!(c.copy_from(&base));
    assert_eq!(c, base);
    // Only the block of the pixel written outside the scratch is changed.
    assert_eq!(changed(&c, seen), Some(vec![(0, 0)]));
}

#[test]
fn a_scratch_on_a_canvas_that_does_not_track_is_a_plain_write() {
    let mut c = Canvas::new(8, 4);
    c.scratch(|c| c.set(1, 1, RED));
    assert_eq!(c.get(1, 1), Some(RED));
    assert!(c.changes(None).is_none());
}

/// A tracked canvas of 21 x 10 pixels, all of them different, whose changes were taken.
fn shaded() -> (Canvas, Option<Seen>) {
    let mut base = Canvas::new(21, 10);
    for y in 0..10_u8 {
        for x in 0..21_u8 {
            base.set(x.into(), y.into(), Rgb::new(x * 12, y * 25, 90));
        }
    }
    let mut c = Canvas::new(21, 10);
    c.track();
    assert!(c.copy_from(&base));
    let seen = c.take_changes();
    (c, seen)
}

#[test]
fn a_rectangle_blends_and_marks_what_a_blend_of_each_of_its_pixels_does() {
    let far = (i32::MIN, i32::MAX);
    let rects = [
        ("off every side", (-3, -2), (30, 14)),
        ("off the left and top", (-3, -2), (4, 1)),
        ("off the right and bottom", (18, 8), (30, 14)),
        ("ending on a block's first pixel", (5, 2), (8, 5)),
        ("one pixel", (16, 4), (16, 4)),
        ("x the wrong way round in a block", (6, 1), (3, 3)),
        ("x the wrong way round across blocks", (12, 1), (2, 3)),
        ("y the wrong way round", (1, 5), (4, 2)),
        ("right of the canvas", (21, 0), (25, 9)),
        ("left of the canvas", (-5, 0), (-1, 9)),
        ("below the canvas", (0, 10), (20, 12)),
        ("as far as numbers go", (far.0, far.0), (far.1, far.1)),
        (
            "as far, the wrong way round",
            (far.1, far.0),
            (far.0, far.1),
        ),
    ];
    for (name, p0, p1) in rects {
        let (mut whole, seen) = shaded();
        whole.rect(p0, p1, RED, 100);
        let (mut each, seen_each) = shaded();
        for y in 0..10 {
            for x in 0..21 {
                if (p0.0..=p1.0).contains(&x) && (p0.1..=p1.1).contains(&y) {
                    each.blend(x, y, RED, 100);
                }
            }
        }
        assert_eq!(whole, each, "{name}");
        assert_eq!(changed(&whole, seen), changed(&each, seen_each), "{name}");
    }
}

#[test]
fn a_run_on_a_row_off_the_canvas_writes_and_marks_nothing() {
    let (mut c, seen) = shaded();
    let before = c.clone();
    c.hline(0, 20, -1, RED, 256);
    c.hline(0, 20, 10, RED, 256);
    assert_eq!(c, before);
    assert_eq!(changed(&c, seen), Some(vec![]));
}

#[test]
fn only_a_run_that_writes_makes_the_next_copy_from_a_base_a_whole_one() {
    let mut base = named_base();
    let mut c = Canvas::new(40, 16);
    c.track();
    assert!(c.copy_from(&base));
    let seen = c.take_changes();
    base.hline(40, 50, 3, RED, 256);
    base.hline(6, 3, 3, RED, 256);
    base.hline(0, 39, 16, RED, 256);
    assert!(c.copy_from(&base));
    assert_eq!(changed(&c, seen), Some(vec![]));
    base.hline(2, 9, 3, RED, 256);
    assert!(c.copy_from(&base));
    assert_eq!(c, base);
}
