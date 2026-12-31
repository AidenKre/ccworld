//! How a man who meets the ships is painted, and the fire he lights: the grids of `grids.rs` in
//! their colours, a soft slate edge round him so that he shows on snow and on dark water alike,
//! the lantern swinging from his hand, and the light that it and the fire spill round them.
//!
//! Must not know: where a man is, whom he waits for, when he moves, what is in front of him
//! (the caller says which pixels are hidden).

use ccworld_term::Rgb;

use super::grids::{
    BACK, FAR_UP, FIRES, FLAMES, FRONT, Grid, LIFTED, NEAR_UP, RUBBING, SIDE, STANDING, STEPS,
    STEPS_UP, SWING, SWING_UP, WALK, WALK_UP, WARMING,
};
use crate::world::canvas::{Alpha, Canvas};

#[cfg(test)]
mod tests;

/// The oilskin and the sou'wester where the lantern lights them.
const LIT: Rgb = Rgb::new(240, 186, 78);
/// The oilskin.
const OILSKIN: Rgb = Rgb::new(212, 158, 50);
/// The oilskin turned from the light.
const SHADED: Rgb = Rgb::new(158, 106, 40);
/// A fold of the coat.
const FOLD: Rgb = Rgb::new(120, 74, 44);
/// The oilskin that faces the fire.
const FIRELIT: Rgb = Rgb::new(246, 166, 72);
/// The face and the hands.
const SKIN: Rgb = Rgb::new(236, 190, 156);
/// The beard.
const BEARD: Rgb = Rgb::new(214, 212, 214);
/// The near boot.
const BOOT: Rgb = Rgb::new(42, 32, 36);
/// The far boot.
const BOOT_FAR: Rgb = Rgb::new(96, 72, 62);
/// What the lantern hangs by.
const HANDLE: Rgb = Rgb::new(104, 66, 36);
/// The heart of the fire.
const HEART: Rgb = Rgb::new(255, 214, 112);
/// The top of a flame.
const FLAME_LIGHT: Rgb = Rgb::new(255, 188, 76);
/// A flame's body: the orange of the owls' lanterns.
const FLAME: Rgb = Rgb::new(255, 132, 24);
/// The foot of the fire.
const EMBER: Rgb = Rgb::new(214, 78, 24);
/// The burning wood.
const LOG: Rgb = Rgb::new(58, 40, 32);
/// Burning wood in the light.
const LOG_LIT: Rgb = Rgb::new(92, 58, 40);

/// The edge round the man: the owls' slate blue, which the night all but swallows.
const EDGE: Rgb = Rgb::new(34, 52, 88);
/// How much of the edge is laid beside and under him, out of 256.
const EDGE_BESIDE: Alpha = 184;
/// The edge over his hat, where the light falls: fainter.
const EDGE_OVER: Alpha = 136;
/// The edge round his boots: faint enough to leave two legs apart.
const EDGE_LEGS: Alpha = 100;

/// The light a flame spills round it.
const GLOW: Rgb = Rgb::new(255, 140, 36);
/// The light one and two pixels from the lantern's flame, out of 256.
const LANTERN_GLOW: [Alpha; 2] = [88, 44];
/// The light one and two pixels from the fire.
const FIRE_GLOW: [Alpha; 2] = [104, 48];
/// How far to each side the fire lights the snow it stands on.
const POOL: i32 = 5;

/// Which way a man is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Facing {
    /// Left.
    #[default]
    Left,
    /// Right.
    Right,
    /// Down the picture, towards the viewer.
    Toward,
    /// Up the picture, away from the viewer.
    Away,
}

/// What a man is doing, which picks his picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    /// He walks, so far into his eight steps.
    Walk(usize),
    /// He stands with his lantern before him.
    Stand,
    /// He holds the lantern up.
    Lift,
    /// He has turned his face to the viewer.
    Glance,
    /// He stamps with his near foot, or with the far one.
    Stamp(bool),
    /// He holds his hands out to the fire; his lantern is put away.
    Warm,
    /// He rubs his hands at the fire.
    Rub,
    /// He stamps his foot at the fire.
    WarmStamp,
}

/// What is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// A man.
    Man(Facing, Pose),
    /// The fire, at one of its shapes.
    Fire(usize),
}

/// The column of a man's middle in his grids.
const ANCHOR: i32 = 3;
/// The column of the fire's middle.
const FIRE_ANCHOR: i32 = 2;
/// The column and the top row of the lantern when it hangs still.
const LANTERN: (i32, i32) = (6, 5);

/// The colour of a grid letter, or `None` for an empty pixel.
fn ink(ch: char) -> Option<Rgb> {
    Some(match ch {
        'Y' => LIT,
        'y' => OILSKIN,
        's' => SHADED,
        'g' => FOLD,
        'O' => FIRELIT,
        'F' => SKIN,
        'B' => BEARD,
        'b' => BOOT,
        'k' => BOOT_FAR,
        'h' => HANDLE,
        'W' => HEART,
        'L' => FLAME_LIGHT,
        'l' => FLAME,
        'r' => EMBER,
        'w' => LOG,
        'm' => LOG_LIT,
        _ => return None,
    })
}

/// The rest of him, his legs, and how far his lantern has swung, if it hangs from his hand.
fn drawing(facing: Facing, pose: Pose) -> (Grid, Grid, Option<i32>) {
    let upright = match facing {
        Facing::Toward => Some(FRONT),
        Facing::Away => Some(BACK),
        Facing::Left | Facing::Right => None,
    };
    match (pose, upright) {
        (Pose::Walk(n), Some(body)) => {
            let n = n / 2 % WALK_UP;
            (body, STEPS_UP[n], Some(SWING_UP[n]))
        }
        (Pose::Walk(n), None) => (SIDE, STEPS[n % WALK], Some(SWING[n % WALK])),
        (Pose::Stand, body) => (body.unwrap_or(SIDE), STANDING, Some(0)),
        (Pose::Glance, _) => (FRONT, STANDING, Some(0)),
        (Pose::Stamp(near), _) => (SIDE, if near { NEAR_UP } else { FAR_UP }, Some(0)),
        (Pose::Lift, _) => (LIFTED, STANDING, None),
        (Pose::Warm, _) => (WARMING, STANDING, None),
        (Pose::Rub, _) => (RUBBING, STANDING, None),
        (Pose::WarmStamp, _) => (WARMING, NEAR_UP, None),
    }
}

/// One pixel of a drawing: where it is, and its letter.
type Dot = (i32, i32, char);

/// The pixels of `rows` with the middle column `anchor` and the last row at `at`, mirrored when
/// `mirror`.
fn dots(rows: &[&str], anchor: i32, at: (i32, i32), mirror: bool) -> Vec<Dot> {
    let top = at.1 + 1 - i32::try_from(rows.len()).unwrap_or(0);
    let side = if mirror { -1 } else { 1 };
    (top..)
        .zip(rows)
        .flat_map(|(y, row)| {
            (-anchor..)
                .zip(row.chars())
                .filter(|&(_, ch)| ink(ch).is_some())
                .map(move |(x, ch)| (at.0 + side * x, y, ch))
        })
        .collect()
}

/// The pixels of a man with his feet at `at`.
fn man(at: (i32, i32), facing: Facing, pose: Pose) -> Vec<Dot> {
    let (body, legs, swing) = drawing(facing, pose);
    let mirror = facing == Facing::Left;
    let rows: Vec<&str> = body.iter().chain(legs).copied().collect();
    let mut all = dots(&rows, ANCHOR, at, mirror);
    if let Some(swing) = swing {
        let ahead = LANTERN.0 - ANCHOR + swing;
        let x = at.0 + if mirror { -ahead } else { ahead };
        let top = at.1 + 1 - i32::try_from(rows.len()).unwrap_or(0) + LANTERN.1;
        // A lantern that swings back passes before the coat.
        all.retain(|p| p.0 != x || !(top..=top + 1).contains(&p.1));
        all.extend([(x, top, 'L'), (x, top + 1, 'l')]);
    }
    all
}

/// Whether `body` has a pixel at `(x, y)`.
fn drawn(body: &[Dot], x: i32, y: i32) -> bool {
    body.iter().any(|p| (p.0, p.1) == (x, y))
}

/// Notes `alpha` for `(x, y)` in `all`, where the stronger of two stays.
fn note(all: &mut Vec<(i32, i32, Alpha)>, (x, y): (i32, i32), alpha: Alpha) {
    match all.iter_mut().find(|e| (e.0, e.1) == (x, y)) {
        Some(e) => e.2 = e.2.max(alpha),
        None => all.push((x, y, alpha)),
    }
}

/// The light round the flames of `body`: `near` beside one and fainter a pixel farther.
fn glow(body: &[Dot], [near, far]: [Alpha; 2]) -> Vec<(i32, i32, Alpha)> {
    let mut lit = Vec::new();
    for &(x, y, _) in body.iter().filter(|p| matches!(p.2, 'W' | 'L' | 'l' | 'r')) {
        for dy in -2_i32..=2 {
            let across = 2 - dy.abs();
            for dx in -across..=across {
                if !drawn(body, x + dx, y + dy) {
                    let alpha = if dx.abs() + dy.abs() == 1 { near } else { far };
                    note(&mut lit, (x + dx, y + dy), alpha);
                }
            }
        }
    }
    lit
}

/// The edge round the outside of the man `body`, each pixel once.
fn edge(body: &[Dot]) -> Vec<(i32, i32, Alpha)> {
    let mut all = Vec::new();
    for &(x, y, ch) in body.iter().filter(|p| !matches!(p.2, 'h' | 'L' | 'l')) {
        let leg = matches!(ch, 'b' | 'k');
        for (dx, dy) in [(0, 1), (-1, 0), (1, 0), (0, -1)] {
            let (ex, ey) = (x + dx, y + dy);
            // The snow between two legs stays clear.
            let between = leg && drawn(body, ex - 1, ey) && drawn(body, ex + 1, ey);
            if drawn(body, ex, ey) || between {
                continue;
            }
            let alpha = match (leg, dy) {
                (true, _) => EDGE_LEGS,
                (false, -1) => EDGE_OVER,
                (false, _) => EDGE_BESIDE,
            };
            note(&mut all, (ex, ey), alpha);
        }
    }
    all
}

/// The light of a fire with its foot at `at` on the snow round it: a flat pool that fades to
/// its rim.
fn pool(body: &[Dot], at: (i32, i32), lit: &mut Vec<(i32, i32, Alpha)>) {
    for y in -1_i32..=1 {
        for x in -POOL..=POOL {
            let left = 256 - 256 * x * x / (POOL * POOL + 1) - 80 * y * y;
            let alpha = Alpha::try_from(left * 2 / 5).unwrap_or(0);
            if alpha > 0 && !drawn(body, at.0 + x, at.1 + y) {
                note(lit, (at.0 + x, at.1 + y), alpha);
            }
        }
    }
}

/// Paints `look` with its feet, or the fire's foot, at `at`, leaving out every pixel `hidden`
/// says is covered.
pub fn paint(c: &mut Canvas, at: (i32, i32), look: Look, hidden: &dyn Fn(i32, i32) -> bool) {
    let (body, mut light, round) = match look {
        Look::Man(facing, pose) => {
            let body = man(at, facing, pose);
            let (light, round) = (glow(&body, LANTERN_GLOW), edge(&body));
            (body, light, round)
        }
        Look::Fire(n) => {
            let body = dots(FIRES[n % FLAMES], FIRE_ANCHOR, at, false);
            let mut light = glow(&body, FIRE_GLOW);
            pool(&body, at, &mut light);
            (body, light, Vec::new())
        }
    };
    // No light falls lower than the snow at his feet.
    light.retain(|p| p.1 <= at.1 + 1);
    let light = light.into_iter().map(|(x, y, a)| (x, y, GLOW, a));
    let round = round.into_iter().map(|(x, y, a)| (x, y, EDGE, a));
    let solid = body.iter().filter_map(|p| Some((p.0, p.1, ink(p.2)?, 256)));
    for (x, y, rgb, alpha) in light.chain(round).chain(solid) {
        if !hidden(x, y) {
            c.blend(x, y, rgb, alpha);
        }
    }
}
