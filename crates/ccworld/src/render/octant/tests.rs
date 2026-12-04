//! Tests of the octant encoder: the glyph table against the shapes the glyphs draw, the colour
//! split, the cell grid at the frame's edges, and label text at scale 1 and 2.

use std::collections::BTreeSet;

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::*;
use crate::world::canvas::Canvas;

mod control;
mod encoder;
mod split;

const BLACK: Rgb = Rgb::new(0, 0, 0);
const WHITE: Rgb = Rgb::new(255, 255, 255);
const RED: Rgb = Rgb::new(255, 0, 0);
const GREEN: Rgb = Rgb::new(0, 255, 0);
const BLUE: Rgb = Rgb::new(0, 0, 255);
const AMBER: Rgb = Rgb::new(255, 196, 92);

/// The block characters older than Unicode 16 and the pixels each draws, read from its shape:
/// pixel i of a 2 x 4 cell is bit i, left to right then top to bottom.
const CLASSIC: [(char, u8); 18] = [
    (' ', 0b0000_0000),
    ('█', 0b1111_1111),
    ('▀', 0b0000_1111),
    ('▄', 0b1111_0000),
    ('▌', 0b0101_0101),
    ('▐', 0b1010_1010),
    ('▘', 0b0000_0101),
    ('▝', 0b0000_1010),
    ('▖', 0b0101_0000),
    ('▗', 0b1010_0000),
    ('▚', 0b1010_0101),
    ('▞', 0b0101_1010),
    ('▛', 0b0101_1111),
    ('▜', 0b1010_1111),
    ('▙', 0b1111_0101),
    ('▟', 0b1111_1010),
    ('▂', 0b1100_0000),
    ('▆', 0b1111_1100),
];

/// Patterns Unicode 16 left out of the octant block because an older character already drew
/// them: the 18 above plus the one- and three-quarter blocks drawn by few fonts.
const OUTSIDE_THE_BLOCK: [u8; 8] = [
    0b0000_0001,
    0b0000_0010,
    0b0000_0011,
    0b0001_0100,
    0b0010_1000,
    0b0011_1111,
    0b0100_0000,
    0b1000_0000,
];

/// The pixels `ch` draws in its foreground: the classic shapes by hand, and for the octant
/// block the Unicode 16 rule that its code points follow the remaining patterns in order.
fn drawn(ch: char) -> u8 {
    if let Some(&(_, bits)) = CLASSIC.iter().find(|(c, _)| *c == ch) {
        return bits;
    }
    let n = usize::try_from(u32::from(ch) - 0x1CD00).unwrap();
    (0..=255u8)
        .filter(|p| !OUTSIDE_THE_BLOCK.contains(p) && !CLASSIC.iter().any(|(_, b)| b == p))
        .nth(n)
        .unwrap()
}

fn style(fg: Rgb, bg: Rgb) -> Style {
    Style {
        fg,
        bg,
        bold: false,
    }
}

fn glyph(ch: char, fg: Rgb, bg: Rgb) -> Cell {
    Cell::Glyph {
        ch,
        style: style(fg, bg),
    }
}

/// A canvas of `w` x `h` pixels, each `paint(x, y)`.
fn canvas(w: i32, h: i32, paint: impl Fn(i32, i32) -> Rgb) -> Canvas {
    let mut c = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            c.set(x, y, paint(x, y));
        }
    }
    c
}

fn grey(v: u8) -> Rgb {
    Rgb::new(v, v, v)
}

#[test]
fn every_pattern_has_its_own_glyph_and_swap() {
    let all: BTreeSet<(char, bool)> = (0..=255u8).map(octant_char).collect();
    assert_eq!(all.len(), 256);
    let block: BTreeSet<char> = all
        .iter()
        .map(|(c, _)| *c)
        .filter(|c| ('\u{1CD00}'..='\u{1CDE5}').contains(c))
        .collect();
    assert_eq!(block.len(), 230);
    let classic: BTreeSet<char> = CLASSIC.iter().map(|(c, _)| *c).collect();
    for (c, _) in &all {
        assert!(block.contains(c) || classic.contains(c), "{c:?}");
    }
}

#[test]
fn the_table_ends_and_the_upper_half_are_the_classic_blocks() {
    assert_eq!(octant_char(0), (' ', false));
    assert_eq!(octant_char(255), ('█', false));
    assert_eq!(octant_char(0b0000_1111), ('▀', false));
    assert_eq!(octant_char(0b1111_0000), ('▄', false));
    assert_eq!(octant_char(0b0000_0100), ('\u{1CD00}', false));
    assert_eq!(octant_char(0b1111_1110), ('\u{1CDE5}', false));
}

#[test]
fn the_rarely_drawn_blocks_are_their_complement_swapped() {
    for p in OUTSIDE_THE_BLOCK {
        let (ch, swap) = octant_char(p);
        assert!(swap, "{p:#010b}");
        assert_eq!(ch, octant_char(!p).0, "{p:#010b}");
    }
    assert_eq!(octant_char(0b0011_1111), ('▂', true));
    assert_eq!(octant_char(0b0000_0011), ('▆', true));
}

#[test]
fn every_glyph_after_its_swap_draws_its_pattern() {
    for p in 0..=255u8 {
        let (ch, swap) = octant_char(p);
        let fg_pixels = if swap { !drawn(ch) } else { drawn(ch) };
        assert_eq!(fg_pixels, p, "{p:#010b} -> {ch:?}");
    }
}

#[test]
fn a_cell_of_one_colour_is_pattern_zero() {
    assert_eq!(two_colours(&[AMBER; 8]), (0, AMBER, AMBER));
    assert_eq!(two_colours(&[BLACK; 8]), (0, BLACK, BLACK));
}

#[test]
fn white_over_black_is_the_upper_half_in_white() {
    let px = [WHITE, WHITE, WHITE, WHITE, BLACK, BLACK, BLACK, BLACK];
    assert_eq!(two_colours(&px), (0b0000_1111, WHITE, BLACK));
    let px = [BLACK, BLACK, BLACK, BLACK, WHITE, WHITE, WHITE, WHITE];
    assert_eq!(two_colours(&px), (0b1111_0000, WHITE, BLACK));
}

#[test]
fn the_colour_farthest_from_the_darkest_is_the_foreground() {
    let px = [BLUE, RED, BLUE, RED, BLUE, RED, BLUE, RED];
    assert_eq!(two_colours(&px), (0b1010_1010, RED, BLUE));
    let px = [GREEN, RED, GREEN, RED, GREEN, RED, GREEN, RED];
    assert_eq!(two_colours(&px), (0b0101_0101, GREEN, RED));
    let px = [BLUE, GREEN, BLUE, BLUE, BLUE, BLUE, BLUE, BLUE];
    assert_eq!(two_colours(&px), (0b0000_0010, GREEN, BLUE));
    let mut px = [Rgb::new(100, 100, 100); 8];
    (px[0], px[1]) = (BLACK, BLUE);
    assert_eq!(two_colours(&px), (0b0000_0010, BLUE, Rgb::new(86, 86, 86)));
}

#[test]
fn two_colours_of_equal_brightness_still_split() {
    // Both weigh 3876 in brightness.
    let (a, b) = (Rgb::new(11, 1, 0), Rgb::new(0, 0, 34));
    let px = [a, b, a, b, a, b, a, b];
    let (pattern, fg, bg) = two_colours(&px);
    assert_eq!((fg, bg), (b, a));
    assert_eq!(pattern, 0b1010_1010);
}

#[test]
fn a_three_colour_cell_splits_into_two_rounded_means() {
    let (k, w, g) = (BLACK, WHITE, grey(200));
    let px = [k, w, g, k, k, g, w, k];
    // White and grey 200 average to 227.5, rounded up.
    assert_eq!(two_colours(&px), (0b0110_0110, grey(228), BLACK));
}

#[test]
fn a_pixel_moves_group_when_the_means_shift() {
    let (a, b, w) = (grey(100), grey(135), WHITE);
    let px = [grey(3), a, a, a, b, w, w, w];
    // 135 first joins white (120 away, against 132), then the dark mean of 76 is closer;
    // the dark group ends at 438 / 5 = 87.6.
    assert_eq!(two_colours(&px), (0b1110_0000, WHITE, grey(88)));
}

#[test]
fn colour_distance_adds_all_three_channels() {
    let (a, b, c) = (
        Rgb::new(200, 100, 200),
        Rgb::new(0, 100, 100),
        Rgb::new(100, 200, 0),
    );
    let px = [a, b, c, a, a, c, b, a];
    // Seeded by b (darkest) and a (farthest from b by the sum of squares), c joins b; a
    // distance that multiplied two channels would put c with a instead.
    assert_eq!(two_colours(&px), (0b1001_1001, a, Rgb::new(50, 150, 50)));
}

#[test]
fn a_pixel_halfway_between_the_groups_stays_dark() {
    let (k, m, w) = (BLACK, grey(127), grey(254));
    let px = [k, m, w, w, k, k, w, w];
    // 127 is as far from 0 as from 254, so it joins the dark group: (127 + 2) / 4 = 32.
    assert_eq!(two_colours(&px), (0b1100_1100, w, grey(32)));
}

#[test]
fn means_round_each_channel_on_its_own() {
    let (a, b) = (Rgb::new(10, 20, 31), Rgb::new(11, 21, 30));
    let px = [a, b, a, b, BLACK, BLACK, BLACK, BLACK];
    // Halves: 10.5 -> 11, 20.5 -> 21, 30.5 -> 31.
    assert_eq!(two_colours(&px), (0b0000_1111, Rgb::new(11, 21, 31), BLACK));
    let c = Rgb::new(1, 1, 1);
    let px = [WHITE, c, c, c, c, c, BLACK, BLACK];
    // The dark group sums to 5 over 7 pixels: 1 when rounded, 0 when cut.
    assert_eq!(two_colours(&px).2, c);
}

#[test]
fn encode_places_one_cell_per_two_by_four_pixels() {
    let c = canvas(4, 8, |x, y| match (x / 2, y / 4) {
        (0, 0) => AMBER,
        (1, 0) => [WHITE, BLACK][usize::from(y > 1)],
        (0, 1) => [WHITE, BLACK][usize::try_from(x).unwrap()],
        _ => [BLACK, WHITE][usize::from(x == 2 && y == 4)],
    });
    let dot = glyph('.', RED, RED);
    let mut f = Frame::new(4, 4, dot);
    encode(&c, &mut f, 1, 2);
    assert_eq!(f.get(1, 2), Some(glyph(' ', AMBER, AMBER)));
    assert_eq!(f.get(2, 2), Some(glyph('▀', WHITE, BLACK)));
    assert_eq!(f.get(1, 3), Some(glyph('▌', WHITE, BLACK)));
    assert_eq!(f.get(2, 3), Some(glyph(octant_char(0xFE).0, BLACK, WHITE)));
    let untouched = [
        (0, 0),
        (3, 0),
        (0, 2),
        (3, 2),
        (0, 3),
        (3, 3),
        (1, 1),
        (2, 1),
    ];
    for (col, row) in untouched {
        assert_eq!(f.get(col, row), Some(dot), "({col}, {row})");
    }
}

#[test]
fn encode_drops_pixels_short_of_a_whole_cell() {
    let c = canvas(5, 9, |x, y| if x == 4 || y == 8 { WHITE } else { AMBER });
    let mut f = Frame::new(3, 3, glyph('.', RED, RED));
    encode(&c, &mut f, 0, 0);
    for (col, row) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        assert_eq!(f.get(col, row), Some(glyph(' ', AMBER, AMBER)));
    }
    assert_eq!(f.get(2, 0), Some(glyph('.', RED, RED)));
    assert_eq!(f.get(0, 2), Some(glyph('.', RED, RED)));
}

#[test]
fn encode_skips_cells_past_the_frame_edge() {
    let c = canvas(4, 8, |_, _| AMBER);
    let dot = glyph('.', RED, RED);
    let mut f = Frame::new(4, 3, dot);
    encode(&c, &mut f, 3, 2);
    assert_eq!(f.get(3, 2), Some(glyph(' ', AMBER, AMBER)));
    assert_eq!(f.cells().iter().filter(|c| **c == dot).count(), 11);
    let before = f.clone();
    encode(&c, &mut f, u16::MAX, u16::MAX);
    encode(&c, &mut f, 4, 0);
    encode(&c, &mut f, 0, 3);
    assert_eq!(f, before);
}

#[test]
fn text_backing_is_the_rounded_mean_halved() {
    let c = canvas(4, 8, |x, y| {
        if x < 2 && y < 4 {
            Rgb::new(100 + u8::try_from(x + 2 * y).unwrap(), 20, 1)
        } else {
            WHITE
        }
    });
    // Red sums to 828 over 8 pixels: 51.75 rounds to 52. Blue: 8 / 16 = 0.5 rounds up.
    assert_eq!(text_backing(&c, 0, 0, 1), Rgb::new(52, 10, 1));
    assert_eq!(text_backing(&c, 1, 1, 1), Rgb::new(128, 128, 128));
    let c = canvas(4, 8, |x, _| grey(u8::from(x == 0)));
    // 8 of 32 pixels are 1: 8 / 64 rounds down.
    assert_eq!(text_backing(&c, 0, 0, 2), BLACK);
}

#[test]
fn text_backing_at_scale_two_averages_a_four_by_eight_box() {
    let c = canvas(
        8,
        16,
        |x, y| if x >= 4 && y >= 8 { grey(90) } else { WHITE },
    );
    assert_eq!(text_backing(&c, 1, 1, 2), grey(45));
    assert_eq!(text_backing(&c, 0, 0, 2), grey(128));
    // At scale 1 the same cell numbers name the box at (2, 4).
    assert_eq!(text_backing(&c, 1, 1, 1), grey(128));
    assert_eq!(text_backing(&c, 3, 3, 1), grey(45));
}

#[test]
fn text_backing_counts_only_pixels_on_the_canvas() {
    let c = canvas(3, 6, |x, _| if x == 2 { grey(200) } else { WHITE });
    assert_eq!(text_backing(&c, 1, 0, 1), grey(100));
    assert_eq!(text_backing(&c, 2, 0, 1), BLACK);
    assert_eq!(text_backing(&c, u16::MAX, u16::MAX, u16::MAX), BLACK);
    assert_eq!(text_backing(&c, 0, 0, 0), text_backing(&c, 0, 0, 1));
}

#[test]
fn text_at_scale_one_is_a_glyph_on_the_darkened_picture() {
    let c = canvas(8, 8, |x, _| if x < 4 { grey(100) } else { grey(60) });
    let mut f = Frame::new(6, 4, glyph('.', RED, RED));
    let t = TextCell {
        col: 2,
        row: 1,
        ch: 'a',
        fg: AMBER,
        bold: true,
    };
    overlay_text(&mut f, &c, &[t], 1, 1, 1);
    let want = Style {
        fg: AMBER,
        bg: grey(30),
        bold: true,
    };
    assert_eq!(
        f.get(3, 2),
        Some(Cell::Glyph {
            ch: 'a',
            style: want
        })
    );
    assert_eq!(
        f.cells()
            .iter()
            .filter(|c| **c == glyph('.', RED, RED))
            .count(),
        23
    );
}

#[test]
fn text_at_scale_zero_is_drawn_at_scale_one() {
    let c = canvas(4, 4, |_, _| grey(80));
    let mut f = Frame::new(2, 1, glyph('.', RED, RED));
    let t = TextCell {
        col: 1,
        row: 0,
        ch: 'z',
        fg: WHITE,
        bold: false,
    };
    overlay_text(&mut f, &c, &[t], 0, 0, 0);
    assert_eq!(f.get(1, 0), Some(glyph('z', WHITE, grey(40))));
}

#[test]
fn text_at_scale_two_is_one_scaled_char_covering_its_block() {
    let c = canvas(
        8,
        16,
        |x, y| if x >= 4 && y >= 8 { grey(90) } else { WHITE },
    );
    let mut f = Frame::new(6, 6, glyph('.', RED, RED));
    let t = TextCell {
        col: 1,
        row: 1,
        ch: 'b',
        fg: AMBER,
        bold: false,
    };
    overlay_text(&mut f, &c, &[t], 2, 1, 0);
    let want = Cell::Scaled {
        ch: 'b',
        scale: 2,
        style: style(AMBER, grey(45)),
    };
    assert_eq!(f.get(3, 2), Some(want));
    for (col, row) in [(4, 2), (3, 3), (4, 3)] {
        assert_eq!(f.get(col, row), Some(Cell::Covered));
    }
    assert_eq!(
        f.cells()
            .iter()
            .filter(|c| **c == glyph('.', RED, RED))
            .count(),
        32
    );
}

#[test]
fn a_wide_char_covers_the_cell_to_its_right() {
    let c = canvas(8, 4, |_, _| grey(80));
    let mut f = Frame::new(4, 1, glyph('.', RED, RED));
    let t = TextCell {
        col: 1,
        row: 0,
        ch: '界',
        fg: WHITE,
        bold: false,
    };
    overlay_text(&mut f, &c, &[t], 1, 1, 0);
    assert_eq!(f.get(2, 0), Some(glyph('界', WHITE, grey(40))));
    assert_eq!(f.get(3, 0), Some(Cell::Covered));
    assert_eq!(f.get(1, 0), Some(glyph('.', RED, RED)));
}

#[test]
fn a_wide_char_is_never_put_in_the_last_column() {
    let c = canvas(8, 4, |_, _| grey(80));
    let mut f = Frame::new(4, 1, glyph('.', RED, RED));
    let before = f.clone();
    let t = TextCell {
        col: 3,
        row: 0,
        ch: '界',
        fg: WHITE,
        bold: false,
    };
    overlay_text(&mut f, &c, &[t], 1, 0, 0);
    assert_eq!(f, before);
    overlay_text(&mut f, &c, &[TextCell { col: 2, ..t }], 1, 0, 0);
    assert_eq!(f.get(2, 0), Some(glyph('界', WHITE, grey(40))));
    assert_eq!(f.get(3, 0), Some(Cell::Covered));
}

#[test]
fn a_wide_char_at_scale_two_stays_narrow_on_a_blank_block() {
    let c = canvas(8, 8, |_, _| grey(80));
    let mut f = Frame::new(6, 3, glyph('.', RED, RED));
    let t = TextCell {
        col: 0,
        row: 0,
        ch: '界',
        fg: WHITE,
        bold: false,
    };
    overlay_text(&mut f, &c, &[t], 2, 1, 1);
    let blank = glyph(' ', grey(40), grey(40));
    assert_eq!(f.get(1, 1), Some(glyph('界', WHITE, grey(40))));
    assert_eq!(f.get(2, 1), Some(Cell::Covered));
    for (col, row) in [(3, 1), (4, 1), (1, 2), (2, 2), (3, 2), (4, 2)] {
        assert_eq!(f.get(col, row), Some(blank), "({col}, {row})");
    }
    assert_eq!(
        f.cells()
            .iter()
            .filter(|c| **c == glyph('.', RED, RED))
            .count(),
        10
    );
}

#[test]
fn text_far_off_the_frame_is_dropped() {
    let c = canvas(4, 4, |_, _| grey(80));
    let mut f = Frame::new(2, 2, glyph('.', RED, RED));
    let before = f.clone();
    let t = TextCell {
        col: u16::MAX,
        row: 0,
        ch: 'a',
        fg: WHITE,
        bold: false,
    };
    overlay_text(&mut f, &c, &[t], 2, 0, 0);
    overlay_text(&mut f, &c, &[TextCell { ch: '界', ..t }], 2, 0, 0);
    overlay_text(&mut f, &c, &[TextCell { col: 0, ..t }], 1, u16::MAX, 0);
    let below = TextCell {
        col: 0,
        row: 9,
        ..t
    };
    overlay_text(&mut f, &c, &[below], 1, 0, 0);
    assert_eq!(f, before);
}
