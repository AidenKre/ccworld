//! Tests that encoding a tracked canvas gives, frame after frame, the cells that encoding all
//! of it does: painted over a base, copied back from it, resized, swapped and patched.

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::super::Encoder;
use crate::world::canvas::Canvas;
use crate::world::layer::Layer;

const BLANK: Cell = Cell::Glyph {
    ch: '.',
    style: Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(3, 2, 1),
        bold: false,
    },
};

/// `v` as the bound of a draw.
fn below(v: i32) -> u32 {
    u32::try_from(v).unwrap()
}

/// A small deterministic generator, so that every run draws the same frames.
struct Rng(u64);

impl Rng {
    fn next(&mut self, below: u32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i32::try_from(self.0 % u64::from(below)).unwrap()
    }

    fn colour(&mut self) -> Rgb {
        // Few channel values, so that cells of one, two and more colours all come up.
        let v = |r: &mut Rng| u8::try_from(r.next(4) * 80).unwrap();
        Rgb::new(v(self), v(self), v(self))
    }
}

/// A base of bands and speckles.
fn base(rng: &mut Rng, w: i32, h: i32) -> Canvas {
    let mut c = Canvas::new(w, h);
    for y in 0..h {
        c.hline(
            0,
            w - 1,
            y,
            Rgb::new(u8::try_from(y % 5 * 30).unwrap(), 20, 60),
            256,
        );
    }
    for _ in 0..w * h / 6 {
        c.set(rng.next(below(w)), rng.next(below(h)), rng.colour());
    }
    c
}

/// Paints a few things of every kind over `c`, anywhere, partly off the canvas.
fn paint(rng: &mut Rng, canvas: &mut Canvas, other: &Canvas) {
    let (wide, high) = (canvas.width(), canvas.height());
    let (x, y) = (rng.next(below(wide) + 8) - 4, rng.next(below(high) + 8) - 4);
    for kind in 0..=rng.next(5) {
        let colour = rng.colour();
        match (kind + rng.next(9)) % 9 {
            0 => canvas.set(x, y, colour),
            1 => canvas.blend(x, y, colour, 100),
            2 => canvas.hline(x, x + rng.next(30), y, colour, 200),
            3 => canvas.rect((x, y), (x + rng.next(12), y + rng.next(9)), colour, 256),
            4 => canvas.line(
                (x, y),
                (rng.next(below(wide)), rng.next(below(high))),
                colour,
                256,
            ),
            5 => canvas.glow((x, y), colour, 1 + rng.next(9), 200),
            6 => canvas.lay(
                &Layer::from_pixels((0..12).map(|i| (i % 3 != 0).then_some(colour)), 4),
                (x, y),
            ),
            7 => canvas.copy_block(other, (x, y), (1 + rng.next(10), 1 + rng.next(8))),
            _ => canvas.copy_cell(
                other,
                usize::try_from(x.max(0)).unwrap() / 2,
                usize::try_from(y.max(0)).unwrap() / 4,
            ),
        }
    }
}

/// Every cell of `f`, to compare two frames.
fn cells(f: &Frame) -> Vec<Option<Cell>> {
    (0..f.rows())
        .flat_map(|r| (0..f.cols()).map(move |c| f.get(c, r)))
        .collect()
}

/// Runs `frames` frames of a canvas of `w` x `h` pixels that is copied from its base, painted
/// and encoded, once with `encode_tracked` and once with `encode`, which must agree on each.
fn run(
    seed: u64,
    (w, h): (i32, i32),
    frames: u32,
    each: impl Fn(u32, &mut Rng, &mut Canvas, &mut Canvas),
) {
    let mut rng = Rng(seed);
    let mut base_canvas = base(&mut rng, w, h);
    let other = base(&mut rng, w, h);
    let mut tracked = Canvas::new(w, h);
    tracked.track();
    let mut plain = Canvas::new(w, h);
    let (mut fast, mut full) = (Encoder::default(), Encoder::default());
    let (cols, rows) = (u16::try_from(w / 2).unwrap(), u16::try_from(h / 4).unwrap());
    for frame in 0..frames {
        each(frame, &mut rng, &mut base_canvas, &mut tracked);
        assert!(tracked.copy_from(&base_canvas));
        assert!(plain.copy_from(&base_canvas));
        let mut a = Frame::new(cols, rows, BLANK);
        let mut b = Frame::new(cols, rows, BLANK);
        let mut painter = Rng(seed ^ u64::from(frame) << 20 | 1);
        let mut twin = Rng(seed ^ u64::from(frame) << 20 | 1);
        paint(&mut painter, &mut tracked, &other);
        paint(&mut twin, &mut plain, &other);
        assert_eq!(tracked, plain, "frame {frame}");
        fast.encode_tracked(&mut tracked, &mut a, 0, 0);
        full.encode(&plain, &mut b, 0, 0);
        assert_eq!(cells(&a), cells(&b), "frame {frame}");
    }
}

#[test]
fn a_tracked_canvas_encodes_as_all_of_it_does_over_many_frames() {
    for (seed, size) in [(7, (64, 24)), (99, (200, 80)), (5, (46, 16)), (3, (34, 12))] {
        run(seed, size, 40, |_, _, _, _| {});
    }
}

#[test]
fn a_base_that_changes_now_and_then_is_followed() {
    run(11, (120, 40), 60, |frame, rng, base_canvas, _| {
        match frame % 9 {
            4 => base_canvas.set(rng.next(120), rng.next(40), Rgb::new(250, 0, 0)),
            7 => base_canvas.lay(
                &Layer::from_pixels([Some(Rgb::new(9, 99, 199)); 20], 5),
                (30, 10),
            ),
            _ => {}
        }
    });
}

#[test]
fn a_new_canvas_of_the_same_size_is_encoded_whole() {
    let (w, h) = (80, 32);
    let mut rng = Rng(21);
    let (mut fast, mut full) = (Encoder::default(), Encoder::default());
    for round in 0..4 {
        let mut tracked = base(&mut rng, w, h);
        tracked.track();
        let mut a = Frame::new(40, 8, BLANK);
        let mut b = Frame::new(40, 8, BLANK);
        let plain = tracked.clone();
        fast.encode_tracked(&mut tracked, &mut a, 0, 0);
        full.encode(&plain, &mut b, 0, 0);
        assert_eq!(cells(&a), cells(&b), "round {round}");
    }
}

#[test]
fn an_encoder_that_missed_a_frame_of_the_canvas_encodes_whole() {
    let (w, h) = (80, 32);
    let mut rng = Rng(8);
    let mut tracked = base(&mut rng, w, h);
    tracked.track();
    let mut plain = tracked.clone();
    let (mut fast, mut full) = (Encoder::default(), Encoder::default());
    for round in 0..6 {
        paint(&mut rng, &mut tracked, &Canvas::new(w, h));
        plain.copy_from(&tracked);
        let (mut a, mut b) = (Frame::new(40, 8, BLANK), Frame::new(40, 8, BLANK));
        if round % 2 == 1 {
            // Another reader takes the changes: this encoder must not trust what it holds.
            let mut stranger = Encoder::default();
            stranger.encode_tracked(&mut tracked, &mut Frame::new(40, 8, BLANK), 0, 0);
        }
        fast.encode_tracked(&mut tracked, &mut a, 0, 0);
        full.encode(&plain, &mut b, 0, 0);
        assert_eq!(cells(&a), cells(&b), "round {round}");
    }
}

#[test]
fn a_frame_short_of_the_canvas_is_encoded_as_encode_does_and_the_next_whole_one_follows() {
    let (w, h) = (80, 32);
    let mut rng = Rng(4);
    let mut tracked = base(&mut rng, w, h);
    tracked.track();
    let (mut fast, mut full) = (Encoder::default(), Encoder::default());
    let sizes = [(40, 8), (30, 8), (40, 6), (40, 8), (40, 8)];
    for (round, (cols, rows)) in sizes.into_iter().enumerate() {
        paint(&mut rng, &mut tracked, &Canvas::new(w, h));
        let plain = tracked.clone();
        let (mut a, mut b) = (Frame::new(cols, rows, BLANK), Frame::new(cols, rows, BLANK));
        fast.encode_tracked(&mut tracked, &mut a, 0, 0);
        full.encode(&plain, &mut b, 0, 0);
        assert_eq!(cells(&a), cells(&b), "round {round}");
    }
}

#[test]
fn cells_patched_between_frames_are_followed() {
    let (w, h) = (96, 32);
    let mut rng = Rng(13);
    let base_canvas = base(&mut rng, w, h);
    let other = base(&mut rng, w, h);
    let mut tracked = Canvas::new(w, h);
    tracked.track();
    let mut plain = Canvas::new(w, h);
    let (mut fast, mut full) = (Encoder::default(), Encoder::default());
    for round in 0..12 {
        tracked.copy_from(&base_canvas);
        plain.copy_from(&base_canvas);
        let (mut a, mut b) = (Frame::new(48, 8, BLANK), Frame::new(48, 8, BLANK));
        let seed = u64::try_from(rng.next(1_000_000)).unwrap() + 1;
        paint(&mut Rng(seed), &mut tracked, &other);
        paint(&mut Rng(seed), &mut plain, &other);
        fast.encode_tracked(&mut tracked, &mut a, 0, 0);
        full.encode(&plain, &mut b, 0, 0);
        // A snow frame: a few cells are drawn again, on both canvases and in both memories.
        let hit: Vec<(u16, u16)> = vec![(1, 0), (2, 3), (3, 3), (40, 7), (47, 2)];
        for &(col, row) in &hit {
            tracked.copy_cell(&other, usize::from(col), usize::from(row));
            plain.copy_cell(&other, usize::from(col), usize::from(row));
        }
        let mut put_fast = Vec::new();
        let mut put_full = Vec::new();
        assert!(fast.encode_cells(&tracked, &hit, |c, r, d| put_fast.push((c, r, d))));
        assert!(full.encode_cells(&plain, &hit, |c, r, d| put_full.push((c, r, d))));
        assert_eq!(put_fast, put_full, "round {round}");
    }
}
