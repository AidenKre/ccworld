//! The ship's rigging: masts, yards, sails, flags and the masthead lantern.
//!
//! Must not know: the hull or the deck, beyond where the masts stand.

use super::{
    CANVAS, Dims, Halyard, PENNANT, ROPE, Rig, SNOW, Sails, ShipLook, WOOD, flag, pct, pt, slack,
};
use crate::world::canvas::shade;
use crate::world::fixed::{Fx, ONE, div, mul, pow_unit, sin};
use crate::world::sprite::Sprite;

/// The masts, the bowsprit and the rigging between them.
pub(super) fn masts(sp: &mut Sprite, d: &Dims) {
    let (bx, by) = (d.sx + d.l - 1, d.cy - super::lift(d.l, ONE));
    sp.line((bx, by), d.tip, WOOD);
    let tall = d.tallest();
    if d.l >= 18 {
        sp.line((tall.x, tall.top), d.tip, ROPE);
        sp.line((tall.x, tall.top), (d.sx, d.far_at(d.sx)), ROPE);
    }
    for m in &d.masts {
        sp.line((m.x, m.base), (m.x, m.top), WOOD);
    }
}

/// One square sail: a trapezoid `half` wide at the top, one wider at the foot, belly to the bow.
fn sail(sp: &mut Sprite, d: &Dims, (mx, yt, yb): (i32, i32, i32), half: i32, tone: Fx) {
    let bulge = if d.l >= 18 { pct(d.l, 3).max(1) } else { 0 };
    let den = (yb - yt).max(1);
    for y in yt..=yb {
        let k = y - yt;
        let reach = half + i32::from(2 * k >= den);
        let belly = (bulge * 8 * k * (den - k) + den * den) / (2 * den * den);
        let x0 = mx - reach + belly;
        let span = (2 * reach).max(1);
        for x in x0..=mx + reach + belly {
            let mut shine = if d.l >= 30 {
                let along = div(x - x0, span);
                let arg = (mul(along, 159) + 31).min(ONE);
                let wave = pow_unit(sin(mul(arg, 804)), 384);
                let lit = 169 + mul(107, wave);
                if (x - mx).rem_euclid(4) == 0 {
                    mul(lit, 241)
                } else {
                    lit
                }
            } else if 4 * (x - x0) < span {
                195
            } else if 100 * (x - x0) > 85 * span {
                269
            } else {
                ONE
            };
            if y == yb && yb > yt {
                shine = mul(shine, 205);
            }
            sp.put(x, y, shade(CANVAS, mul(shine, tone)));
        }
    }
}

/// A fore-and-aft sail hanging aft of a mast: `(mx, y1, y2)` are the mast column, the top and
/// the foot, `w` how far aft the foot reaches. Shaded like the square sails: the half by the
/// mast lit, the leech in shadow, a darker foot; and it hangs from a wooden gaff.
fn fore_and_aft(sp: &mut Sprite, (mx, y1, y2): (i32, i32, i32), w: i32) {
    let quad = [
        pt(mx - 1, y1),
        pt(mx - w, y1 + 2),
        pt(mx - w - 1, y2),
        pt(mx - 1, y2),
    ];
    sp.polygon(&quad, shade(CANVAS, 200));
    let mid = mx - (w / 2).max(1);
    let lit = [
        pt(mx - 1, y1 + 1),
        pt(mid, y1 + 2),
        pt(mid, y2),
        pt(mx - 1, y2),
    ];
    sp.polygon(&lit, shade(CANVAS, 240));
    if y2 > y1 + 2 {
        sp.line((mx - w - 1, y2), (mx - 1, y2), shade(CANVAS, 176));
    }
    sp.line((mx - 1, y1), (mx - w, y1 + 2), WOOD);
}

/// The sail of `fore_and_aft` with no wind in it: it hangs from the same gaff, to the foot by
/// the mast and half as far down at the gaff's end.
fn fore_and_aft_slack(sp: &mut Sprite, (mx, y1, y2): (i32, i32, i32), w: i32) {
    let end = y1 + 2;
    slack::hang(
        sp,
        (mx - 1, y1 + 1, y2),
        (mx - w, end + 1, i32::midpoint(end, y2)),
    );
    sp.line((mx - 1, y1), (mx - w, end), WOOD);
}

/// The sloop's gaff mainsail: set in full, slack between its spars, reefed to its lower part
/// or furled on its boom.
fn mainsail(sp: &mut Sprite, d: &Dims, state: Sails) {
    let m = &d.masts[0];
    let hgt = m.base - m.top;
    let foot = d.far_at(m.x) - 2;
    let w = pct(d.l, 34).max(3);
    // The boom, under the foot in every state: without it a furled sail floats over the deck.
    let boom = |sp: &mut Sprite| sp.line((m.x - w - 1, foot + 1), (m.x - 1, foot + 1), WOOD);
    match state {
        Sails::Set => fore_and_aft(sp, (m.x, m.top + pct(hgt, 14), foot), w),
        Sails::Slack => {
            let gaff = m.top + pct(hgt, 14);
            boom(sp);
            slack::mainsail(sp, (m.x, gaff, foot), w);
            sp.line((m.x - 1, gaff), (m.x - w, gaff + 2), WOOD);
            return;
        }
        Sails::Half => fore_and_aft(sp, (m.x, m.top + pct(hgt, 46), foot), w),
        Sails::Furled => sp.line((m.x - w, foot), (m.x - 1, foot), shade(CANVAS, 225)),
    }
    boom(sp);
}

/// The closest another mast stands to `m`, in columns; the room its yards must share.
fn room(d: &Dims, mx: i32) -> i32 {
    let gap = d.masts.iter().map(|o| (o.x - mx).abs()).filter(|&g| g > 0);
    gap.min().unwrap_or(i32::MAX)
}

/// A square sail with no wind in it, `half` wide to each side: longest at the mast, half as
/// long at the yard's ends.
fn square_slack(sp: &mut Sprite, (mx, top, foot): (i32, i32, i32), half: i32) {
    for side in [-half, half] {
        let end = (mx + side, top, i32::midpoint(top, foot));
        slack::hang(sp, (mx, top, foot), end);
    }
}

/// The yards and square sails of mast `i`, no wider than the room beside it allows, so that
/// sea shows between the stacks of sail.
fn square_sails(sp: &mut Sprite, d: &Dims, i: usize, state: Sails) {
    let m = &d.masts[i];
    let hgt = m.base - m.top;
    let (props, widths): (&[i32], &[i32]) = if hgt >= 18 {
        (&[25, 33, 42], &[20, 27, 34])
    } else {
        (&[42, 58], &[24, 34])
    };
    let tone = [220, 256, 238][i % 3];
    let reach = (room(d, m.x) / 2 - 2).max(1);
    let mizzen = d.rig == Rig::Ship && i == 0;
    // The sails of a mast this short are two rows each, too low to show a fold. Slack, they
    // hang as one cloth over the yard between them, or they would read as furled.
    let low = hgt < 14 && !mizzen;
    let first = m.top + if hgt >= 10 { 2 } else { 1 };
    let mut y = first;
    let zone = d.far_at(m.x) - 2 - y;
    for (k, (&p, &w)) in props.iter().zip(widths).enumerate() {
        let sh = pct(zone, p).max(2);
        let half = pct(hgt, w).max(1).min(reach);
        let skipped = mizzen && k + 1 == props.len();
        let want = !skipped && (state == Sails::Set || (state == Sails::Half && k == 0));
        sp.line((m.x - half - 1, y), (m.x + half + 1, y), WOOD);
        for x in m.x - half - 1..m.x + half + 2 {
            if x.rem_euclid(4) != 0 {
                sp.put(x, y - 1, SNOW);
            }
        }
        if want {
            sail(sp, d, (m.x, y + 1, y + sh - 1), half, tone);
        } else if !skipped && state == Sails::Slack && !low {
            square_slack(sp, (m.x, y + 1, y + sh - 1), half);
        } else if !skipped {
            sp.line((m.x - half, y + 1), (m.x + half, y + 1), shade(CANVAS, 225));
        }
        y += sh + 1;
    }
    if state == Sails::Slack && low {
        square_slack(sp, (m.x, first + 1, y - 1), reach);
    }
    if mizzen && state != Sails::Furled {
        spanker(sp, d, state);
    }
}

/// The three-master's gaff sail aft of its mizzen, the first mast: slack or full.
fn spanker(sp: &mut Sprite, d: &Dims, state: Sails) {
    let m = &d.masts[0];
    let y1 = m.base - pct(m.base - m.top, 55);
    let (at, w) = ((m.x, y1, d.far_at(m.x) - 2), pct(d.l, 15));
    if state == Sails::Slack {
        fore_and_aft_slack(sp, at, w);
    } else {
        fore_and_aft(sp, at, w);
    }
}

/// Square sails or the gaff mainsail, and the jib unless furled. The jib goes on first, so
/// the foremast's square sails stand whole in front of it and are not cut off at the mast.
pub(super) fn sails(sp: &mut Sprite, d: &Dims, state: Sails) {
    match state {
        Sails::Set | Sails::Half => jib(sp, d),
        Sails::Slack => jib_slack(sp, d),
        Sails::Furled => {}
    }
    if d.rig == Rig::Sloop {
        mainsail(sp, d, state);
    } else {
        for i in 0..d.masts.len() {
            square_sails(sp, d, i, state);
        }
    }
}

/// The triangular sail between the foremast and the bowsprit.
fn jib(sp: &mut Sprite, d: &Dims) {
    let Some(m) = d.masts.last() else { return };
    let fh = m.base - m.top;
    let (tx, ty) = d.tip;
    let tri = [
        pt(m.x + 1, m.top + pct(fh, 15)),
        pt(tx - 1, ty),
        pt(m.x + 1, m.base - pct(fh, 40)),
    ];
    sp.polygon(&tri, shade(CANVAS, 230));
    if d.l >= 18 {
        let seam = (m.x + 1, m.top + pct(fh, 36));
        sp.line(seam, (tx - 1, ty), shade(CANVAS, 159));
    }
}

/// The jib with no wind in it. A sloop's stays on its stay and droops from it to just above the
/// deck; another rig's has slid together down its stay and hangs by the foremast.
fn jib_slack(sp: &mut Sprite, d: &Dims) {
    let Some(m) = d.masts.last() else { return };
    if d.rig == Rig::Sloop {
        let head = (m.x + 1, m.top + pct(m.base - m.top, 15));
        slack::foresail(sp, head, (d.tip.0 - 1, d.tip.1), d.far_at(head.0) - 1);
        return;
    }
    let (fh, reach) = (m.base - m.top, (d.tip.0 - m.x) / 3);
    let (top, foot) = (m.top + pct(fh, 15), m.base - pct(fh, 40));
    let down = top + (d.tip.1 - top) / 3;
    slack::hang(
        sp,
        (m.x + 1, top, foot),
        (m.x + 1 + reach, down, i32::midpoint(down, foot)),
    );
}

/// Where the signal flag runs: up the foremast from the deck to a staff above the masthead.
/// The staff is as long as the room above the mast allows, less a row for the cloth's swing.
pub(super) fn halyard(d: &Dims) -> Halyard {
    let fore = d.masts.last().unwrap_or(&d.masts[0]);
    let (_, high) = flag::size(d.l);
    Halyard {
        x: fore.x,
        mast_top: fore.top,
        top: (fore.top - high).max(1),
        deck: fore.base - high,
    }
}

/// The pennant, the signal flag at the top of its halyard when `flown`, and the masthead
/// lantern; returns the lantern's point. The lantern is 2 by 2 on long hulls so it reads as a
/// light and not as the stern lantern. A ship whose only mast carries the signal flag strikes
/// its pennant, flown or not: the two would lie on each other.
pub(super) fn flags(sp: &mut Sprite, d: &Dims, look: &ShipLook, flown: bool) -> Option<(i32, i32)> {
    let tall = d.tallest();
    let run = halyard(d);
    if look.flag.is_none() || run.x != tall.x {
        for k in 1..(d.l / 7).max(3) {
            sp.put(tall.x + k, tall.top + (k / 2) % 2, PENNANT);
        }
    }
    if let Some(c) = look.flag.filter(|_| flown) {
        let put = &mut |x, y, c| sp.put(x, y, c);
        flag::staff(put, run.x, run.top, run.mast_top);
        flag::cloth(put, (run.x, run.top), 1, d.l, c, 0);
    }
    let c = look.masthead?;
    let big = i32::from(d.l >= 28);
    for dy in 0..=big {
        for dx in 0..=big {
            sp.put(tall.x + dx, tall.top - 1 - dy, c);
        }
    }
    Some((tall.x, tall.top - 1))
}
