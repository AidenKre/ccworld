//! Gallery entries for the scraps of net at the sterns of ships whose sessions edited one file:
//! the whole screen while three pairs come and go, and the scraps close up in every dye.
//!
//! Must not know: how a scrap is drawn, or when two edits clash.

use super::compose::{CELL, COLS, FPS, NOW_MS, ROWS, WARM_MS, fleet, session};
use super::raster::composed;
use super::{Entry, Rgb, RgbFrame};
use crate::model::types::{Activity, BlockReason, CacheClock, Clash, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fixed::secs;
use crate::world::fleet_draw::{ShipDraw, paint_fleet};
use crate::world::geo::View;
use crate::world::scrap;
use crate::world::ship::{Rig, Sails, ShipLook};

/// Frames of the harbour's story.
const FRAMES: u64 = 60;
/// The pairs: both sessions, the number of their tangle, the frame their clash begins in and
/// the frame it is over in.
const PAIRS: [(&str, &str, u32, u64, u64); 3] = [
    ("api", "docs", 0, 5, 45),
    ("asks", "ui", 1, 12, 55),
    ("cold", "burns", 2, 20, 38),
];

/// Frames of the close-up: one second without nets, two with them, one without.
const CLOSE_FRAMES: u64 = 20;
/// The close-up's size in pixels.
const CLOSE: (i32, i32) = (230, 104);

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "crossed-nets",
            title: "Crossed nets",
            what_it_shows: "The whole screen at 136 x 40 cells while three pairs of sessions \
                have each edited one file: api at sea and docs at the gray dock, then asks at a \
                wharf and ui, which has two agents out, then cold in its crystal and burns. A \
                scrap of net with corks hangs at both sterns of a pair, and goes when the clash \
                is over: first from the last pair, then the first, then the second.",
            check: &[
                "both ships of a pair have corks of one colour, and the three pairs of three colours",
                "a scrap lies at its own ship's stern and is not taken for a neighbour's",
                "a pair's colour stays while the other pairs come and go",
                "no scrap lies over a label, a dory, a flag or the corners of the selection",
                "web and ops, which share no file, have no net",
            ],
            fps: 5,
            scale: 1,
            frames: harbour,
        },
        Entry {
            name: "crossed-nets-close",
            title: "Crossed nets close up",
            what_it_shows: "The four dyes and undyed cork, on ships facing right above and left \
                below: large on dark water, and in the lowest row at the size a window shows \
                them, on dark water and on ice. The nets are there for the two middle seconds.",
            check: &[
                "torn twine hangs from three cork floats and drags in the water",
                "the five corks are told apart, on water and on ice",
                "the hull, its ports and its lantern lie before the net and none is hidden",
                "a ship facing left is the mirror of one facing right",
            ],
            fps: 5,
            scale: 4,
            frames: close,
        },
    ]
}

/// The clashes of frame `i`, by the session told.
fn clashes(i: u64) -> impl Iterator<Item = (String, Clash)> {
    let now = PAIRS.into_iter().filter(move |p| (p.3..p.4).contains(&i));
    now.flat_map(|(a, b, tangle, from, until)| {
        [(a, b), (b, a)].map(|(own, other)| {
            let clash = Clash {
                other: other.to_owned(),
                file: "routes.rs".to_owned(),
                at_ms: NOW_MS + from * 1000 / FPS,
                until_ms: NOW_MS + until * 1000 / FPS,
                weak: false,
                tangle,
            };
            (own.to_owned(), clash)
        })
    })
}

/// The fleet at frame `i`.
fn view(i: u64) -> FleetView {
    let since_ms = NOW_MS - 60_000;
    let asks = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms,
    };
    let burns = Activity::Error {
        message: "server_error".to_owned(),
        since_ms,
    };
    let cold = Session {
        cache: Some(CacheClock {
            sent_ms: NOW_MS - 3_600_000,
            lifetime_ms: 3_600_000,
            tokens: 180_000,
        }),
        ..session("cold", "opus", Activity::Anchored { since_ms })
    };
    let ui = Session {
        subagents: 2,
        ..session("ui", "sonnet", Activity::Working)
    };
    FleetView {
        clashes: clashes(i).collect(),
        ..fleet(vec![
            session("api", "opus", Activity::Working),
            session("web", "haiku", Activity::Working),
            ui,
            session("ops", "opus", Activity::Done { since_ms }),
            session("docs", "sonnet", Activity::Done { since_ms }),
            cold,
            session("asks", "opus", asks),
            session("burns", "haiku", burns),
        ])
    }
}

/// The harbour's story, on a terminal that lays pictures over its cells.
fn harbour() -> Vec<RgbFrame> {
    let mut composer = Composer::new();
    composer.set_pictures(true);
    let warm = WARM_MS * FPS / 1000;
    let mut out = Vec::new();
    for n in 0..warm + FRAMES {
        let (i, t_ms) = (n.saturating_sub(warm), n * 1000 / FPS);
        let view = view(i);
        let input = ComposeInput {
            view: &view,
            selected: Some("api"),
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms - WARM_MS,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        let frame = composer.compose(&input, COLS, ROWS);
        if n >= warm {
            out.push(composed(&mut composer, &frame, CELL.0, CELL.1));
        }
    }
    out
}

/// Whether the ships of the close-up's frame `i` trail their nets.
fn netted(i: u64) -> bool {
    (FPS..3 * FPS).contains(&i)
}

/// A brig at `(x, y)` on the canvas of `view` that trails net number `n`, or none.
fn brig(view: &View, (x, y): (i32, i32), mirror: bool, n: Option<u32>) -> ShipDraw {
    let (x, y) = view.to_world(x, y);
    ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: Sails::Furled,
            ports_lit: 150,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: 5,
        },
        x,
        y,
        mirror,
        wake: false,
        cable: false,
        phase: 0,
        key: 5,
        fx: ShipFx {
            corks: n.map(scrap::corks),
            ..ShipFx::default()
        },
    }
}

/// The close-up's frames.
fn close() -> Vec<RgbFrame> {
    let (large, small) = (View::new(2), View::new(1));
    let (w, h) = CLOSE;
    let sea = [(0, Rgb::new(18, 36, 66)), (256, Rgb::new(12, 26, 50))];
    (0..CLOSE_FRAMES)
        .map(|i| {
            let mut canvas = Canvas::new(w, h);
            canvas.vgrad(0, h, &sea);
            canvas.rect((w / 2, 78), (w - 1, h - 1), Rgb::new(196, 212, 228), 256);
            let row = |view: &View, left: i32, step: i32, y: i32, mirror: bool| {
                (0..5)
                    .map(|n| {
                        let x = left + step * i32::try_from(n).unwrap_or(0);
                        brig(view, (x, y), mirror, netted(i).then_some(n))
                    })
                    .collect::<Vec<_>>()
            };
            let mut ships = row(&large, 24, 44, 32, false);
            ships.extend(row(&large, 24, 44, 68, true));
            paint_fleet(&mut canvas, &large, &ships, secs(i * 1000 / FPS));
            let mut ships = row(&small, 14, 22, 96, false);
            ships.extend(row(&small, w / 2 + 14, 22, 96, false));
            paint_fleet(&mut canvas, &small, &ships, secs(i * 1000 / FPS));
            RgbFrame {
                width: u16::try_from(w).unwrap_or(0),
                height: u16::try_from(h).unwrap_or(0),
                px: canvas.pixels().to_vec(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// The sessions told of a clash in frame `i`, by the number of its tangle.
    fn told(i: u64) -> BTreeSet<(u32, String)> {
        clashes(i).map(|(id, c)| (c.tangle, id)).collect()
    }

    fn pairs(of: &[(u32, [&str; 2])]) -> BTreeSet<(u32, String)> {
        let ids = |(n, ids): &(u32, [&str; 2])| ids.map(|id| (*n, id.to_owned()));
        of.iter().flat_map(ids).collect()
    }

    #[test]
    fn the_three_pairs_come_one_after_another_and_go_in_another_order() {
        let (first, second, third) = (
            (0, ["api", "docs"]),
            (1, ["asks", "ui"]),
            (2, ["cold", "burns"]),
        );
        for (from, until, want) in [
            (0, 5, vec![]),
            (5, 12, vec![first]),
            (12, 20, vec![first, second]),
            (20, 38, vec![first, second, third]),
            (38, 45, vec![first, second]),
            (45, 55, vec![second]),
            (55, FRAMES, vec![]),
        ] {
            assert_eq!(told(from), pairs(&want), "frame {from}");
            assert_eq!(told(until - 1), pairs(&want), "frame {}", until - 1);
        }
    }

    #[test]
    fn every_session_of_the_story_that_clashes_has_a_ship() {
        let view = view(25);
        assert_eq!(view.clashes.len(), 6);
        assert!(
            view.clashes
                .values()
                .all(|c| view.session(&c.other).is_some())
        );
    }

    #[test]
    fn the_harbour_is_the_whole_screen_for_twelve_seconds() {
        let frames = harbour();
        assert_eq!(frames.len(), 60);
        assert_eq!((frames[0].width, frames[0].height), (816, 320));
    }

    #[test]
    fn the_close_up_shows_every_cork_in_its_two_middle_seconds_only() {
        let frames = close();
        assert_eq!(frames.len(), 20);
        let has = |f: &RgbFrame, n| f.px.contains(&scrap::corks(n));
        for (i, f) in frames.iter().enumerate() {
            for n in 0..5 {
                assert_eq!(has(f, n), (5..15).contains(&i), "frame {i}, net {n}");
            }
        }
    }
}
