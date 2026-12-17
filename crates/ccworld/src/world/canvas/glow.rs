//! The light of [`Canvas::glow`]: how strong it is at each offset from its centre, kept per
//! radius and strength because lanterns and lamps ask for the same few every frame.
//!
//! Must not know: what shines, sessions, files, cells.

use std::cell::RefCell;
use std::rc::Rc;

use ccworld_term::Rgb;

use super::super::fixed::{HALF, ONE, div, fx, hypot, mul, round};
use super::{Alpha, Canvas};

/// The biggest radius whose strengths are kept: lanterns and lamps are 2 to 6 pixels, and the
/// table of a radius takes `(2r + 1)^2` entries.
const KEPT_RADIUS: i32 = 16;
/// How many (radius, strength) pairs are kept; a pair asked for after that is worked out each
/// time, as it is for a radius past `KEPT_RADIUS`.
const KEPT_TABLES: usize = 16;

/// The strength at every offset of a square of side `2r + 1`, row by row; `None` past the radius.
type Table = Rc<[Option<Alpha>]>;

thread_local! {
    /// The tables built so far, by (radius, strength at the centre).
    static TABLES: RefCell<Vec<((i32, Alpha), Table)>> = const { RefCell::new(Vec::new()) };
}

/// The light `a` at the centre gives at offset `(dx, dy)` of a glow of `radius`: it falls with
/// the square of the distance and is `None` past the radius.
fn strength(offset: (i32, i32), radius: i32, a: Alpha) -> Option<Alpha> {
    let dist = hypot(fx(offset.0), fx(offset.1));
    if dist > fx(radius) {
        return None;
    }
    let reach = fx(radius.max(0)).saturating_add(HALF);
    let falloff = ONE - div(dist, reach);
    let strength = round(mul(fx(i32::from(a)), mul(falloff, falloff)));
    Some(Alpha::try_from(strength).unwrap_or(0))
}

/// The table of `radius` and `a`, built on first use; `None` when it is not one to keep.
fn table(radius: i32, a: Alpha) -> Option<Table> {
    if !(0..=KEPT_RADIUS).contains(&radius) {
        return None;
    }
    TABLES.with_borrow_mut(|tables| {
        if let Some((_, table)) = tables.iter().find(|(key, _)| *key == (radius, a)) {
            return Some(Rc::clone(table));
        }
        if tables.len() >= KEPT_TABLES {
            return None;
        }
        let table: Table = (-radius..=radius)
            .flat_map(|dy| (-radius..=radius).map(move |dx| strength((dx, dy), radius, a)))
            .collect();
        tables.push(((radius, a), Rc::clone(&table)));
        Some(table)
    })
}

impl Canvas {
    /// Adds light that fades from `a` at `at` to nothing past `radius` pixels. Only the
    /// pixels on the canvas are visited, so a huge radius costs no more than the canvas.
    pub fn glow(&mut self, at: (i32, i32), c: Rgb, radius: i32, a: Alpha) {
        let span = |at: i32, size: i32| {
            let lo = (-i64::from(radius)).max(-i64::from(at));
            let hi = i64::from(radius).min(i64::from(size) - 1 - i64::from(at));
            lo..=hi
        };
        let kept = table(radius, a);
        let side = i64::from(radius) * 2 + 1;
        for dy in span(at.1, self.h) {
            for dx in span(at.0, self.w) {
                let offset = (
                    i32::try_from(dx).unwrap_or(0),
                    i32::try_from(dy).unwrap_or(0),
                );
                let strength = match &kept {
                    Some(table) => {
                        usize::try_from((dy + i64::from(radius)) * side + dx + i64::from(radius))
                            .ok()
                            .and_then(|i| table.get(i).copied().flatten())
                    }
                    None => strength(offset, radius, a),
                };
                if let Some(strength) = strength {
                    self.add(at.0 + offset.0, at.1 + offset.1, c, strength);
                }
            }
        }
    }
}
