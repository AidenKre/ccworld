//! Checks pixel and span blending against the i64 formula without depending on scene art.

use ccworld_term::Rgb;

use super::{Alpha, Canvas, mix};

fn reference_channel(old: u8, new: u8, opacity: Alpha) -> u8 {
    let weight = i64::from(opacity).min(256);
    let rounded = (i64::from(old) * (256 - weight) + i64::from(new) * weight + 128) >> 8;
    u8::try_from(rounded).unwrap()
}

#[test]
fn mix_matches_wide_arithmetic_for_every_effective_opacity_and_channel_pair() {
    for opacity in 0..=256 {
        for old in 0..=u8::MAX {
            for new in 0..=u8::MAX {
                let expected = reference_channel(old, new, opacity);
                assert_eq!(
                    mix(Rgb::new(old, old, old), Rgb::new(new, new, new), opacity),
                    Rgb::new(expected, expected, expected),
                    "channels {old} and {new}, opacity {opacity}"
                );
            }
        }
    }
}

#[test]
fn mix_treats_every_above_full_opacity_as_full() {
    let old = Rgb::new(255, 40, 0);
    let new = Rgb::new(0, 201, 255);
    for opacity in 257..=Alpha::MAX {
        assert_eq!(mix(old, new, opacity), new, "opacity {opacity}");
    }
}

#[test]
fn hline_blends_only_the_inclusive_clipped_span() {
    let mut base = Canvas::new(37, 3);
    for row in 0..base.height() {
        for column in 0..37_u8 {
            let colour = Rgb::new(column * 3 + 9, 250 - column * 5, column * 7);
            base.set(i32::from(column), row, colour);
        }
    }
    let colour = Rgb::new(241, 12, 135);

    for (left, right, target_row, covered, opacity) in [
        (1, 33, 1, 1..34, 77),
        (i32::MIN, 16, 0, 0..17, 128),
        (20, i32::MAX, 2, 20..37, 255),
        (i32::MIN, i32::MAX, 1, 0..37, 1),
        (36, 36, 0, 36..37, 141),
        (1, 33, 1, 1..34, 0),
        (1, 33, 1, 1..34, 256),
        (1, 33, 1, 1..34, Alpha::MAX),
        (3, 2, 1, 0..0, 128),
        (-7, -1, 1, 0..0, 128),
        (37, 43, 1, 0..0, 128),
        (1, 33, -1, 0..0, 128),
        (1, 33, 3, 0..0, 128),
    ] {
        let mut canvas = base.clone();
        canvas.hline(left, right, target_row, colour, opacity);
        for row in 0..base.height() {
            for column in 0..base.width() {
                let old = base.get(column, row).unwrap();
                let expected = if row == target_row && covered.contains(&column) {
                    Rgb::new(
                        reference_channel(old.r, colour.r, opacity),
                        reference_channel(old.g, colour.g, opacity),
                        reference_channel(old.b, colour.b, opacity),
                    )
                } else {
                    old
                };
                assert_eq!(
                    canvas.get(column, row),
                    Some(expected),
                    "span {left}..={right} on row {target_row}, opacity {opacity}, pixel ({column}, {row})"
                );
            }
        }
    }
}
