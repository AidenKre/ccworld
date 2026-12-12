//! Tests of `Encoder::encode_cells`: working out only the cells named gives exactly what
//! encoding the whole canvas gives, glyph and colours, however often it is repeated.

use super::*;
use crate::world::rng::Rng;

/// A canvas of `w` x `h` pixels of a few colours drawn from `seed`.
fn speckled(w: i32, h: i32, seed: u64) -> Canvas {
    let mut rng = Rng::new(seed);
    let colours = [BLACK, WHITE, AMBER, BLUE, RED, GREEN];
    let picks: Vec<Rgb> = (0..w * h)
        .map(|_| colours[usize::try_from(rng.below(6)).unwrap()])
        .collect();
    canvas(w, h, |x, y| picks[usize::try_from(y * w + x).unwrap()])
}

/// Sets a few pixels of `canvas` from `seed` and returns the cells they are in, in
/// row-major order without repeats.
fn disturb(canvas: &mut Canvas, seed: u64, n: u64) -> Vec<(u16, u16)> {
    let mut rng = Rng::new(seed);
    let mut cells = BTreeSet::new();
    for _ in 0..n {
        let x = i32::try_from(rng.below(u32::try_from(canvas.width()).unwrap())).unwrap();
        let y = i32::try_from(rng.below(u32::try_from(canvas.height()).unwrap())).unwrap();
        let c = [WHITE, AMBER, BLUE, RED, BLACK][usize::try_from(rng.below(5)).unwrap()];
        canvas.set(x, y, c);
        cells.insert((u16::try_from(y / 4).unwrap(), u16::try_from(x / 2).unwrap()));
    }
    cells.into_iter().map(|(row, col)| (col, row)).collect()
}

#[test]
fn the_cells_named_come_out_as_a_whole_encode_has_them_over_many_frames() {
    let (w, h) = (30, 20);
    let mut canvas = speckled(w, h, 11);
    let (mut whole, mut parts) = (Encoder::default(), Encoder::default());
    let (mut a, mut b) = (
        Frame::new(15, 5, glyph(' ', BLACK, BLACK)),
        Frame::new(15, 5, glyph(' ', BLACK, BLACK)),
    );
    whole.encode(&canvas, &mut a, 0, 0);
    parts.encode(&canvas, &mut b, 0, 0);
    assert_eq!(a, b);
    for frame in 0..60 {
        let cells = disturb(&mut canvas, 100 + frame, 1 + frame % 9 * 4);
        whole.encode(&canvas, &mut a, 0, 0);
        assert!(
            parts.encode_cells(&canvas, &cells, |col, row, (ch, fg, bg)| {
                let style = Style {
                    fg,
                    bg,
                    bold: false,
                };
                b.set(col, row, Cell::Glyph { ch, style });
            })
        );
        assert_eq!(a, b, "frame {frame}");
    }
}

#[test]
fn a_canvas_of_another_size_than_the_memory_is_refused_and_nothing_is_put() {
    let mut encoder = Encoder::default();
    let mut frame = Frame::new(15, 5, glyph(' ', BLACK, BLACK));
    encoder.encode(&speckled(30, 20, 1), &mut frame, 0, 0);
    let mut put = 0;
    let other = speckled(32, 20, 1);
    assert!(!encoder.encode_cells(&other, &[(0, 0)], |_, _, _| put += 1));
    assert_eq!(put, 0);
    let fresh = Encoder::default();
    let mut fresh = fresh;
    assert!(!fresh.encode_cells(&other, &[(0, 0)], |_, _, _| put += 1));
    assert_eq!(put, 0);
}

#[test]
fn a_cell_past_the_canvas_is_left_out() {
    let mut canvas = speckled(30, 20, 5);
    let mut encoder = Encoder::default();
    let mut frame = Frame::new(15, 5, glyph(' ', BLACK, BLACK));
    encoder.encode(&canvas, &mut frame, 0, 0);
    canvas.set(0, 0, WHITE);
    let mut put = Vec::new();
    assert!(
        encoder.encode_cells(&canvas, &[(0, 0), (15, 0), (0, 5)], |c, r, _| put
            .push((c, r)))
    );
    assert_eq!(put, [(0, 0)]);
}
