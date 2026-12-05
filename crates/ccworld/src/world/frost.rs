//! The look of a ship frozen over by a plan limit: frost on hull and rigging, icicles along
//! the rail and an ice collar at the waterline.
//!
//! Must not know: sessions, files, how a ship is placed on the sea.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas, mix};
use super::fixed::fx;
use super::fleet_draw::DrawnShip;
use super::geo::View;
use super::sprite::Sprite;

/// How long the freeze-over takes, in milliseconds.
pub const FREEZE_MS: u64 = 3_000;

/// The colour frost mixes toward.
const FROST: Rgb = Rgb::new(214, 228, 246);
/// Frost on a pixel facing up, out of 256: 0.6.
const UP_SHARE: u32 = 154;
/// Frost on any other pixel, out of 256: 0.3.
const SIDE_SHARE: u32 = 77;
/// How far a pixel is pulled to a cool grey of its own brightness, out of 256: 0.75. Warm
/// browns frosted by a plain mix stay mauve-beige; the cast is what makes a hull read as ice.
const COOL_SHARE: u32 = 192;
/// The spread (largest minus smallest channel) below which a warm pixel is wood and is cooled.
/// Hull, deck and wale sit at 28 to 104; lit ports, flags and the pennant at 144 and up, and
/// they carry information, so they keep their colour.
const COOL_BELOW_SPREAD: u8 = 120;
/// The frost share from which icicles hang.
const ICICLES_FROM: u16 = 128;
/// An icicle.
const ICICLE: Rgb = Rgb::new(196, 214, 238);
/// The floe at the waterline, top row and the row below it, as the art draws them.
const COLLAR: [Rgb; 2] = [Rgb::new(206, 220, 240), Rgb::new(150, 172, 208)];

/// How frozen a ship is `frozen_ms` after the freeze began: 0 to 256, reaching 256 after
/// `FREEZE_MS`.
pub fn frost_share(frozen_ms: u64) -> u16 {
    let share = frozen_ms.min(FREEZE_MS) * 256 / FREEZE_MS;
    u16::try_from(share).unwrap_or(256)
}

/// Frosts `s` by `share` (0 to 256): every opaque pixel moves toward the frost colour, more
/// where nothing is above it, and from half way on icicles hang under the rail of a hull
/// `len` pixels long. Transparent pixels stay transparent.
pub fn frost_sprite(s: &mut Sprite, share: u16, len: i32) {
    if share == 0 {
        return;
    }
    let share = u32::from(share.min(256));
    let before = s.clone();
    for y in 0..before.height() {
        for x in 0..before.width() {
            let Some(c) = before.get(x, y) else { continue };
            let weight = if before.get(x, y - 1).is_none() {
                UP_SHARE
            } else {
                SIDE_SHARE
            };
            let t = Alpha::try_from(share * weight / 256).unwrap_or(256);
            // Only dull warm pixels (wood) get the cool cast; pale ones are already cold and
            // saturated ones (ports, flags) must stay readable.
            let spread = c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
            let cast = if c.r > c.b && spread < COOL_BELOW_SPREAD {
                Alpha::try_from(share * COOL_SHARE / 256).unwrap_or(256)
            } else {
                0
            };
            let m = mix(mix(c, cool(c), cast), FROST, t);
            // Snow is already paler than frost: frost must never darken a pixel. Only the
            // cast may lower red, which is its point.
            let red = if cast == 0 { m.r.max(c.r) } else { m.r };
            s.put(x, y, Rgb::new(red, m.g.max(c.g), m.b.max(c.b)));
        }
    }
    if share >= u32::from(ICICLES_FROM) {
        icicles(s, &before, len);
    }
}

/// A cool grey of `c`'s own brightness: less red, more blue.
fn cool(c: Rgb) -> Rgb {
    let l = (3 * u32::from(c.r) + 6 * u32::from(c.g) + u32::from(c.b)) / 10;
    let ch = |v: u32| u8::try_from(v.min(255)).unwrap_or(255);
    Rgb::new(ch(l * 7 / 8), ch(l), ch(l * 9 / 8 + 16))
}

/// Hangs icicles from the near rail, which sits one hull-side thickness above the keel.
fn icicles(s: &mut Sprite, before: &Sprite, len: i32) {
    let side = ((len * 9 + 50) / 100).max(1);
    let gap = (len / 8).max(3);
    for x in (0..before.width()).step_by(usize::try_from(gap).unwrap_or(3)) {
        let keel = (0..before.height())
            .rev()
            .find(|&y| before.get(x, y).is_some());
        // Only hull columns reach the bottom rows; a bowsprit or flag does not.
        let Some(keel) = keel.filter(|&k| k >= before.height() - 2) else {
            continue;
        };
        let rail = keel - side;
        let hang = 1 + (x / gap) % 2;
        for y in rail + 1..=(rail + hang).min(keel - 1) {
            if before.get(x, y).is_some() {
                s.put(x, y, ICICLE);
            }
        }
    }
}

/// Locks `drawn` into floe at the waterline: two rows of ice reaching past both ends of the
/// ship, drawn at strength `share`. Draws nothing at 0.
pub fn paint_ice_collar(c: &mut Canvas, view: &View, drawn: &DrawnShip, share: u16) {
    let reach = view.len(fx(4), 2);
    for (dy, col) in (0..).zip(COLLAR) {
        c.hline(
            drawn.x0 - reach,
            drawn.x1 + reach,
            drawn.waterline + dy,
            col,
            share.min(256),
        );
    }
}
