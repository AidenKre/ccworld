//! Gallery entry for the ship layout: five ships changing areas over the sea.
//!
//! Must not know: sessions or the real ship art; ships here are plain blocks.

use super::{Entry, Rgb, RgbFrame};
use crate::world::geo::{View, land_in};
use crate::world::layout::{ANCHORAGE, Area, CALM, FISHING, Layout, PIER, Slot};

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
pub(super) const HOLD: usize = 5;
/// Hull width in pixels.
const HULL_W: i32 = 9;
/// Hull height in pixels, above the waterline.
const HULL_H: i32 = 3;

/// What each ship wants in each arrangement; `None` keeps whatever it holds.
const STEPS: [[Option<Area>; 5]; 7] = [
    [None; 5],
    [None, Some(Area::Pier), None, None, None],
    [
        None,
        Some(Area::Pier),
        Some(Area::Fishing),
        Some(Area::Fishing),
        None,
    ],
    [None, Some(Area::Calm), None, None, Some(Area::Pier)],
    [None, None, None, Some(Area::Calm), Some(Area::Pier)],
    // All out and all back at once, so every ship ends on the number it began with.
    [Some(Area::Fishing); 5],
    [Some(Area::Calm); 5],
];

/// The gallery entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "layout-slots",
        title: "Layout slots",
        what_it_shows: "Five ships over the harbour change area one after another: to the \
            pier, out to the fishing grounds and back to the anchorage.",
        check: &[
            "the first ships of an area lie spread round the island, not bunched on one side",
            "when a ship leaves a dock or the anchorage at most one other ship there moves, into \
                its spot; when one leaves the fishing grounds none does",
            "no two ships share a spot",
            "a ship that changes area jumps straight to a spot in its new area, with no drift",
            "no ship lies in an area it was not sent to, nor on the small island",
            "the slot dots form four rows (the south fishing dots a little north of theirs), with open water between fishing grounds and the rest",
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
            px.push(if land_in(view, wx, wy).is_some() {
                SNOW
            } else {
                SEA
            });
        }
    }
    let w = usize::try_from(view.w).unwrap_or(0);
    for s in PIER.iter().chain(&CALM).chain(&ANCHORAGE).chain(&FISHING) {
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
            for dx in 0..HULL_W {
                put(&mut px, view, w, (x - HULL_W / 2 + dx, y + dy), hull);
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

#[cfg(test)]
mod tests {
    use super::{
        HOLD, HULL_H, HULL_W, HULLS, MARK, SEA, SNOW, STEPS, backdrop, draw, entries, frames, put,
    };
    use crate::gallery::Rgb;
    use crate::world::fixed::fx;
    use crate::world::geo::View;
    use crate::world::layout::{FISHING, Slot};

    fn at(px: &[Rgb], view: &View, (x, y): (i32, i32)) -> Rgb {
        px[usize::try_from(y * view.w + x).unwrap_or(0)]
    }

    #[test]
    fn the_entry_is_named_layout_slots() {
        let e = entries();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].name, "layout-slots");
    }

    #[test]
    fn put_writes_one_pixel_at_its_row_and_column() {
        let view = View::new(1);
        let mut px = vec![SEA; usize::try_from(view.w * view.h).unwrap_or(0)];
        let w = usize::try_from(view.w).unwrap_or(0);
        put(&mut px, &view, w, (5, 3), MARK);
        put(&mut px, &view, w, (-1, 3), SNOW);
        put(&mut px, &view, w, (view.w, 3), SNOW);
        assert_eq!(px.iter().filter(|&&p| p != SEA).count(), 1);
        assert_eq!(at(&px, &view, (5, 3)), MARK);
    }

    #[test]
    fn a_ship_is_a_block_on_its_waterline() {
        let view = View::new(1);
        let base = vec![SEA; usize::try_from(view.w * view.h).unwrap_or(0)];
        let s = Slot {
            x: fx(100),
            y: fx(60),
            mirror: false,
            label_above: false,
            row: fx(60),
        };
        let frame = draw(&base, &view, &[None, Some(s)]);
        let (x, y) = view.to_screen(s.x, s.y);
        let on: Vec<(i32, i32)> = (0..view.h)
            .flat_map(|j| (0..view.w).map(move |i| (i, j)))
            .filter(|&p| at(&frame.px, &view, p) == HULLS[1])
            .collect();
        assert_eq!(on.len(), usize::try_from(HULL_W * HULL_H).unwrap_or(0));
        assert_eq!(on.iter().map(|p| p.0).min(), Some(x - HULL_W / 2));
        assert_eq!(on.iter().map(|p| p.0).max(), Some(x + HULL_W / 2));
        assert_eq!(on.iter().map(|p| p.1).min(), Some(y - HULL_H + 1));
        assert_eq!(on.iter().map(|p| p.1).max(), Some(y));
    }

    #[test]
    fn the_backdrop_marks_slots_on_sea_beside_the_island() {
        let view = View::new(1);
        let px = backdrop(&view);
        let (x, y) = view.to_screen(FISHING[0].x, FISHING[0].y);
        assert_eq!(at(&px, &view, (x, y)), MARK);
        assert!(px.contains(&SNOW));
        assert_eq!(at(&px, &view, (0, 0)), SEA);
    }

    #[test]
    fn every_arrangement_is_held_for_the_same_frames() {
        let f = frames();
        assert_eq!(f.len(), STEPS.len() * HOLD);
        assert_eq!(f[0], f[HOLD - 1]);
        assert_ne!(f[HOLD - 1], f[HOLD]);
    }
}
