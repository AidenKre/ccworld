//! The lighthouse as something to pick: the box the selection marks sit round, and the ring of
//! light that leaves the lamp when it is pressed.
//!
//! Must not know: sessions, files, cells, what pressing the lighthouse does.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas};
use super::fixed::fx;
use super::geo::{LIGHT, View};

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
