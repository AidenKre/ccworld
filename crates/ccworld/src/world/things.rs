//! Everything that stands on the land: pines, cottages, the church, the lighthouse, fish
//! racks, boats hauled out and the islet beacon, plus the lighthouse lamp, which is drawn on
//! its own every frame so it can turn into a red alarm light with a spinning beam.
//!
//! Must not know: sessions, files, cells, the land's shape beyond the mask it is given.

#[cfg(test)]
mod tests;

use ccworld_term::Rgb;

use super::canvas::{Alpha, Canvas, shade};
use super::fixed::{Fx, HALF, TAU, cos, fx, mul, sin};
use super::geo::{CHURCH, HOUSES, INK, LIGHT, LandMask, PINES, SHADOW, SNOW, View};

/// The lamp's glow colour at rest.
const LAMP_LIGHT: Rgb = Rgb::new(255, 230, 150);
/// The lantern glass.
const GOLD: Rgb = Rgb::new(255, 214, 110);
/// The inner lantern.
const LAMP_CORE: Rgb = Rgb::new(255, 252, 226);
/// Window light.
const AMBER: Rgb = Rgb::new(255, 196, 92);
/// The alarm's red.
const ALARM: Rgb = Rgb::new(255, 40, 30);
/// A shaft's half-width per pixel of reach in 1/256: tan 4 degrees.
const BEAM_SPREAD: i32 = 18;
/// A shaft's strongest light in 1/256, about 0.35 of full strength.
const BEAM_MAX: Alpha = 89;

/// The view and the land under it, for the things that must stand on land.
struct Ctx<'a> {
    /// The camera.
    view: &'a View,
    /// Which pixels are land.
    mask: &'a LandMask,
}

impl Ctx<'_> {
    /// A world length as a screen length of at least `lo`.
    fn z(&self, v: i32, lo: i32) -> i32 {
        self.view.len(fx(v), lo)
    }

    /// Whether the fine zoom is in use (it draws more detail).
    fn fine(&self) -> bool {
        self.view.k >= 2
    }
}

/// One thing to draw; sorted by screen row so nearer things cover farther ones.
#[derive(Clone, Copy)]
enum Thing {
    /// The lighthouse.
    Light,
    /// The fish racks.
    Racks,
    /// The boats hauled out.
    Hauled,
    /// The church.
    Church,
    /// The pine at this index of `PINES`.
    Pine(usize),
    /// The house at this index of `HOUSES`.
    House(usize),
}

/// Paints every thing that stands on land onto `c` and returns the lamp position, which
/// `paint_lamp` and the spotlight start from. Draws nothing of the lamp's light.
pub fn paint_things(c: &mut Canvas, view: &View, mask: &LandMask) -> (i32, i32) {
    let ctx = Ctx { view, mask };
    let at = |p: (Fx, Fx)| view.to_screen(p.0, p.1);
    let mut things = vec![
        (at(LIGHT).1, Thing::Light),
        (view.to_screen(fx(202), fx(89)).1, Thing::Racks),
        (view.to_screen(fx(127), fx(104)).1, Thing::Hauled),
        (at(CHURCH).1, Thing::Church),
    ];
    things.extend(
        PINES
            .iter()
            .enumerate()
            .map(|(i, p)| (at(*p).1, Thing::Pine(i))),
    );
    things.extend(
        HOUSES
            .iter()
            .enumerate()
            .map(|(i, h)| (at((h.x, h.y)).1, Thing::House(i))),
    );
    things.sort_by_key(|t| t.0);
    for (_, thing) in things {
        match thing {
            Thing::Light => lighthouse(c, &ctx),
            Thing::Racks => racks(c, &ctx),
            Thing::Hauled => hauled_out(c, &ctx),
            Thing::Church => {
                let (x, y) = at(CHURCH);
                church(c, &ctx, x, y);
            }
            Thing::Pine(i) => {
                if let Some(p) = PINES.get(i) {
                    let (x, y) = at(*p);
                    pine(c, &ctx, x, y);
                }
            }
            Thing::House(i) => {
                if let Some(h) = HOUSES.get(i) {
                    house(c, &ctx, at((h.x, h.y)), (h.w, h.wall));
                }
            }
        }
    }
    beacon(c, &ctx);
    lamp_position(view)
}

/// A pine: trunk, tiers of needles shaded to the right, snow on the left edges and the tip.
fn pine(c: &mut Canvas, ctx: &Ctx, x: i32, y: i32) {
    if !(ctx.mask.is_land(x, y) && ctx.mask.is_land(x, y - 2)) {
        return;
    }
    let tiers: &[i32] = if ctx.fine() {
        &[5, 3, 5, 3, 1]
    } else {
        &[3, 1]
    };
    let n = i32::try_from(tiers.len()).unwrap_or(0);
    c.hline(x + 1, x + 1 + n / 2 + 1, y + 1, SHADOW, 128);
    c.blend(x, y, Rgb::new(60, 42, 30), 256);
    for (i, w) in (0..).zip(tiers) {
        let yy = y - 1 - i;
        for xx in x - w / 2..=x + w / 2 {
            let needles = if xx > x {
                Rgb::new(18, 50, 42)
            } else {
                Rgb::new(26, 66, 52)
            };
            c.blend(xx, yy, needles, 256);
        }
        if *w > 1 {
            c.blend(x - w / 2, yy, Rgb::new(224, 234, 246), 256);
        }
    }
    c.blend(x, y - n - 1, Rgb::new(236, 242, 250), 256);
}

/// A cottage of world width `w0` and colour `wall` with its base at `(x, y)`: walls, snowy
/// roof, door, lit windows and a chimney with smoke.
fn house(c: &mut Canvas, ctx: &Ctx, (x, y): (i32, i32), (w0, wall): (Fx, Rgb)) {
    if !ctx.mask.is_land(x, y) {
        return;
    }
    let (w, wh, rh) = (ctx.view.len(w0, 4), ctx.z(4, 2), ctx.z(4, 2));
    c.hline(x + 2, x + w + 3, y + 1, SHADOW, 141);
    if ctx.fine() {
        c.hline(x + 3, x + w + 4, y + 2, SHADOW, 77);
    }
    for yy in y - wh + 1..=y {
        let face = shade(wall, if yy % 2 != 0 { 230 } else { 256 });
        c.hline(x, x + w - 1, yy, face, 256);
        let side = x + w + i32::from(ctx.fine());
        c.hline(x + w, side, yy - 1, shade(wall, 154), 256);
    }
    c.hline(x - 1, x + w, y - wh, Rgb::new(132, 148, 182), 256);
    for i in 0..rh {
        let yy = y - wh - 1 - i;
        c.hline(
            x - 1 + i / 2,
            x + w + i / 2,
            yy,
            Rgb::new(238, 244, 252),
            256,
        );
        c.hline(
            x + w - 2 + i / 2,
            x + w + 1 + i / 2,
            yy,
            Rgb::new(190, 206, 232),
            256,
        );
    }
    if ctx.fine() {
        c.rect(
            (x + w / 2, y - 1),
            (x + w / 2, y),
            Rgb::new(34, 24, 22),
            256,
        );
    }
    let mut lit = vec![x + 1];
    if w >= 6 {
        lit.push(x + w - 2);
    }
    if w >= 10 {
        lit.extend([x + w / 2 - 2, x + w / 2 + 2]);
    }
    for wx in lit {
        let wy = y - wh + 1 + i32::from(wh > 2);
        c.blend(wx, wy, GOLD, 256);
        c.glow((wx, wy), AMBER, ctx.z(4, 2), 82);
    }
    let (cx, top) = (x + w - 2, y - wh - rh);
    c.rect(
        (cx, top - ctx.z(2, 1)),
        (cx, top - 1),
        Rgb::new(44, 40, 46),
        256,
    );
    smoke(c, ctx, (cx, top));
}

/// Puffs of smoke rising to the right of a chimney whose top is at `(cx, top)`.
fn smoke(c: &mut Canvas, ctx: &Ctx, (cx, top): (i32, i32)) {
    const ALPHA: [Alpha; 6] = [77, 67, 56, 46, 36, 26];
    let puffs = if ctx.fine() { 6 } else { 3 };
    for (i, a) in (0..puffs).zip(ALPHA) {
        let r = if ctx.fine() {
            1 + i / 3
        } else {
            i32::from(i > 1)
        };
        let (x, y) = (
            cx + 1 + i * ctx.z(2, 1),
            top - ctx.z(4, 2) - i * ctx.z(2, 1),
        );
        c.disc((fx(x), fx(y)), fx(r), Rgb::new(150, 158, 176), a);
    }
}

/// The church: a white hall, a bell tower at its left and a spire.
fn church(c: &mut Canvas, ctx: &Ctx, x: i32, y: i32) {
    if !ctx.mask.is_land(x, y) {
        return;
    }
    house(c, ctx, (x, y), (fx(9), Rgb::new(210, 212, 220)));
    let (tw, th) = (ctx.z(3, 2), ctx.z(11, 5));
    c.rect((x - tw, y - th), (x - 1, y), Rgb::new(222, 224, 232), 256);
    c.rect((x - 1, y - th), (x - 1, y), Rgb::new(154, 160, 182), 256);
    let bell = (x - tw + (tw - 1) / 2, y - th + ctx.z(3, 1));
    c.blend(bell.0, bell.1, GOLD, 256);
    c.glow(bell, AMBER, ctx.z(3, 2), 77);
    for i in 0..ctx.z(6, 3) {
        let wide = 1.max(tw - i / 2 * 2);
        let left = x - tw + (tw - wide) / 2;
        c.hline(
            left,
            left + wide - 1,
            y - th - 1 - i,
            Rgb::new(62, 68, 90),
            256,
        );
        c.blend(left, y - th - 1 - i, Rgb::new(226, 234, 246), 256);
    }
}

/// The lantern's half width and its height.
fn lantern_size(view: &View) -> (i32, i32) {
    let w3 = view.len(fx(5), 3);
    (1.max(w3 / 2 + i32::from(view.k >= 2)), view.len(fx(4), 2))
}

/// The lamp: the lantern's middle row, above the tower and its gallery.
fn lamp_position(view: &View) -> (i32, i32) {
    let (x, y) = view.to_screen(LIGHT.0, LIGHT.1);
    let tall = view.len(fx(37), 1);
    let crenel = i32::from(view.k >= 2);
    (x, y - tall - 1 - crenel - lantern_size(view).1 / 2)
}

/// The lighthouse: shadow, banded tower, gallery and the lantern glass (unlit).
fn lighthouse(c: &mut Canvas, ctx: &Ctx) {
    let (x, y) = ctx.view.to_screen(LIGHT.0, LIGHT.1);
    let tall = ctx.z(37, 1);
    let (w1, w2, w3) = (ctx.z(8, 3), ctx.z(7, 3), ctx.z(5, 3));
    let band = ctx.z(5, 2);
    let centre = |x: i32, y: i32| (fx(x) + HALF, fx(y) + HALF);
    let shadow = [
        centre(x - w1 / 2, y),
        centre(x + w1 / 2, y),
        centre(x + ctx.z(26, 1), y + ctx.z(12, 1)),
        centre(x + ctx.z(22, 1), y + ctx.z(14, 1)),
    ];
    c.polygon(&shadow, Rgb::new(70, 90, 140), 70);
    c.hline(
        x - w1 / 2 - 2,
        x + w1 / 2 + 2,
        y + 1,
        Rgb::new(110, 118, 140),
        256,
    );
    if ctx.fine() {
        c.hline(x - 4, x + 4, y + 2, Rgb::new(78, 86, 108), 256);
    }
    for yy in y - tall..=y {
        let up = y - yy;
        let span = if 3 * up < tall {
            w1
        } else if 3 * up < 2 * tall {
            w2
        } else {
            w3
        };
        let left = x - span / 2;
        let red = ((yy - (y - tall)) / band) % 2 == 1;
        for xx in left..left + span {
            let col = if red {
                Rgb::new(200, 54, 54)
            } else {
                Rgb::new(238, 238, 242)
            };
            let dark = (span >= 4 && xx >= left + span - 2) || (span < 4 && xx == left + span - 1);
            let factor = if dark {
                179
            } else if xx == left {
                271
            } else {
                256
            };
            c.blend(xx, yy, shade(col, factor), 256);
        }
    }
    if ctx.fine() {
        c.blend(x, y - (tall * 6 + 5) / 10, INK, 256);
        c.rect((x - 1, y - ctx.z(2, 1)), (x, y), INK, 256);
    }
    top(c, ctx, (x, y - tall - 1), w3);
}

/// The gallery rail, lantern, roof and mast above a tower whose rail row is `g`.
fn top(c: &mut Canvas, ctx: &Ctx, (x, mut g): (i32, i32), w3: i32) {
    let half = w3 / 2 + 2;
    c.hline(x - half, x + half, g, INK, 256);
    if ctx.fine() {
        for xx in (x - half..=x + half).step_by(2) {
            c.blend(xx, g - 1, INK, 256);
        }
        g -= 1;
    }
    let (lw, lh) = lantern_size(ctx.view);
    c.rect((x - lw, g - lh), (x + lw, g - 1), GOLD, 256);
    let core = 0.max(lw - 2);
    c.rect((x - core, g - lh), (x + core, g - 1), LAMP_CORE, 256);
    let roof = g - lh - 1;
    let widths = if ctx.fine() {
        vec![lw + 1, lw - 1, lw - 2]
    } else {
        vec![lw + 1, lw - 1]
    };
    for (i, hw) in (0..).zip(widths) {
        if hw >= 0 {
            c.hline(x - hw, x + hw, roof - i, INK, 256);
        }
    }
    let (near, far) = if ctx.fine() { (3, 5) } else { (2, 3) };
    c.line((x, roof - near), (x, roof - far), INK, 256);
}

/// Two drying racks (one on the coarse view) with a bar of fish for every hour of catch.
fn racks(c: &mut Canvas, ctx: &Ctx) {
    let at = |wx, wy| ctx.view.to_screen(fx(wx), fx(wy));
    let rows: Vec<((i32, i32), i32, i32)> = if ctx.fine() {
        vec![(at(204, 83), 2, 9), (at(202, 89), 2, 9)]
    } else {
        vec![(at(203, 88), 1, 4)]
    };
    for (row, ((x0, yy), step, span)) in (0..).zip(rows) {
        if !ctx.mask.is_land(x0 + span, yy) {
            continue;
        }
        let hgt = ctx.z(7, 3);
        let right = x0 + 2 * span;
        c.hline(x0 + 2, right + 2, yy + 1, SHADOW, 115);
        for xx in [x0, x0 + span, right] {
            c.line((xx, yy - hgt), (xx, yy), Rgb::new(86, 66, 48), 256);
        }
        c.hline(x0 - 1, right + 1, yy - hgt, Rgb::new(112, 88, 62), 256);
        c.hline(x0 - 1, right + 1, yy - hgt - 1, SNOW, 218);
        for (i, h0) in (0..).zip([2, 4, 3, 6, 5, 3, 2, 1]) {
            let bx = x0 + 1 + i * step;
            let fish = if (i + row) % 2 == 1 {
                Rgb::new(208, 180, 136)
            } else {
                Rgb::new(170, 142, 104)
            };
            c.line((bx, yy - hgt + 1), (bx, yy - hgt + ctx.z(h0, 1)), fish, 256);
        }
    }
}

/// Three boats hauled onto the beach, hulls with snow in them.
fn hauled_out(c: &mut Canvas, ctx: &Ctx) {
    for (wx, wy) in [(121, 104), (127, 103), (160, 110)] {
        let (x, y) = ctx.view.to_screen(fx(wx), fx(wy));
        let n = ctx.z(6, 3);
        if ctx.mask.is_land(x, y) {
            c.hline(x, x + n - 1, y, Rgb::new(120, 84, 52), 256);
            c.hline(x + 1, x + n - 2, y - 1, SNOW, 256);
            c.hline(x + 1, x + n, y + 1, SHADOW, 128);
        }
    }
}

/// The red beacon on the south-west islet.
fn beacon(c: &mut Canvas, ctx: &Ctx) {
    let (x, y) = ctx.view.to_screen(fx(-44), fx(146));
    if !ctx.mask.is_land(x, y) {
        return;
    }
    let top = y - ctx.z(6, 3);
    c.rect((x, top), (x, y), Rgb::new(70, 74, 90), 256);
    c.blend(x, top - 1, Rgb::new(255, 80, 70), 256);
    c.glow((x, top - 1), Rgb::new(255, 60, 50), 4, 128);
}

/// Lights the lamp at `lamp` (from `paint_things`): a warm glow, or with `alarm` a steady
/// red lamp and two opposite red shafts that turn once every eight seconds of `t`, added
/// over the scene as light. It draws onto a fresh copy of the static layer each frame.
pub fn paint_lamp(c: &mut Canvas, view: &View, lamp: (i32, i32), alarm: bool, t: Fx) {
    let radius = view.len(fx(8), 4);
    if !alarm {
        c.glow(lamp, LAMP_LIGHT, radius, 141);
        return;
    }
    let (lw, lh) = lantern_size(view);
    let top = lamp.1 - lh / 2;
    c.rect((lamp.0 - lw, top), (lamp.0 + lw, top + lh - 1), ALARM, 256);
    c.glow(lamp, ALARM, radius, 160);
    let a = beam_angle(t);
    for d in [(sin(a), cos(a)), (-sin(a), -cos(a))] {
        paint_shaft(c, view, lamp, d);
    }
}

/// The beam's angle at `t`: one turn per eight seconds, so `t + 8 s` gives the same angle
/// exactly (`TAU / 8` is whole in `Fx`, and 8 s divides the scene clock's cycle).
fn beam_angle(t: Fx) -> Fx {
    mul(t, TAU / 8)
}

/// A flat-plane length as screen pixels down the picture: the vertical is squashed by the
/// spotlight pool's `ry / rx` (11 / 27), so the beam sweeps like a disc seen from the side.
fn squash(v: i32) -> i32 {
    v * 11 / 27
}

/// The reach of a shaft, in pixels: 0.4 of the view width.
fn beam_len(view: &View) -> i32 {
    view.w * 2 / 5
}

/// The screen boxes (min x, min y, max x, max y) of the two shafts at `t`, unclipped.
#[cfg(test)]
fn beam_boxes(view: &View, lamp: (i32, i32), t: Fx) -> [(i32, i32, i32, i32); 2] {
    let a = beam_angle(t);
    [(sin(a), cos(a)), (-sin(a), -cos(a))].map(|d| shaft_box(view, lamp, d))
}

/// The box around one shaft pointing along the flat-plane direction `(sin, cos)`: the lamp
/// and the two far corners of its cone.
fn shaft_box(view: &View, lamp: (i32, i32), (s, co): (Fx, Fx)) -> (i32, i32, i32, i32) {
    let len = i64::from(beam_len(view));
    let half = len * i64::from(BEAM_SPREAD) / 256 + i64::from(view.k);
    let corner = |sign: i64| {
        let x = (len * i64::from(co) - sign * half * i64::from(s)) / 256;
        let y = (len * i64::from(s) + sign * half * i64::from(co)) / 256;
        (
            lamp.0 + i32::try_from(x).unwrap_or(0),
            lamp.1 + squash(i32::try_from(y).unwrap_or(0)),
        )
    };
    let (p, q) = (corner(1), corner(-1));
    (
        lamp.0.min(p.0).min(q.0),
        lamp.1.min(p.1).min(q.1),
        lamp.0.max(p.0).max(q.0),
        lamp.1.max(p.1).max(q.1),
    )
}

/// Adds one red shaft from `lamp` along `(sin, cos)`, brightest at the lamp and on the axis,
/// fading to nothing at the end. Visits only the pixels of the shaft's box.
fn paint_shaft(c: &mut Canvas, view: &View, lamp: (i32, i32), (s, co): (Fx, Fx)) {
    let (x0, y0, x1, y1) = shaft_box(view, lamp, (s, co));
    let reach = i64::from(beam_len(view)) * 256;
    let (s, co) = (i64::from(s), i64::from(co));
    for y in y0.max(0)..=y1.min(c.height() - 1) {
        // Back to the flat plane, where the cone is straight.
        let dy = i64::from((y - lamp.1) * 27 / 11);
        for x in x0.max(0)..=x1.min(c.width() - 1) {
            let dx = i64::from(x - lamp.0);
            let along = dx * co + dy * s;
            let off = (dx * s - dy * co).abs();
            let wide = i64::from(view.k) * 256 + along * i64::from(BEAM_SPREAD) / 256;
            if along <= 0 || along >= reach || off >= wide {
                continue;
            }
            let across = (wide - off) * 256 / wide;
            let fade = (reach - along) * 256 / reach;
            let a = i64::from(BEAM_MAX) * across / 256 * fade / 256;
            c.add(x, y, ALARM, Alpha::try_from(a).unwrap_or(0));
        }
    }
}
