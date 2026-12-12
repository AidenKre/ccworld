//! Tests of the canvas: pixel maths, every primitive at the edges, the checksum, the PNG.

use ccworld_term::Rgb;

use super::png::{adler32, crc32};
use super::*;
use crate::world::fixed::{ONE, fx};

const RED: Rgb = Rgb::new(255, 0, 0);
const BLUE: Rgb = Rgb::new(0, 0, 255);
const WHITE: Rgb = Rgb::new(255, 255, 255);

/// The number of pixels that differ from black.
fn lit(c: &Canvas) -> usize {
    c.pixels().iter().filter(|p| **p != Rgb::default()).count()
}

#[test]
fn mix_is_exact_at_the_ends_and_the_middle() {
    let (a, b) = (Rgb::new(10, 20, 30), Rgb::new(110, 120, 130));
    assert_eq!(mix(a, b, 0), a);
    assert_eq!(mix(a, b, 256), b);
    assert_eq!(mix(a, b, 64), Rgb::new(35, 45, 55));
    assert_eq!(mix(Rgb::default(), WHITE, 128), Rgb::new(128, 128, 128));
    assert_eq!(mix(a, b, 9999), b);
}

#[test]
fn shade_scales_rounds_and_clamps() {
    let c = Rgb::new(100, 200, 51);
    assert_eq!(shade(c, 0), Rgb::default());
    assert_eq!(shade(c, ONE), c);
    assert_eq!(shade(c, 2 * ONE), Rgb::new(200, 255, 102));
    assert_eq!(shade(c, 128), Rgb::new(50, 100, 26));
    assert_eq!(shade(c, -ONE), Rgb::default());
}

#[test]
fn new_is_black_and_negative_sizes_are_empty() {
    let c = Canvas::new(3, 2);
    assert_eq!((c.width(), c.height(), c.pixels().len()), (3, 2, 6));
    assert_eq!(c.get(2, 1), Some(Rgb::default()));
    let n = Canvas::new(-4, 5);
    assert_eq!((n.width(), n.height(), n.pixels().len()), (0, 5, 0));
    assert_eq!(Canvas::new(7, -1).height(), 0);
}

#[test]
fn get_and_set_ignore_the_outside() {
    let mut c = Canvas::new(2, 2);
    c.set(1, 1, RED);
    for (x, y) in [(-1, 0), (0, -1), (2, 0), (0, 2), (i32::MIN, i32::MAX)] {
        c.set(x, y, WHITE);
        assert_eq!(c.get(x, y), None);
    }
    assert_eq!(lit(&c), 1);
    assert_eq!(c.pixels()[3], RED);
}

#[test]
fn blend_keeps_replaces_and_halves() {
    let mut c = Canvas::new(1, 1);
    c.blend(0, 0, WHITE, 0);
    assert_eq!(c.get(0, 0), Some(Rgb::default()));
    c.blend(0, 0, WHITE, 128);
    assert_eq!(c.get(0, 0), Some(Rgb::new(128, 128, 128)));
    c.blend(0, 0, RED, 256);
    assert_eq!(c.get(0, 0), Some(RED));
}

#[test]
fn add_saturates_at_255() {
    let mut c = Canvas::new(1, 1);
    c.add(0, 0, Rgb::new(100, 200, 0), 128);
    assert_eq!(c.get(0, 0), Some(Rgb::new(50, 100, 0)));
    c.add(0, 0, WHITE, 256);
    assert_eq!(c.get(0, 0), Some(Rgb::new(255, 255, 255)));
    c.add(0, 0, WHITE, 0);
    assert_eq!(c.get(0, 0), Some(WHITE));
}

#[test]
fn hline_and_rect_include_both_ends() {
    let mut c = Canvas::new(6, 4);
    c.hline(1, 4, 0, RED, 256);
    assert_eq!(lit(&c), 4);
    assert_eq!(
        (c.get(0, 0), c.get(1, 0), c.get(4, 0), c.get(5, 0)),
        (
            Some(Rgb::default()),
            Some(RED),
            Some(RED),
            Some(Rgb::default())
        )
    );
    let mut r = Canvas::new(6, 4);
    r.rect((1, 1), (3, 2), RED, 256);
    assert_eq!(lit(&r), 6);
    assert_eq!(
        (r.get(1, 1), r.get(3, 2), r.get(4, 2), r.get(3, 3)),
        (
            Some(RED),
            Some(RED),
            Some(Rgb::default()),
            Some(Rgb::default())
        )
    );
}

#[test]
fn line_hits_both_ends_with_max_delta_plus_one_pixels() {
    for (p0, p1) in [
        ((0, 0), (5, 2)),
        ((6, 1), (0, 4)),
        ((2, 2), (2, 2)),
        ((1, 5), (1, 0)),
    ] {
        let mut c = Canvas::new(8, 8);
        c.line(p0, p1, WHITE, 256);
        let n = (p1.0 - p0.0).abs().max((p1.1 - p0.1).abs()) + 1;
        assert_eq!(lit(&c), usize::try_from(n).unwrap());
        assert_eq!(c.get(p0.0, p0.1), Some(WHITE));
        assert_eq!(c.get(p1.0, p1.1), Some(WHITE));
    }
}

#[test]
fn disc_covers_the_pixels_within_the_radius() {
    let mut c = Canvas::new(11, 11);
    c.disc((fx(5), fx(5)), fx(2), WHITE, 256);
    for y in 0..11 {
        for x in 0..11 {
            let inside = (x - 5) * (x - 5) + (y - 5) * (y - 5) <= 4;
            assert_eq!(c.get(x, y) == Some(WHITE), inside, "{x},{y}");
        }
    }
    assert_eq!(lit(&c), 13);
}

#[test]
fn glow_is_brightest_at_the_centre_and_stops_at_the_radius() {
    let mut c = Canvas::new(11, 11);
    c.glow((5, 5), WHITE, 3, 256);
    let v = |x, y| c.get(x, y).unwrap().r;
    assert_eq!(v(5, 5), 255);
    assert!(v(5, 5) > v(6, 5) && v(6, 5) > v(7, 5) && v(7, 5) > v(8, 5));
    assert!(v(8, 5) > 0);
    assert_eq!((v(9, 5), v(8, 8), v(5, 9)), (0, 0, 0));
    assert_eq!(v(6, 5), v(5, 6));
    let mut z = Canvas::new(3, 3);
    z.glow((1, 1), WHITE, -1, 256);
    assert_eq!(lit(&z), 0);
}

#[test]
fn vgrad_runs_from_the_first_stop_to_the_last() {
    let mut c = Canvas::new(2, 6);
    c.vgrad(1, 5, &[(0, RED), (256, BLUE)]);
    assert_eq!(c.get(0, 0), Some(Rgb::default()));
    assert_eq!(c.get(1, 1), Some(RED));
    assert_eq!(c.get(0, 2), Some(mix(RED, BLUE, 85)));
    assert_eq!(c.get(1, 4), Some(BLUE));
    assert_eq!(c.get(0, 5), Some(Rgb::default()));
    let mut m = Canvas::new(1, 5);
    m.vgrad(0, 5, &[(0, RED), (128, WHITE), (192, BLUE)]);
    assert_eq!(m.get(0, 0), Some(RED));
    assert_eq!(m.get(0, 2), Some(WHITE));
    assert_eq!(m.get(0, 4), Some(BLUE));
    assert_eq!(m.get(0, 1), Some(mix(RED, WHITE, 128)));
    let mut n = Canvas::new(1, 2);
    n.vgrad(0, 2, &[]);
    assert_eq!(lit(&n), 0);
}

#[test]
fn polygon_fills_a_triangle_once_per_pixel() {
    let mut c = Canvas::new(6, 6);
    c.polygon(
        &[(fx(0), fx(0)), (fx(4), fx(0)), (fx(0), fx(4))],
        WHITE,
        256,
    );
    assert_eq!(lit(&c), 6);
    for (x, y) in [(0, 0), (2, 0), (0, 1), (1, 1), (0, 2)] {
        assert_eq!(c.get(x, y), Some(WHITE), "{x},{y}");
    }
    assert_eq!(c.get(3, 0), Some(Rgb::default()));
    assert_eq!(c.get(0, 3), Some(Rgb::default()));

    let mut d = Canvas::new(6, 6);
    let sq = [
        (fx(1), fx(1)),
        (fx(3), fx(1)),
        (fx(3), fx(1)),
        (fx(3), fx(3)),
        (fx(1), fx(3)),
        (fx(1), fx(3)),
    ];
    d.polygon(&sq, WHITE, 128);
    assert_eq!(lit(&d), 4);
    assert_eq!(d.get(2, 2), Some(Rgb::new(128, 128, 128)));
}

#[test]
fn paste_skips_none_and_clips_at_every_edge() {
    let tile = [Some(RED), None, None, Some(BLUE)];
    let mut c = Canvas::new(3, 3);
    c.paste(&tile, 2, (1, 1));
    assert_eq!(
        (c.get(1, 1), c.get(2, 2), lit(&c)),
        (Some(RED), Some(BLUE), 2)
    );
    for at in [(-1, -1), (2, -1), (-1, 2), (2, 2), (9, 9), (-9, -9)] {
        let mut e = Canvas::new(3, 3);
        e.paste(&tile, 2, at);
        let inside = [(0, 0, RED), (1, 1, BLUE)]
            .iter()
            .filter(|(dx, dy, _)| e.get(at.0 + dx, at.1 + dy).is_some())
            .count();
        assert_eq!(lit(&e), inside, "{at:?}");
    }
    let mut z = Canvas::new(2, 2);
    z.paste(&tile, 0, (0, 0));
    z.paste(&tile, -2, (0, 0));
    assert_eq!(lit(&z), 0);
}

#[test]
fn every_primitive_ignores_the_outside_without_wrapping() {
    for (dx, dy) in [(-3, 0), (3, 0), (0, -3), (0, 3), (-3, -3), (3, 3)] {
        let mut c = Canvas::new(4, 4);
        let (cx, cy) = (2 + dx, 2 + dy);
        c.hline(cx - 2, cx + 2, cy, RED, 256);
        c.line((cx - 2, cy - 2), (cx + 2, cy + 2), RED, 256);
        c.rect((cx - 2, cy - 2), (cx + 2, cy + 2), RED, 256);
        c.disc((fx(cx), fx(cy)), fx(3), RED, 256);
        c.glow((cx, cy), RED, 3, 256);
        c.polygon(
            &[
                (fx(cx - 2), fx(cy - 2)),
                (fx(cx + 2), fx(cy - 2)),
                (fx(cx), fx(cy + 2)),
            ],
            RED,
            256,
        );
        // A rect half off an edge paints only its in-canvas half: no wrapped row or column.
        let mut r = Canvas::new(4, 4);
        r.rect((cx - 1, cy - 1), (cx + 1, cy + 1), RED, 256);
        let w = |lo: i32, n: i32| (lo..lo + 3).filter(|v| (0..n).contains(v)).count();
        assert_eq!(lit(&r), w(cx - 1, 4) * w(cy - 1, 4), "{dx},{dy}");
    }
}

#[test]
fn copy_from_needs_the_same_size() {
    let mut a = Canvas::new(2, 2);
    let mut b = Canvas::new(2, 2);
    b.set(0, 1, RED);
    assert!(a.copy_from(&b));
    assert_eq!(a, b);
    let mut wide = Canvas::new(3, 2);
    assert!(!wide.copy_from(&b));
    let mut tall = Canvas::new(2, 3);
    assert!(!tall.copy_from(&b));
    assert_eq!(lit(&wide) + lit(&tall), 0);
}

#[test]
fn checksum_is_fnv1a_over_rgb_row_major() {
    let mut c = Canvas::new(2, 1);
    assert_eq!(Canvas::new(0, 0).checksum(), 0xcbf2_9ce4_8422_2325);
    c.set(0, 0, Rgb::new(1, 2, 3));
    c.set(1, 0, Rgb::new(4, 5, 6));
    assert_eq!(c.checksum(), 0x9746_a713_f3a6_584a);
    assert_eq!(c.get(0, 0), Some(Rgb::new(1, 2, 3)));
    assert_eq!(c.get(1, 0), Some(Rgb::new(4, 5, 6)));
    assert_eq!(c.get(2, 0), None);
    c.set(1, 0, Rgb::new(4, 5, 7));
    assert_eq!(c.checksum(), 0x9746_a813_f3a6_59fd);
    assert_eq!(c.get(1, 0), Some(Rgb::new(4, 5, 7)));
}

#[test]
fn crc32_and_adler32_match_the_known_values() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    assert_eq!(crc32(b""), 0);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    assert_eq!(adler32(b""), 1);
    // Long enough to cross the 5552-byte modulus step.
    let long = vec![255_u8; 20_000];
    let (mut a, mut b) = (1_u64, 0_u64);
    for &x in &long {
        a = (a + u64::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    assert_eq!(u64::from(adler32(&long)), (b << 16) | a);
}

/// What a decoded PNG held.
struct Decoded {
    width: u32,
    height: u32,
    pixels: Vec<Rgb>,
    finals: Vec<bool>,
    kinds: Vec<[u8; 4]>,
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes(b.try_into().unwrap())
}

/// Reads a PNG as the spec says, checking every CRC, block length, Adler and filter byte.
fn decode(png: &[u8]) -> Decoded {
    assert_eq!(&png[..8], &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
    let (mut at, mut kinds, mut idat, mut head) = (8, Vec::new(), Vec::new(), Vec::new());
    while at < png.len() {
        let len = be32(&png[at..at + 4]) as usize;
        let kind: [u8; 4] = png[at + 4..at + 8].try_into().unwrap();
        let data = &png[at + 8..at + 8 + len];
        assert_eq!(
            be32(&png[at + 8 + len..at + 12 + len]),
            crc32(&png[at + 4..at + 8 + len])
        );
        match &kind {
            b"IHDR" => head = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            _ => assert_eq!(data, [] as [u8; 0]),
        }
        kinds.push(kind);
        at += 12 + len;
    }
    assert_eq!(at, png.len());
    assert_eq!(head.len(), 13);
    assert_eq!(&head[8..], &[8, 2, 0, 0, 0]);
    let (width, height) = (be32(&head[..4]), be32(&head[4..8]));
    assert_eq!(&idat[..2], &[0x78, 0x01]);
    let (mut raw, mut finals, mut i) = (Vec::new(), Vec::new(), 2);
    loop {
        let last = idat[i];
        assert!(last <= 1);
        let len = u16::from_le_bytes([idat[i + 1], idat[i + 2]]);
        assert_eq!(u16::from_le_bytes([idat[i + 3], idat[i + 4]]), !len);
        raw.extend_from_slice(&idat[i + 5..i + 5 + usize::from(len)]);
        finals.push(last == 1);
        i += 5 + usize::from(len);
        if last == 1 {
            break;
        }
    }
    assert_eq!(be32(&idat[i..]), adler32(&raw));
    assert_eq!(idat.len(), i + 4);
    let row = width as usize * 3 + 1;
    assert_eq!(raw.len(), row * height as usize);
    let mut pixels = Vec::new();
    for line in raw.chunks(row) {
        assert_eq!(line[0], 0);
        pixels.extend(line[1..].chunks(3).map(|p| Rgb::new(p[0], p[1], p[2])));
    }
    Decoded {
        width,
        height,
        pixels,
        finals,
        kinds,
    }
}

/// A canvas where every pixel differs from its neighbours.
fn patterned(w: i32, h: i32) -> Canvas {
    let mut c = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = u8::try_from((x * 7 + y * 13) % 256).unwrap();
            c.set(x, y, Rgb::new(v, 255 - v, v ^ 0x5A));
        }
    }
    c
}

#[test]
fn to_png_of_a_small_canvas_has_the_right_structure_and_round_trips() {
    let c = patterned(3, 2);
    let png = c.to_png();
    let d = decode(&png);
    assert_eq!((d.width, d.height), (3, 2));
    assert_eq!(d.kinds, [*b"IHDR", *b"IDAT", *b"IEND"]);
    assert_eq!(&png[8..16], &[0, 0, 0, 13, b'I', b'H', b'D', b'R']);
    assert_eq!(d.pixels, c.pixels());
    assert_eq!(d.finals, [true]);
}

#[test]
fn to_png_of_nothing_is_a_valid_png_without_rows() {
    let d = decode(&Canvas::new(0, 0).to_png());
    assert_eq!((d.width, d.height, d.pixels.len()), (0, 0, 0));
    assert_eq!(d.finals, [true]);
    let tall = decode(&Canvas::new(0, 3).to_png());
    assert_eq!((tall.width, tall.height, tall.pixels.len()), (0, 3, 0));
    let flat = decode(&Canvas::new(3, 0).to_png());
    assert_eq!((flat.width, flat.height, flat.pixels.len()), (3, 0, 0));
}

#[test]
fn to_png_splits_blocks_at_65535_bytes() {
    // raw = h * (3w + 1)
    for (w, h, finals) in [
        (72, 302, vec![true]),
        (28, 771, vec![true]),
        (21, 1024, vec![false, true]),
        (
            200,
            700,
            vec![false, false, false, false, false, false, true],
        ),
    ] {
        let c = patterned(w, h);
        let d = decode(&c.to_png());
        assert_eq!(d.finals, finals, "{w}x{h}");
        assert_eq!(d.pixels, c.pixels(), "{w}x{h}");
    }
}

#[test]
fn glow_with_extreme_input_visits_only_the_canvas() {
    for radius in [i32::MAX, i32::MIN + 1, i32::MIN] {
        let mut c = Canvas::new(5, 5);
        c.glow((2, 2), WHITE, radius, 256);
        assert_eq!(lit(&c), if radius > 0 { 25 } else { 0 }, "{radius}");
    }
    let mut far = Canvas::new(5, 5);
    far.glow((i32::MAX, i32::MIN), WHITE, 3, 256);
    far.glow((-100, 2), WHITE, 3, 256);
    assert_eq!(lit(&far), 0);
    let mut edge = Canvas::new(5, 5);
    edge.glow((-1, 2), WHITE, 3, 256);
    assert!(edge.get(0, 2).unwrap().r > 0 && edge.get(3, 2).unwrap().r == 0);
}

#[test]
fn vgrad_with_extreme_rows_finishes_and_clips() {
    let mut c = Canvas::new(1, 2);
    c.vgrad(i32::MIN, i32::MAX, &[(0, RED), (256, BLUE)]);
    assert_eq!(c.get(0, 0), Some(mix(RED, BLUE, 128)));
    assert_eq!(c.get(0, 1), Some(mix(RED, BLUE, 128)));
    let mut d = Canvas::new(1, 2);
    d.vgrad(i32::MAX, i32::MIN, &[(0, RED)]);
    assert_eq!(lit(&d), 0);
}

#[test]
fn a_block_copied_from_another_canvas_is_clipped_to_both() {
    let mut from = Canvas::new(6, 8);
    from.rect((0, 0), (5, 7), Rgb::new(9, 8, 7), 256);
    let mut to = Canvas::new(4, 6);
    to.copy_block(&from, (2, 4), (2, 4));
    for y in 0..6 {
        for x in 0..4 {
            let inside = (2..4).contains(&x) && (4..6).contains(&y);
            let want = if inside {
                Rgb::new(9, 8, 7)
            } else {
                Rgb::default()
            };
            assert_eq!(to.get(x, y), Some(want), "({x}, {y})");
        }
    }
    to.copy_block(&from, (-3, -3), (4, 4));
    assert_eq!(to.get(0, 0), Some(Rgb::new(9, 8, 7)));
    assert_eq!(to.get(1, 0), Some(Rgb::default()));
    assert_eq!(to.get(0, 1), Some(Rgb::default()));
}
