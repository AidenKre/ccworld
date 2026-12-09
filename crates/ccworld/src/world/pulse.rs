//! The lighthouse as something to pick: the box the selection marks sit round, and the ring of
//! light that leaves the lamp when it is pressed.
//!
//! Must not know: sessions, files, cells, what pressing the lighthouse does.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas};
use super::extent::Rect;
use super::fixed::fx;
use super::geo::{LIGHT, View};
use super::things::lantern_size;

/// How long a ring lasts, in milliseconds: six frames at five a second.
pub const PULSE_MS: u64 = 1_200;
/// The ring's light.
const RING: Rgb = Rgb::new(255, 244, 180);
/// The ring's radius when it leaves the lamp and how far it travels, in pixels per `View::k`.
const REACH: (u64, u64) = (3, 18);

/// The box round the lighthouse whose lamp is at `lamp`, as (left, top, right, base) in
/// picture pixels: the tower and the lantern's roof.
pub fn lighthouse_box(view: &View, lamp: (i32, i32)) -> (i32, i32, i32, i32) {
    let half = view.len(fx(8), 3);
    let top = lamp.1 - view.len(fx(16), 6);
    let base = view.to_screen(LIGHT.0, LIGHT.1).1;
    (lamp.0 - half, top, lamp.0 + half, base)
}

/// The box of the lighthouse itself whose lamp is at `lamp`: from the tip of the mast over the
/// lantern down to the foot of the tower, and as wide as the gallery rail, the widest part of
/// the top. Its middle across is the lamp's, so brackets round it are centred on the tower.
/// The wide ledge at the foot and the shadow, which lie to the side and below, are outside it.
#[must_use]
pub fn lighthouse_body(view: &View, lamp: (i32, i32)) -> Rect {
    let fine = i32::from(view.k >= 2);
    let (_, lantern) = lantern_size(view);
    let tall = view.len(fx(37), 1);
    let foot = lamp.1 + tall + 1 + fine + lantern / 2;
    // The rail stands one row lower than the lantern's base on the fine view; the roof is a row
    // over the lantern and the mast tip 2 or 3 rows (coarse) or 3 to 5 (fine) over the roof.
    let rail = foot - tall - 1 - fine;
    let roof = rail - lantern - 1;
    let tip = roof - if fine == 1 { 5 } else { 3 };
    let half = view.len(fx(5), 3) / 2 + 2;
    Rect {
        x0: lamp.0 - half,
        y0: tip,
        x1: lamp.0 + half,
        y1: foot,
    }
}

/// Paints the ring `age_ms` after the lamp at `lamp` was pressed: a circle that widens and
/// fades, and nothing from [`PULSE_MS`] on.
pub fn paint_pulse(c: &mut Canvas, view: &View, lamp: (i32, i32), age_ms: u64) {
    if age_ms >= PULSE_MS {
        return;
    }
    let k = view.k;
    let travelled = REACH.1 * age_ms / PULSE_MS;
    let r = k * i32::try_from(REACH.0 + travelled).unwrap_or(0);
    let inner = r - 2 * k;
    let alpha = Alpha::try_from(256 * (PULSE_MS - age_ms) / PULSE_MS).unwrap_or(0);
    for dy in -r..=r {
        for dx in -r..=r {
            let d = dx * dx + dy * dy;
            if d <= r * r && d > inner * inner {
                c.blend(lamp.0 + dx, lamp.1 + dy, RING, alpha);
            }
        }
    }
}
