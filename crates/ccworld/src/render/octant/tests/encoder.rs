//! Tests of `Encoder`: a cell whose pixels did not change keeps its glyph and colours, a
//! changed one shows its pixels, and the glyph is turned to share the colours of the cell
//! re-encoded before it, so the terminal needs fewer colour changes.

use super::*;
use crate::world::rng::Rng;

/// The 8 colours cell `cell` shows on screen: a space shows only its background.
fn shown(cell: Cell) -> [Rgb; 8] {
    let Cell::Glyph { ch, style } = cell else {
        panic!("not a glyph: {cell:?}");
    };
    let ink = drawn(ch);
    std::array::from_fn(|i| {
        if ink >> i & 1 == 1 {
            style.fg
        } else {
            style.bg
        }
    })
}

/// A seeded canvas of `w` x `h` pixels drawn from a few colours, so cells are mostly two-
/// and three-coloured as in the art.
fn speckled(w: i32, h: i32, seed: u64) -> Canvas {
    let mut rng = Rng::new(seed);
    let colours = [BLACK, WHITE, AMBER, grey(90), BLUE];
    let picks: Vec<Rgb> = (0..w * h)
        .map(|_| colours[usize::try_from(rng.below(5)).unwrap()])
        .collect();
    canvas(w, h, |x, y| picks[usize::try_from(y * w + x).unwrap()])
}

/// Whether every cell of `a` shows what the same cell of `b` shows.
fn same_picture(a: &Frame, b: &Frame) -> bool {
    a.cells()
        .iter()
        .zip(b.cells())
        .all(|(x, y)| shown(*x) == shown(*y))
}

#[test]
fn an_encoder_shows_what_two_colours_gives_each_cell() {
    let c = speckled(40, 32, 7);
    let mut f = Frame::new(20, 8, glyph('.', RED, RED));
    Encoder::default().encode(&c, &mut f, 0, 0);
    for row in 0..8 {
        for col in 0..20 {
            let px: [Rgb; 8] = std::array::from_fn(|i| {
                let i = i32::try_from(i).unwrap();
                c.get(2 * i32::from(col) + i % 2, 4 * i32::from(row) + i / 2)
                    .unwrap()
            });
            let (bits, hi, lo) = two_colours(&px);
            let want: [Rgb; 8] = std::array::from_fn(|i| if bits >> i & 1 == 1 { hi } else { lo });
            assert_eq!(shown(f.get(col, row).unwrap()), want, "({col}, {row})");
        }
    }
}

#[test]
fn the_free_encode_is_a_fresh_encoder() {
    let c = speckled(40, 32, 11);
    let mut a = Frame::new(20, 8, glyph('.', RED, RED));
    let mut b = a.clone();
    encode(&c, &mut a, 0, 0);
    Encoder::default().encode(&c, &mut b, 0, 0);
    assert_eq!(a, b);
}

#[test]
fn cells_whose_pixels_did_not_change_keep_their_glyph_and_colours() {
    let before = speckled(40, 32, 3);
    let mut after = speckled(40, 32, 3);
    // Changes cell (3, 2) only.
    after.set(6, 9, RED);
    after.set(7, 10, GREEN);
    let mut enc = Encoder::default();
    let mut first = Frame::new(20, 8, glyph('.', RED, RED));
    enc.encode(&before, &mut first, 0, 0);
    let mut second = Frame::new(20, 8, glyph('.', RED, RED));
    enc.encode(&after, &mut second, 0, 0);
    let mut fresh = Frame::new(20, 8, glyph('.', RED, RED));
    Encoder::default().encode(&after, &mut fresh, 0, 0);
    assert!(same_picture(&second, &fresh));
    let changed: Vec<usize> = (0..first.cells().len())
        .filter(|&i| first.cells()[i] != second.cells()[i])
        .collect();
    assert_eq!(changed, [2 * 20 + 3]);
}

#[test]
fn a_new_size_of_canvas_starts_the_memory_again() {
    let mut enc = Encoder::default();
    let mut f = Frame::new(20, 8, glyph('.', RED, RED));
    enc.encode(&speckled(40, 32, 5), &mut f, 0, 0);
    let small = speckled(20, 16, 6);
    let mut got = Frame::new(20, 8, glyph('.', RED, RED));
    enc.encode(&small, &mut got, 0, 0);
    let mut want = Frame::new(20, 8, glyph('.', RED, RED));
    encode(&small, &mut want, 0, 0);
    assert_eq!(got, want);
}

#[test]
fn a_cell_is_turned_to_share_the_colours_of_the_cell_before() {
    // Cell 0 is white over grey. Cell 1 is grey over dark grey; turned, it shares the grey.
    let c = canvas(4, 4, |x, _| {
        [WHITE, grey(90), grey(90), grey(20)][usize::try_from(x).unwrap()]
    });
    let mut f = Frame::new(2, 1, glyph('.', RED, RED));
    encode(&c, &mut f, 0, 0);
    assert_eq!(f.get(0, 0), Some(glyph('▌', WHITE, grey(90))));
    assert_eq!(f.get(1, 0), Some(glyph('▐', grey(20), grey(90))));
    let alone = canvas(2, 4, |x, _| if x == 0 { grey(90) } else { grey(20) });
    let mut g = Frame::new(1, 1, glyph('.', RED, RED));
    encode(&alone, &mut g, 0, 0);
    assert_eq!(g.get(0, 0), Some(glyph('▌', grey(90), grey(20))));
}

#[test]
fn a_turn_is_taken_only_when_it_shares_more_colours() {
    // Cell 1 shares its dark colour with cell 0 as it is drawn; turned it would share none.
    let c = canvas(4, 4, |x, _| {
        [AMBER, BLACK, BLACK, WHITE][usize::try_from(x).unwrap()]
    });
    let mut f = Frame::new(2, 1, glyph('.', RED, RED));
    encode(&c, &mut f, 0, 0);
    assert_eq!(f.get(0, 0), Some(glyph('▌', AMBER, BLACK)));
    assert_eq!(f.get(1, 0), Some(glyph('▐', WHITE, BLACK)));
}

#[test]
fn a_tie_keeps_the_glyph_of_the_pattern() {
    // After amber on amber, amber over black shares amber both ways round.
    let c = canvas(4, 4, |x, _| {
        [AMBER, AMBER, AMBER, BLACK][usize::try_from(x).unwrap()]
    });
    let mut f = Frame::new(2, 1, glyph('.', RED, RED));
    encode(&c, &mut f, 0, 0);
    assert_eq!(f.get(1, 0), Some(glyph('▌', AMBER, BLACK)));
}

#[test]
fn a_changed_cell_whose_drawing_is_the_same_is_left_as_it_was() {
    // Cell 1 is drawn turned after cell 0. Its dark pixels then change but keep their mean,
    // so it is left turned although, with cell 0 unchanged, it would now be drawn as it is.
    let column = [WHITE, grey(90), grey(90), grey(20)];
    let a = canvas(4, 4, |x, _| column[usize::try_from(x).unwrap()]);
    let b = canvas(4, 4, |x, y| match (x, y) {
        (3, 0) => grey(19),
        (3, 1) => grey(21),
        _ => column[usize::try_from(x).unwrap()],
    });
    let mut enc = Encoder::default();
    let mut first = Frame::new(2, 1, glyph('.', RED, RED));
    enc.encode(&a, &mut first, 0, 0);
    let mut second = Frame::new(2, 1, glyph('.', RED, RED));
    enc.encode(&b, &mut second, 0, 0);
    assert_eq!(second.get(1, 0), Some(glyph('▐', grey(20), grey(90))));
    assert_eq!(second, first);
}

#[test]
fn a_cell_of_one_colour_is_a_space_in_the_foreground_before_it() {
    let c = canvas(6, 4, |x, _| match x {
        0 => AMBER,
        1 => BLUE,
        _ => grey(90),
    });
    let mut f = Frame::new(3, 1, glyph('.', RED, RED));
    encode(&c, &mut f, 0, 0);
    assert_eq!(f.get(0, 0), Some(glyph('▌', AMBER, BLUE)));
    assert_eq!(f.get(1, 0), Some(glyph(' ', AMBER, grey(90))));
    assert_eq!(f.get(2, 0), Some(glyph(' ', AMBER, grey(90))));
}

#[test]
fn the_first_cell_of_one_colour_is_that_colour_on_itself() {
    let c = canvas(2, 4, |_, _| AMBER);
    let mut f = Frame::new(1, 1, glyph('.', RED, RED));
    encode(&c, &mut f, 0, 0);
    assert_eq!(f.get(0, 0), Some(glyph(' ', AMBER, AMBER)));
}

#[test]
fn a_rarely_drawn_block_is_never_turned_back_to_its_own_glyph() {
    // One white pixel: only its complement's glyph, the colours exchanged, can draw it.
    let c = canvas(4, 4, |x, y| match (x, y) {
        (0, _) | (2, 0) => WHITE,
        _ => BLACK,
    });
    let mut f = Frame::new(2, 1, glyph('.', RED, RED));
    encode(&c, &mut f, 0, 0);
    assert_eq!(f.get(1, 0), Some(glyph(octant_char(0xFE).0, BLACK, WHITE)));
}

/// Encodes a 2 x 4 canvas of the left half `a`, right half `b`, then the same with `a2`, `b2`,
/// and gives the cell the second time.
fn recoloured(first: (Rgb, Rgb), second: (Rgb, Rgb)) -> Cell {
    let half = |(a, b): (Rgb, Rgb)| canvas(2, 4, move |x, _| if x == 0 { a } else { b });
    let mut enc = Encoder::default();
    let mut f = Frame::new(1, 1, glyph('.', RED, RED));
    enc.encode(&half(first), &mut f, 0, 0);
    enc.encode(&half(second), &mut f, 0, 0);
    f.get(0, 0).unwrap()
}

#[test]
fn a_shimmer_of_two_in_a_channel_leaves_the_cell_as_it_was() {
    let (a, b) = (Rgb::new(100, 100, 100), Rgb::new(10, 10, 10));
    for (dr, dg, db) in [(2, 0, 0), (0, 2, 0), (0, 0, 2)] {
        let (da, db_) = (Rgb::new(100 + dr, 100 + dg, 100 + db), Rgb::new(10, 10, 10));
        assert_eq!(recoloured((a, b), (da, db_)), glyph('▌', a, b));
        let (da, db_) = (Rgb::new(100, 100, 100), Rgb::new(10 + dr, 10 + dg, 10 + db));
        assert_eq!(recoloured((a, b), (da, db_)), glyph('▌', a, b));
        let (da, db_) = (Rgb::new(100 - dr, 100 - dg, 100 - db), Rgb::new(10, 10, 10));
        assert_eq!(recoloured((a, b), (da, db_)), glyph('▌', a, b));
    }
}

#[test]
fn a_change_of_three_in_a_channel_is_drawn() {
    let (a, b) = (Rgb::new(100, 100, 100), Rgb::new(10, 10, 10));
    for (dr, dg, db) in [(3, 0, 0), (0, 3, 0), (0, 0, 3)] {
        let moved = Rgb::new(100 + dr, 100 + dg, 100 + db);
        assert_eq!(recoloured((a, b), (moved, b)), glyph('▌', moved, b));
        let moved = Rgb::new(10 + dr, 10 + dg, 10 + db);
        assert_eq!(recoloured((a, b), (a, moved)), glyph('▌', a, moved));
    }
}

#[test]
fn a_cell_is_redrawn_when_any_one_channel_of_any_one_pixel_changes() {
    let black = canvas(2, 4, |_, _| BLACK);
    for pixel in 0..8 {
        for channel in 0..3 {
            let mut after = black.clone();
            let mut p = [0u8; 3];
            p[channel] = 200;
            after.set(pixel % 2, pixel / 2, Rgb::new(p[0], p[1], p[2]));
            let mut enc = Encoder::default();
            let mut f = Frame::new(1, 1, glyph('.', RED, RED));
            enc.encode(&black, &mut f, 0, 0);
            enc.encode(&after, &mut f, 0, 0);
            let mut fresh = Frame::new(1, 1, glyph('.', RED, RED));
            encode(&after, &mut fresh, 0, 0);
            assert!(
                same_picture(&f, &fresh),
                "pixel {pixel} channel {channel} left a stale cell"
            );
        }
    }
}
