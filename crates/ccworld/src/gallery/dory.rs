//! Gallery entries for dories: a working ship's subagents come and go, and the ship sails off,
//! at the fine zoom and at the coarse one a real window shows; and ships berthed at the island
//! lower dories among its breakwater, piers and wharves, in the whole window.
//!
//! Must not know: where the subagent count comes from.

use crate::ui::text::LocalTime;
use ccworld_term::{Frame, Rgb};

use super::compose::{CELL, COLS, FPS, NOW_MS, ROWS, WARM_MS, fleet, session, warmed};
use super::raster::composed;
use super::{Entry, RgbFrame};
use crate::model::types::{Activity, BlockReason, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::world::canvas::Canvas;
use crate::world::dory::{Crews, paint_dory};
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{Rig, Sails, ShipLook};

/// Milliseconds between frames: the main loop's five a second.
const FRAME_MS: u64 = 200;
/// The subagent counts in turn and the frame each begins at: none, three, twelve, one, none,
/// three again just before the ship sails.
const COUNTS: [(u64, u32); 6] = [(0, 0), (5, 3), (30, 12), (60, 1), (90, 0), (105, 3)];
/// The frame the ship casts off.
const SAIL_FROM: u64 = 120;
/// Frames in all: 6 s of sailing.
const FRAMES: u64 = 150;
/// The ship's world x at rest.
const REST: i32 = 170;
/// The ship's world x at the end of its voyage.
const AWAY: i32 = 330;
/// The ship's row in world units: south of the island, close enough to its piers that some spots fall on land.
const LANE: i32 = 146;

/// The subagents of each berthed ship in turn, and the frame each count begins at: none, then
/// six across the four ships (the fleet's cap), then none again so every dory rows home.
const BERTH_COUNTS: [(u64, [u32; 4]); 3] = [(0, [0; 4]), (3, [2, 2, 1, 1]), (33, [0; 4])];
/// Frames of the berths entry: the last dory is aboard two seconds after the count falls.
const BERTH_FRAMES: u64 = 46;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "dories-at-berths",
            title: "Dories at the berths",
            what_it_shows: "The whole screen at 136 x 40 cells while four ships wait at the \
                island's berths, by the breakwater, the finger piers and the wharves: their \
                subagents start, six dories are lowered, fish, and row home when the subagents \
                end.",
            check: &[
                "no dory is ever drawn over the land, the quay, the breakwater, a pier or a wharf, while it rows or while it fishes",
                "a dory whose usual place is blocked fishes on open water beside its ship instead, without touching the ship or another dory",
                "a dory rows round an obstacle between its ship and its spot, never through it, and never blinks out half-way",
                "the dories of a ship out in open water sit where they always did",
            ],
            fps: 5,
            scale: 1,
            frames: berth_frames,
        },
        Entry {
            name: "dories",
            title: "Dories",
            what_it_shows: "A working ship near the island with one dory per live subagent: none, \
            then three, twelve, one, none, then three again, and the ship sails off with its \
            dories out. Above, the fine picture; below, the picture of a 136 x 40 window, \
            enlarged to the same size.",
            check: &[
                "there is one dory for each subagent, never more than six across the fleet",
                "each dory is a small boat with a pale sail, a dark mast and a bright warm lantern at its bow, easy to tell from the ship, the snow and the water, in both pictures",
                "a dory is lowered from the farthest reach of the ship's bowsprit or stern on its own side and rows out; when a subagent ends, one rows back and is hauled aboard",
                "the dories fish close round their ship, drift a little, never touch each other or the hull, and never sit on land",
                "no dories are drawn while the ship sails",
            ],
            fps: 5,
            scale: 3,
            frames,
        },
    ]
}

/// The four berthed ships at frame `i`, each waiting for a permission, with their subagents.
fn berth_view(i: u64) -> FleetView {
    let counts = BERTH_COUNTS
        .iter()
        .rev()
        .find(|(from, _)| i >= *from)
        .map_or([0; 4], |(_, n)| *n);
    let blocked = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms: NOW_MS - 60_000,
    };
    let ships = ["api", "web", "docs", "ops"]
        .iter()
        .zip(["opus", "sonnet", "haiku", "opus"])
        .zip(counts)
        .map(|((id, model), subagents)| Session {
            subagents,
            ..session(id, model, blocked.clone())
        })
        .collect();
    fleet(ships)
}

/// Frame `i` of the berths entry, over a composer that has drawn the ones before it.
fn berth_story(composer: &mut Composer, i: u64) -> Frame {
    let t = i * 1000 / FPS;
    let view = berth_view(i);
    let input = ComposeInput {
        view: &view,
        selected: None,
        rename: None,
        notices: &[],
        now_ms: NOW_MS + t,
        local: LocalTime::utc(),
        t_ms: WARM_MS + t,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
    };
    composer.compose(&input, COLS, ROWS)
}

/// The whole berths story, in the whole window.
fn berth_frames() -> Vec<RgbFrame> {
    let mut composer = warmed(&berth_view(0));
    (0..BERTH_FRAMES)
        .map(|i| {
            let frame = berth_story(&mut composer, i);
            composed(&mut composer, &frame, CELL.0, CELL.1)
        })
        .collect()
}

/// Subagents, whether the ship sails, and its world x at frame `i`.
fn story(i: u64) -> (u32, bool, i32) {
    let count = COUNTS
        .iter()
        .rev()
        .find(|(from, _)| i >= *from)
        .map_or(0, |(_, n)| *n);
    let sailed = i32::try_from(i.saturating_sub(SAIL_FROM)).unwrap_or(0);
    let span = i32::try_from(FRAMES - SAIL_FROM).unwrap_or(1);
    let x = REST + (AWAY - REST) * sailed / span;
    (count, i >= SAIL_FROM, x)
}

/// The ship at frame `i`.
fn ship(i: u64) -> ShipDraw {
    let (subagents, underway, x) = story(i);
    ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: Sails::Set,
            ports_lit: 90,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: 7,
        },
        x: fx(x),
        y: fx(LANE),
        mirror: false,
        wake: underway,
        cable: false,
        phase: 0,
        key: 7,
        fx: ShipFx {
            subagents,
            underway,
            ..ShipFx::default()
        },
    }
}

/// The animation clock at frame `i`, in milliseconds.
fn clock(i: u64) -> u64 {
    i * FRAME_MS
}

/// The story as frames: the fine picture cropped to the ship and the sea round it, and under
/// it the coarse picture of the same place, each of its pixels doubled to match.
fn frames() -> Vec<RgbFrame> {
    let (fine, coarse) = (story_frames(2), story_frames(1));
    fine.into_iter()
        .zip(coarse)
        .map(|(mut top, low)| {
            let wide = usize::from(low.width);
            for row in low.px.chunks(wide) {
                let doubled: Vec<Rgb> = row.iter().flat_map(|&p| [p, p]).collect();
                top.px.extend_from_slice(&doubled);
                top.px.extend_from_slice(&doubled);
            }
            top.height += low.height * 2;
            top
        })
        .collect()
}

/// The canvas `scene` last painted, with its dories painted over it: at one picture pixel each,
/// as their pictures lie over the cells.
pub(super) fn with_dories(scene: &mut Scene) -> &Canvas {
    let dories = scene.dories().to_vec();
    let canvas = scene.frame_mut();
    for dory in dories {
        paint_dory(canvas, dory.at, dory.look.right, dory.look.size);
    }
    canvas
}

/// The story as frames at pixel multiplier `k`, cropped to 192 x 105 world pixels.
fn story_frames(k: i32) -> Vec<RgbFrame> {
    let mut scene = Scene::new(k);
    let mut crews = Crews::new();
    let (w, h) = (192 * k, 105 * k);
    (0..FRAMES)
        .map(|i| {
            let t_ms = clock(i);
            let mut draws = [ship(i)];
            crews.advance(&mut draws, t_ms);
            scene.paint(&SceneInput {
                t_ms,
                ships: &draws,
                spotlight: None,
                alarm: false,
                ice: 0,
            });
            let canvas = with_dories(&mut scene);
            let mut px = Vec::new();
            for y in 45 * k..45 * k + h {
                for x in 80 * k..80 * k + w {
                    px.push(canvas.get(x, y).unwrap_or_default());
                }
            }
            RgbFrame {
                width: u16::try_from(w).unwrap_or(0),
                height: u16::try_from(h).unwrap_or(0),
                px,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_berthed_ships_wait_and_their_subagents_start_then_end() {
        let counts =
            |i: u64| -> Vec<u32> { berth_view(i).ships.iter().map(|s| s.subagents).collect() };
        assert_eq!(counts(2), [0; 4]);
        assert_eq!(counts(3), [2, 2, 1, 1]);
        assert_eq!(counts(32), [2, 2, 1, 1]);
        assert_eq!(counts(33), [0; 4]);
        let view = berth_view(10);
        assert_eq!(view.ships.len(), 4);
        assert!(
            view.ships
                .iter()
                .all(|s| matches!(s.activity, Activity::Blocked { .. }))
        );
        let frames = berth_frames();
        assert_eq!(frames.len(), usize::try_from(BERTH_FRAMES).unwrap_or(0));
        assert_eq!(
            (frames[0].width, frames[0].height),
            (COLS * CELL.0, ROWS * CELL.1)
        );
        assert_ne!(
            frames[2], frames[20],
            "dories are out in the middle of the story"
        );
    }

    #[test]
    fn the_subagent_counts_follow_the_story() {
        let counts: Vec<u32> = [0, 4, 5, 29, 30, 59, 60, 89, 90, 104, 105, 149]
            .map(|i| story(i).0)
            .to_vec();
        assert_eq!(counts, [0, 0, 3, 3, 12, 12, 1, 1, 0, 0, 3, 3]);
    }

    #[test]
    fn the_ship_carries_the_story_count_and_the_clock_runs_in_frame_steps() {
        assert_eq!(ship(5).fx.subagents, 3);
        assert_eq!(ship(30).fx.subagents, 12);
        assert_eq!((clock(0), clock(7)), (0, 7 * FRAME_MS));
        assert_eq!(clock(3), 3 * 200);
    }

    #[test]
    fn the_ship_sails_from_rest_to_away_after_the_last_dories() {
        assert_eq!(story(SAIL_FROM - 1), (3, false, REST));
        assert_eq!(story(SAIL_FROM), (3, true, REST));
        assert_eq!(story(FRAMES), (3, true, AWAY));
        assert!(ship(SAIL_FROM).fx.underway && ship(SAIL_FROM).wake);
        assert!(!ship(SAIL_FROM - 1).fx.underway);
    }

    #[test]
    fn the_dories_are_drawn_while_moored_and_gone_while_sailing() {
        let all = frames();
        let n = |i: u64| usize::try_from(i).unwrap_or(0);
        assert_eq!(all.len(), n(FRAMES));
        assert_eq!(all[0].px.len(), 384 * 420);
        let differs = |a: u64, b: u64| all[n(a)] != all[n(b)];
        assert!(differs(4, 25), "dories appear for three subagents");
        assert!(differs(25, 55), "and for twelve");
        assert!(differs(55, 85), "and fewer again");
        assert!(
            differs(115, 119),
            "the last three are lowered before sailing"
        );
    }

    #[test]
    fn the_coarse_picture_hangs_under_the_fine_one_at_the_same_size() {
        let all = frames();
        let (fine, coarse) = (story_frames(2), story_frames(1));
        assert_eq!((all[0].width, all[0].height), (384, 420));
        assert_eq!(all[0].px.len(), 384 * 420);
        assert_eq!(all[7].px[..384 * 210], fine[7].px[..]);
        // The first row of the lower half is the first coarse row with every pixel doubled.
        assert_eq!(all[7].px[384 * 210], coarse[7].px[0]);
        assert_eq!(all[7].px[384 * 210 + 1], coarse[7].px[0]);
        assert_eq!(all[7].px[384 * 211], coarse[7].px[0]);
        assert_ne!(
            coarse[4], coarse[25],
            "dories appear at the coarse zoom too"
        );
        assert_ne!(coarse[115], coarse[119]);
    }
}
