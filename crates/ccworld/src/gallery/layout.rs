//! Gallery entry for the ship layout: five ships changing areas over the sea.
//!
//! Must not know: sessions or the real ship art; ships here are plain blocks.

use super::{Entry, Rgb, RgbFrame};
use crate::world::geo::{View, land};
use crate::world::layout::{ANCHORAGE, Area, FISHING, Layout, PIER, Slot};

/// Open water.
const SEA: Rgb = Rgb::new(10, 24, 44);
/// Land.
const SNOW: Rgb = Rgb::new(190, 205, 225);
/// A free slot, drawn as a faint dot.
const MARK: Rgb = Rgb::new(40, 64, 96);
/// One colour per ship, so a ship can be followed from frame to frame.
const HULLS: [Rgb; 5] = [
    Rgb::new(230, 90, 80),
    Rgb::new(240, 200, 70),
    Rgb::new(110, 220, 130),
    Rgb::new(90, 170, 255),
    Rgb::new(220, 120, 240),
];
/// The ships' ids.
const IDS: [&str; 5] = ["a", "b", "c", "d", "e"];
/// Frames each arrangement is shown for.
const HOLD: usize = 5;
/// Hull width in pixels.
const HULL_W: i32 = 9;
/// Hull height in pixels, above the waterline.
const HULL_H: i32 = 3;

/// What each ship wants in each arrangement; `None` keeps whatever it holds.
const STEPS: [[Option<Area>; 5]; 6] = [
    [None; 5],
    [None, Some(Area::Pier), None, None, None],
    [
        None,
        Some(Area::Pier),
        Some(Area::Fishing),
        Some(Area::Fishing),
        None,
    ],
    [None, Some(Area::Anchorage), None, None, Some(Area::Pier)],
    [None, None, None, Some(Area::Anchorage), Some(Area::Pier)],
    [Some(Area::Anchorage); 5],
];

/// The gallery entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "layout-slots",
        title: "Layout slots",
        what_it_shows: "Five ships over the harbour change area one after another: to the \
            pier, out to the fishing grounds and back to the anchorage.",
        check: &[
            "a ship that stays in its area keeps exactly the same spot in every frame",
            "a ship that changes area jumps straight to a spot in its new area, with no drift",
            "no ship ever lies in an area it was not sent to",
            "no two ships share a spot or overlap",
            "every ship lies on open water, never on the island",
            "a ship that is not told an area stays where it was",
        ],
        fps: 4,
        scale: 3,
        frames,
    }]
}

/// The sea and the island, with a dot at every slot.
fn backdrop(view: &View) -> Vec<Rgb> {
    let mut px = Vec::new();
    for y in 0..view.h {
        for x in 0..view.w {
            let (wx, wy) = view.to_world(x, y);
            px.push(if land(wx, wy).is_some() { SNOW } else { SEA });
        }
    }
    let w = usize::try_from(view.w).unwrap_or(0);
    for s in PIER.iter().chain(&ANCHORAGE).chain(&FISHING) {
        let (x, y) = view.to_screen(s.x, s.y);
        put(&mut px, view, w, (x, y), MARK);
    }
    px
}

/// Sets one pixel if it is on the picture.
fn put(px: &mut [Rgb], view: &View, w: usize, (x, y): (i32, i32), c: Rgb) {
    if (0..view.w).contains(&x)
        && (0..view.h).contains(&y)
        && let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y))
        && let Some(p) = px.get_mut(y * w + x)
    {
        *p = c;
    }
}

/// One frame: the backdrop with each placed ship as a block on its slot.
fn draw(base: &[Rgb], view: &View, placed: &[Option<Slot>]) -> RgbFrame {
    let mut px = base.to_vec();
    let w = usize::try_from(view.w).unwrap_or(0);
    for (slot, &hull) in placed.iter().zip(&HULLS) {
        let Some(s) = slot else { continue };
        let (x, y) = view.to_screen(s.x, s.y);
        for dy in 1 - HULL_H..=0 {
            for dx in -HULL_W / 2..=HULL_W / 2 {
                put(&mut px, view, w, (x + dx, y + dy), hull);
            }
        }
    }
    RgbFrame {
        width: u16::try_from(view.w).unwrap_or(0),
        height: u16::try_from(view.h).unwrap_or(0),
        px,
    }
}

/// Every arrangement, each held for `HOLD` frames.
fn frames() -> Vec<RgbFrame> {
    let view = View::new(1);
    let base = backdrop(&view);
    let mut layout = Layout::new();
    let mut out = Vec::new();
    for step in &STEPS {
        let ships: Vec<(&str, Option<Area>)> =
            IDS.iter().copied().zip(step.iter().copied()).collect();
        let placed = layout.place(&ships);
        out.extend((0..HOLD).map(|_| draw(&base, &view, &placed)));
    }
    out
}
