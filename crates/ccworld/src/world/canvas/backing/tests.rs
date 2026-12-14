//! A canvas made again from runs must be the canvas made again from pixels: the same pixels
//! and the same changed blocks, after any writes, at widths that cut blocks and segments.

use ccworld_term::Rgb;

use super::super::{Canvas, Seen};
use super::Backing;

/// A repeatable stream of numbers below `n`.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: i32) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i32::try_from((self.0 >> 33) % u64::try_from(n.max(1)).unwrap()).unwrap()
    }
}

fn grey(v: i32) -> Rgb {
    let v = u8::try_from(v.rem_euclid(256)).unwrap();
    Rgb::new(v, v.wrapping_mul(3), v.wrapping_add(7))
}

/// A picture with rows of one colour, rows of long stretches and rows of short ones.
fn picture(wide: i32, high: i32, seed: i32) -> Canvas {
    let mut canvas = Canvas::new(wide, high);
    for y in 0..high {
        for x in 0..wide {
            let v = match y % 3 {
                0 => y,
                1 => x / 70 + y,
                _ => x / (1 + (x + y) % 5),
            };
            canvas.set(x, y, grey(v + seed));
        }
    }
    canvas
}

/// `picture` as a canvas whose state has a name, so that a copy of it can be put back.
fn named(picture: &Canvas) -> Canvas {
    let mut c = Canvas::new(picture.width(), picture.height());
    assert!(c.copy_from(picture));
    c
}

/// `picture` as runs.
fn backing(picture: &Canvas) -> Backing {
    let mut b = Backing::default();
    named(picture).keep_in(&mut b);
    b
}

/// A tracked canvas of the size of `picture`, black.
fn tracked(picture: &Canvas) -> Canvas {
    let mut c = Canvas::new(picture.width(), picture.height());
    c.track();
    c
}

/// The (row of cells, block) pairs `c` reports as changed to a reader that was told `seen`.
fn changed(c: &Canvas, seen: Option<Seen>) -> Vec<(usize, usize)> {
    let changes = c.changes(seen).unwrap();
    let across = usize::try_from(c.width()).unwrap().div_ceil(8);
    let down = usize::try_from(c.height()).unwrap().div_ceil(4);
    (0..down)
        .flat_map(|row| (0..across).map(move |block| (row, block)))
        .filter(|&(row, block)| changes.block(row, block))
        .collect()
}

/// Writes a few things on `canvas`, now and then all of it as a scratch.
fn scribble(canvas: &mut Canvas, dice: &mut Dice) {
    let (wide, high) = (canvas.width(), canvas.height());
    for _ in 0..dice.below(12) {
        let (x, y) = (dice.below(wide), dice.below(high));
        let colour = grey(dice.below(256));
        match dice.below(4) {
            0 => canvas.set(x, y, colour),
            1 => canvas.hline(x, x + dice.below(40), y, colour, 256),
            2 => {
                let to = (x + dice.below(20), y + dice.below(9));
                canvas.rect((x, y), to, colour, 256);
            }
            _ => canvas.blend(x, y, colour, 128),
        }
    }
    if dice.below(6) == 0 {
        canvas.scratch(|c| c.rect((0, 0), (wide - 1, high - 1), grey(1), 256));
    }
}

/// Widths that are not a multiple of a block or of a segment, rows longer than the longest
/// run, and a height that is not a multiple of a block.
const SIZES: [(i32, i32); 7] = [
    (16, 8),
    (2, 4),
    (64, 4),
    (66, 12),
    (138, 10),
    (600, 16),
    (602, 36),
];

#[test]
fn a_tracked_canvas_is_restored_as_it_is_copied_after_any_writes() {
    for (w, h) in SIZES {
        let first = picture(w, h, 0);
        let (pixels, runs) = (named(&first), backing(&first));
        let (mut copied, mut restored) = (tracked(&first), tracked(&first));
        assert!(copied.copy_from(&pixels));
        assert!(restored.restore_from(&runs));
        assert!(restored == first, "{w}x{h} whole");
        let (mut a, mut b) = (copied.take_changes(), restored.take_changes());
        let mut dice = Dice(u64::from(w.unsigned_abs()));
        for round in 0..200 {
            let mut same = Dice(dice.0);
            scribble(&mut copied, &mut dice);
            scribble(&mut restored, &mut same);
            // Some rounds are read between the write and the restore, as a scratch is.
            if round % 7 == 0 {
                (a, b) = (copied.take_changes(), restored.take_changes());
            }
            assert!(copied.copy_from(&pixels));
            assert!(restored.restore_from(&runs));
            let tag = format!("{w}x{h} round {round}");
            assert!(restored == first, "{tag}");
            assert!(restored == copied, "{tag}");
            assert_eq!(changed(&restored, b), changed(&copied, a), "{tag}");
            (a, b) = (copied.take_changes(), restored.take_changes());
        }
    }
}

#[test]
fn a_canvas_that_does_not_track_takes_the_whole_picture_each_time() {
    for (w, h) in SIZES {
        let first = picture(w, h, 3);
        let runs = backing(&first);
        let mut c = Canvas::new(w, h);
        let mut dice = Dice(9);
        for _ in 0..20 {
            scribble(&mut c, &mut dice);
            assert!(c.restore_from(&runs));
            assert!(c == first, "{w}x{h}");
        }
    }
}

#[test]
fn another_packing_is_taken_whole_even_by_a_canvas_that_matched_the_last() {
    let (one, two) = (picture(138, 12, 0), picture(138, 12, 90));
    let mut runs = backing(&one);
    let mut c = tracked(&one);
    assert!(c.restore_from(&runs));
    assert!(c.restore_from(&runs));
    named(&two).keep_in(&mut runs);
    assert!(c.restore_from(&runs));
    assert!(c == two, "the new packing");
    let other = backing(&one);
    assert!(c.restore_from(&other));
    assert!(c == one, "the other");
}

#[test]
fn the_canvas_kept_is_put_back_only_where_it_is_written_next() {
    let first = picture(64, 12, 5);
    let mut c = tracked(&first);
    c.paste(
        &first.pixels().iter().copied().map(Some).collect::<Vec<_>>(),
        64,
        (0, 0),
    );
    let seen = c.take_changes();
    let mut runs = Backing::default();
    c.keep_in(&mut runs);
    // For a reader, keeping is as a copy: every block may differ.
    assert_eq!(changed(&c, seen).len(), 8 * 3);
    let seen = c.take_changes();
    c.set(17, 5, grey(200));
    assert!(c.restore_from(&runs));
    assert!(c == first, "the block is back");
    assert_eq!(changed(&c, seen), vec![(1, 2)]);
}

#[test]
fn a_canvas_of_another_size_is_left_alone() {
    let runs = backing(&picture(16, 8, 0));
    for (w, h) in [(16, 4), (8, 8), (0, 0)] {
        let mut c = picture(w, h, 40);
        assert!(!c.restore_from(&runs));
        assert!(c == picture(w, h, 40), "{w}x{h}");
    }
    let mut c = picture(16, 8, 40);
    assert!(!c.restore_from(&Backing::default()));
    assert!(c == picture(16, 8, 40), "never packed");
}

#[test]
fn runs_are_cut_at_each_change_of_colour_and_every_64_pixels_of_a_row() {
    // Rows of 130 pixels are three segments, so two rows of one colour are six runs.
    let mut c = Canvas::new(130, 2);
    let plain = backing(&c);
    assert_eq!(plain.bytes(), 6 * 4 + 6 * 4);
    c.set(5, 0, grey(9));
    let dotted = backing(&c);
    assert_eq!(dotted.bytes(), 6 * 4 + 8 * 4);
    let mut back = Canvas::new(130, 2);
    assert!(back.restore_from(&dotted));
    assert!(back == c, "the dot comes back");
}

#[test]
fn a_run_ends_where_any_channel_differs_and_nowhere_else() {
    let run = backing(&Canvas::new(8, 1)).bytes();
    // One colour that is not black is as few runs as black.
    let mut c = Canvas::new(8, 1);
    c.hline(0, 7, 0, Rgb::new(5, 6, 7), 256);
    assert_eq!(backing(&c).bytes(), run);
    // Channels that differ by the same amount must not cancel each other out.
    for other in [(4, 7, 7), (5, 7, 6), (6, 6, 6), (4, 7, 6)] {
        let mut two = Canvas::new(8, 1);
        two.hline(0, 7, 0, Rgb::new(5, 6, 7), 256);
        two.hline(4, 7, 0, Rgb::new(other.0, other.1, other.2), 256);
        assert_eq!(backing(&two).bytes(), run + 4, "{other:?}");
        let mut back = Canvas::new(8, 1);
        assert!(back.restore_from(&backing(&two)));
        assert!(back == two, "{other:?}");
    }
}
