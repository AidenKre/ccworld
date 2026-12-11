//! Gallery entry for the sea router: routes drawn as thin lines over the harbour, one more a
//! frame, from both side edges and between the three zones.
//!
//! Must not know: how a route is found, only the `Route` corners `SeaGrid` gives.

use super::{Entry, Rgb, RgbFrame};
use crate::world::backdrop::{paint_skerries, paint_sky_and_sea};
use crate::world::canvas::Canvas;
use crate::world::fixed::Fx;
use crate::world::geo::{LandMask, View};
use crate::world::layout::{ANCHORAGE, CALM, FISHING, PIER, Slot};
use crate::world::route::{SAIL_EDGE_LEFT, SAIL_EDGE_RIGHT, SeaGrid};
use crate::world::shore::{paint_harbour, paint_snow};

/// Sailing in from the left edge.
const FROM_LEFT: Rgb = Rgb::new(255, 120, 90);
/// Sailing off at the right edge.
const TO_RIGHT: Rgb = Rgb::new(255, 220, 80);
/// Between two zones.
const BETWEEN: Rgb = Rgb::new(90, 240, 160);
/// Frames the finished picture is held for before the loop starts again.
pub(super) const HOLD: usize = 6;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "sea-routes",
        title: "Sea routes",
        what_it_shows: "The harbour at the coarse size with sea routes added one a frame: red \
            ones sail in from beyond the left edge to two berths, an anchorage slot and a \
            fishing slot, yellow ones sail off past the right edge from four such slots, and \
            green ones join the fishing grounds, the anchorage and the berths of both docks.",
        check: &[
            "no route crosses land, a pier, a wharf or the breakwater",
            "routes go round the island rather than through it",
            "routes reach the berths on both sides of the wharves and of the breakwater",
            "red and yellow routes start or end beyond the picture edge",
            "corners are few: a route runs straight wherever the water is open",
        ],
        fps: 2,
        scale: 3,
        frames,
    }]
}

/// One route to draw: from, to and its colour.
type Leg = ((Fx, Fx), (Fx, Fx), Rgb);

/// The routes, in the order they are added.
fn routes() -> Vec<Leg> {
    let at = |s: Slot| (s.x, s.y);
    let mut out = Vec::new();
    for s in [PIER[2], ANCHORAGE[2], FISHING[1], CALM[3]] {
        out.push(((SAIL_EDGE_LEFT, s.y), at(s), FROM_LEFT));
    }
    for s in [PIER[1], ANCHORAGE[1], FISHING[10], CALM[2]] {
        out.push((at(s), (SAIL_EDGE_RIGHT, s.y), TO_RIGHT));
    }
    for (a, b) in [
        (FISHING[3], PIER[3]),
        (FISHING[9], PIER[0]),
        (ANCHORAGE[8], CALM[1]),
        (FISHING[4], ANCHORAGE[7]),
        (CALM[0], FISHING[0]),
    ] {
        out.push((at(a), at(b), BETWEEN));
    }
    out
}

/// The harbour at the coarse size: sky, sea, land, skerries and harbour works.
fn harbour(view: &View) -> Canvas {
    let mask = LandMask::new(view);
    let mut c = Canvas::new(view.w, view.h);
    paint_sky_and_sea(&mut c, view, 0);
    paint_snow(&mut c, view, &mask);
    paint_skerries(&mut c, view, &mask);
    paint_harbour(&mut c, view, &mask);
    c
}

/// The canvas as one gallery frame.
fn frame(c: &Canvas) -> RgbFrame {
    RgbFrame {
        width: u16::try_from(c.width()).unwrap_or(0),
        height: u16::try_from(c.height()).unwrap_or(0),
        px: c.pixels().to_vec(),
    }
}

/// The bare harbour, then one more route a frame, then the whole picture held.
fn frames() -> Vec<RgbFrame> {
    let view = View::new(1);
    let grid = SeaGrid::new();
    let mut c = harbour(&view);
    let mut out = vec![frame(&c)];
    for (from, to, col) in routes() {
        let route = grid.route(from, to);
        for w in route.points().windows(2) {
            let (a, b) = (
                view.to_screen(w[0].0, w[0].1),
                view.to_screen(w[1].0, w[1].1),
            );
            c.line(a, b, col, 256);
        }
        out.push(frame(&c));
    }
    let last = frame(&c);
    out.extend((0..HOLD).map(|_| last.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::{BETWEEN, FROM_LEFT, HOLD, TO_RIGHT, entries, frames, harbour, routes};
    use crate::world::geo::View;
    use crate::world::route::SeaGrid;

    #[test]
    fn the_entry_is_named_sea_routes() {
        let e = entries();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].name, "sea-routes");
    }

    #[test]
    fn four_routes_from_each_edge_then_five_between_zones() {
        let r = routes();
        let kinds: Vec<_> = r.iter().map(|x| x.2).collect();
        assert_eq!(kinds[..4], [FROM_LEFT; 4]);
        assert_eq!(kinds[4..8], [TO_RIGHT; 4]);
        assert_eq!(kinds[8..], [BETWEEN; 5]);
        let grid = SeaGrid::new();
        assert!(r.iter().all(|&(a, b, _)| !grid.route(a, b).fallback()));
    }

    #[test]
    fn each_frame_adds_one_route_over_the_bare_harbour() {
        let f = frames();
        let n = routes().len();
        assert_eq!(f.len(), 1 + n + HOLD);
        let bare = harbour(&View::new(1));
        assert_eq!(f[0].px, bare.pixels());
        for i in 1..=n {
            assert_ne!(f[i - 1], f[i], "frame {i} adds a route");
            let changed = f[i].px.iter().zip(&f[i - 1].px).filter(|(a, b)| a != b);
            assert!(
                changed
                    .clone()
                    .all(|(p, _)| [FROM_LEFT, TO_RIGHT, BETWEEN].contains(p))
            );
        }
        assert_eq!(f[n], f[n + HOLD]);
        assert!(f[1].px.contains(&FROM_LEFT) && !f[1].px.contains(&TO_RIGHT));
    }
}
