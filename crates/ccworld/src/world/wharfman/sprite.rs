//! How a man who meets the ships is painted, and the fire he lights: a yellow oilskin and
//! sou'wester, dark boots and an orange lantern held out before him. One letter of a grid is
//! one picture pixel.
//!
//! Must not know: where a man is, whom he waits for, what is in front of him (the caller says
//! which pixels are hidden).

use ccworld_term::Rgb;

use crate::world::canvas::{Alpha, Canvas};

/// The oilskin and the sou'wester where the light falls.
const OILSKIN: Rgb = Rgb::new(206, 154, 52);
/// The oilskin's shaded side.
const SHADED: Rgb = Rgb::new(150, 104, 40);
/// The face.
const FACE: Rgb = Rgb::new(232, 190, 160);
/// The boots.
const BOOT: Rgb = Rgb::new(40, 42, 54);
/// What the lantern hangs by.
const HANDLE: Rgb = Rgb::new(104, 66, 36);
/// The top of a flame.
const FLAME_LIGHT: Rgb = Rgb::new(255, 188, 76);
/// A flame's body: the orange of the owls' lanterns.
const FLAME: Rgb = Rgb::new(255, 132, 24);
/// The foot of the fire.
const EMBER: Rgb = Rgb::new(196, 62, 20);
/// The burning wood.
const LOG: Rgb = Rgb::new(58, 40, 32);
/// The light a flame spills round it.
const GLOW: Rgb = Rgb::new(255, 140, 36);
/// The light beside a flame, out of 256: well under the beam's pool.
const GLOW_BESIDE: Alpha = 72;

/// What is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// A man.
    Man {
        /// He faces right, his lantern before him; left if not.
        right: bool,
        /// His legs are apart: every other step of his walk.
        stride: bool,
        /// He holds his lantern out; he has put it away while the fire burns beside him.
        lantern: bool,
    },
    /// The fire, at one of its [`FLAMES`] shapes.
    Fire(usize),
}

/// How many shapes the fire flickers through.
pub const FLAMES: usize = 3;

/// The man facing right. His feet stand on the last row, his middle is the column of `ANCHOR`.
const STANDING: [&str; 6] = [
    ".oo.", //
    ".sF.", //
    "oooh", //
    "sooL", //
    "sool", //
    ".bb.",
];
/// The man in mid stride.
const STRIDING: [&str; 6] = [
    ".oo.", //
    ".sF.", //
    "oooh", //
    "sooL", //
    "sool", //
    "b.b.",
];
/// The column of a man's middle in his grid.
const ANCHOR: i32 = 1;
/// The fire's shapes; its middle is the column `ANCHOR` too.
const FIRES: [[&str; 4]; FLAMES] = [
    [".L.", ".l.", "Lll", "wew"],
    ["...", ".L.", "llL", "wew"],
    ["..L", ".Ll", "lll", "wew"],
];

/// The colour of a grid letter, or `None` for an empty pixel.
fn ink(ch: char) -> Option<Rgb> {
    match ch {
        'o' => Some(OILSKIN),
        's' => Some(SHADED),
        'F' => Some(FACE),
        'b' => Some(BOOT),
        'h' => Some(HANDLE),
        'L' => Some(FLAME_LIGHT),
        'l' => Some(FLAME),
        'e' => Some(EMBER),
        'w' => Some(LOG),
        _ => None,
    }
}

/// Paints `look` with its feet, or the fire's foot, at `at`, leaving out every pixel `hidden`
/// says is covered.
pub fn paint(c: &mut Canvas, at: (i32, i32), look: Look, hidden: &dyn Fn(i32, i32) -> bool) {
    let (rows, right, lights): (&[&str], bool, bool) = match look {
        Look::Man {
            right,
            stride,
            lantern,
        } => (if stride { &STRIDING } else { &STANDING }, right, lantern),
        Look::Fire(n) => (&FIRES[n % FLAMES], true, true),
    };
    let top = at.1 + 1 - i32::try_from(rows.len()).unwrap_or(0);
    let body: Vec<(i32, i32, char, Rgb)> = (top..)
        .zip(rows)
        .flat_map(|(y, row)| {
            (-ANCHOR..).zip(row.chars()).filter_map(move |(x, ch)| {
                let x = if right { x } else { -x };
                let held = lights || !matches!(ch, 'h' | 'L' | 'l');
                ink(ch).filter(|_| held).map(|rgb| (at.0 + x, y, ch, rgb))
            })
        })
        .collect();
    let drawn = |x: i32, y: i32| body.iter().any(|p| (p.0, p.1) == (x, y));
    // Each pixel round the flames once, however many of them it touches.
    let mut lit: Vec<(i32, i32)> = Vec::new();
    for &(x, y, ch, _) in &body {
        if matches!(ch, 'L' | 'l') {
            for p in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if !drawn(p.0, p.1) && !lit.contains(&p) {
                    lit.push(p);
                }
            }
        }
    }
    let glow = lit.into_iter().map(|(x, y)| (x, y, GLOW, GLOW_BESIDE));
    let solid = body.iter().map(|&(x, y, _, rgb)| (x, y, rgb, 256));
    for (x, y, rgb, alpha) in glow.chain(solid) {
        if !hidden(x, y) {
            c.blend(x, y, rgb, alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::spotlight;

    const GROUND: Rgb = Rgb::new(0, 0, 0);

    /// `look` painted on black with its feet at the middle of the last but one row, a letter a
    /// pixel: its own, `*` for a flame's light and `.` for the ground.
    fn drawn(look: Look, hidden: &dyn Fn(i32, i32) -> bool) -> Vec<String> {
        let mut c = Canvas::new(7, 8);
        c.rect((0, 0), (6, 7), GROUND, 256);
        paint(&mut c, (3, 6), look, hidden);
        let mut lit = Canvas::new(1, 1);
        lit.rect((0, 0), (0, 0), GROUND, 256);
        lit.blend(0, 0, GLOW, GLOW_BESIDE);
        let letter = |rgb: Rgb| match rgb {
            GROUND => '.',
            OILSKIN => 'o',
            SHADED => 's',
            FACE => 'F',
            BOOT => 'b',
            HANDLE => 'h',
            FLAME_LIGHT => 'L',
            FLAME => 'l',
            EMBER => 'e',
            LOG => 'w',
            _ if lit.get(0, 0) == Some(rgb) => '*',
            _ => '?',
        };
        (0..8)
            .map(|y| (0..7).map(|x| letter(c.get(x, y).unwrap())).collect())
            .collect()
    }

    fn man(right: bool, stride: bool, lantern: bool) -> Vec<String> {
        let look = Look::Man {
            right,
            stride,
            lantern,
        };
        drawn(look, &|_, _| false)
    }

    #[test]
    fn a_man_holds_his_lantern_the_way_he_faces() {
        let right = [
            ".......", "...oo..", "...sF..", "..oooh.", "..sooL*", "..sool*", "...bb*.", ".......",
        ];
        assert_eq!(man(true, false, true), right);
        let left: Vec<String> = right.iter().map(|r| r.chars().rev().collect()).collect();
        assert_eq!(man(false, false, true), left);
    }

    #[test]
    fn his_legs_part_in_a_stride_and_he_can_put_the_lantern_away() {
        let stride = man(true, true, false);
        assert_eq!(
            stride[3..],
            ["..ooo..", "..soo..", "..soo..", "..b.b..", "......."]
        );
        assert_eq!(man(true, false, false)[6], "...bb..");
    }

    #[test]
    fn the_fire_flickers_over_its_embers() {
        let shapes: Vec<_> = (0..FLAMES)
            .map(|n| drawn(Look::Fire(n), &|_, _| false))
            .collect();
        for (n, fire) in shapes.iter().enumerate() {
            assert_eq!(fire[6], "..wew..", "{n}");
            assert_eq!(
                fire[7], ".......",
                "{n}: the light falls beside it and over it"
            );
        }
        assert_eq!(
            shapes[0][2..6],
            ["...*...", "..*L*..", "..*l*..", ".*Lll*."].map(str::to_owned)
        );
        assert_ne!(shapes[0], shapes[1]);
        assert_ne!(shapes[1], shapes[2]);
        assert_eq!(drawn(Look::Fire(FLAMES), &|_, _| false), shapes[0]);
    }

    #[test]
    fn nothing_he_carries_or_lights_is_as_bright_as_the_beam() {
        let bright = |c: Rgb| u32::from(c.r) * 3 + u32::from(c.g) * 6 + u32::from(c.b);
        for ch in "osFbhLlew".chars() {
            let rgb = ink(ch).unwrap();
            assert!(bright(rgb) < bright(spotlight::LIGHT), "{ch}");
        }
        assert!(bright(GLOW) < bright(spotlight::LIGHT));
        assert_eq!(ink('.'), None);
    }

    #[test]
    fn a_hidden_pixel_is_left_as_it_was() {
        let look = Look::Man {
            right: true,
            stride: false,
            lantern: true,
        };
        let cut = drawn(look, &|x, y| y >= 5 || x == 6);
        assert_eq!(
            cut[3..],
            ["..oooh.", "..sooL.", ".......", ".......", "......."]
        );
    }
}
