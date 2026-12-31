//! Tests of what a tent and a skater look like, pixel by pixel.

use super::*;
use crate::world::spotlight;

const ICE: Rgb = Rgb::new(196, 212, 234);

/// What `paint` draws on ice of `w` by `h`, a letter a pixel as `letter` names the colours.
fn drawn(
    (w, h): (i32, i32),
    paint: impl Fn(&mut Canvas),
    letter: impl Fn(Rgb) -> char,
) -> Vec<String> {
    let mut c = Canvas::new(w, h);
    c.rect((0, 0), (w - 1, h - 1), ICE, 256);
    paint(&mut c);
    (0..h)
        .map(|y| (0..w).map(|x| letter(c.get(x, y).unwrap())).collect())
        .collect()
}

#[test]
fn a_tent_is_striped_and_lit_with_a_lantern_beside_it() {
    for number in 0..5 {
        let cloth = CLOTHS[number % 4];
        let dark = |c: Rgb| shade(c, 176);
        let letter = move |rgb: Rgb| match rgb {
            ICE => '.',
            CREAM => 'c',
            DOOR => 'd',
            LANTERN => 'L',
            POST => 'p',
            _ if rgb == cloth => 'r',
            _ if rgb == dark(cloth) => 'R',
            _ if rgb == dark(CREAM) => 'C',
            // Ice a third of the way to the door's light.
            Rgb {
                r: 214..=217,
                g: 199..=201,
                b: 179..=182,
            } => '*',
            _ => '?',
        };
        let got = drawn((18, 20), |c| paint_tent(c, (1, 1), number), letter);
        for (y, row) in TENT.iter().enumerate() {
            assert_eq!(got[y + 1], format!(".{row}."), "{number} row {y}");
        }
        assert_eq!(
            (got[0].as_str(), got[19].as_str()),
            (&*".".repeat(18), &*".".repeat(18))
        );
    }
    assert!(TENT.iter().all(|row| row.len() == 16) && TENT.len() == 18);
}

#[test]
fn a_lantern_is_a_small_light_on_lit_ice() {
    let letter = |rgb: Rgb| match rgb {
        ICE => '.',
        LANTERN => 'L',
        Rgb { b: 178..=183, .. } => '*',
        Rgb { b: 197..=200, .. } => '-',
        _ => '?',
    };
    let got = drawn((6, 6), |c| paint_light(c, (2, 3)), letter);
    let want = ["......", "..--..", "..LL..", ".-LL-.", "..**..", "......"];
    assert_eq!(got, want);
}

#[test]
fn the_tents_across_from_each_other_are_alike_and_blue_is_every_second() {
    let round: Vec<Rgb> = (0..8).map(|n| CLOTHS[n % 4]).collect();
    assert_eq!(round[..4], round[4..]);
    assert!(round.iter().skip(1).step_by(2).all(|c| *c == round[1]));
    assert!(round[0] != round[2] && round[0] != round[1] && round[2] != round[1]);
}

#[test]
fn a_cell_of_a_tents_cloth_is_one_stripe() {
    for row in &TENT[8..16] {
        for pair in row.as_bytes()[..14].chunks(2) {
            assert_eq!(pair[0], pair[1], "{row}");
        }
    }
}

/// Skater `who` on ice, feet at (4, 6).
fn skater(who: usize, right: bool, stroke: bool) -> Vec<String> {
    let look = Look { who, right, stroke };
    let coat = COATS[who % 6];
    let letter = move |rgb: Rgb| match rgb {
        ICE => '.',
        SCARF => 's',
        FACE => 'F',
        DARK => 'k',
        _ if rgb == coat => 'o',
        _ => '?',
    };
    drawn((9, 8), |c| paint_skater(c, (4, 6), look), letter)
}

#[test]
fn a_skater_glides_and_pushes_off_the_scarf_behind() {
    let gliding = [
        ".........",
        "...kk....",
        "...kF....",
        ".ssoo....",
        "...ooo...",
        "...kk....",
        "...k.k...",
        ".........",
    ];
    assert_eq!(skater(0, true, false), gliding);
    let pushing = [
        ".........",
        "....kk...",
        "....kF...",
        "..ssoo...",
        "...oooo..",
        "...kk....",
        ".kk..k...",
        ".........",
    ];
    assert_eq!(skater(5, true, true), pushing);
    let turned = |rows: Vec<String>| -> Vec<String> {
        rows.iter().map(|r| r.chars().rev().collect()).collect()
    };
    assert_eq!(turned(skater(1, false, true)), pushing);
    assert_eq!(turned(skater(7, false, false)), gliding);
}

#[test]
fn a_skater_paints_as_far_as_the_reach_says() {
    let mut far = (0, 0, 0, 0);
    for (right, stroke) in [(true, true), (true, false), (false, true), (false, false)] {
        for (y, row) in (-6..).zip(skater(0, right, stroke)) {
            for (x, _) in (-4..).zip(row.chars()).filter(|(_, ch)| *ch != '.') {
                far = (far.0.max(-x), far.1.max(-y), far.2.max(x), far.3.max(y));
            }
        }
    }
    assert_eq!(far, REACH);
}

#[test]
fn nothing_at_the_fair_is_as_bright_as_the_beam_or_red_as_the_alarm() {
    let bright = |c: Rgb| u32::from(c.r) * 3 + u32::from(c.g) * 6 + u32::from(c.b);
    let coloured = [DOOR, LANTERN, POST, CREAM, SCARF, FACE, DARK];
    for rgb in coloured.iter().chain(&CLOTHS).chain(&COATS) {
        assert!(bright(*rgb) < bright(spotlight::LIGHT), "{rgb:?}");
    }
    // Every coat and cloth stands out from the ice.
    for rgb in CLOTHS.iter().chain(&COATS) {
        assert!(2 * bright(*rgb) < bright(ICE), "{rgb:?}");
    }
}
