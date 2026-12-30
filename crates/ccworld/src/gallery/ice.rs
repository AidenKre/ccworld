//! Gallery entry for the sea ice: the share climbing to full, held, then reset and thawing.
//!
//! Must not know: what the share measures, or how the ice is painted beyond `Scene`'s calls.

use crate::ui::text::LocalTime;
use std::path::PathBuf;

use ccworld_term::Frame;

use super::{Entry, RgbFrame, raster};
use crate::model::types::{Activity, FleetView, PlanLimit, Session, Usage, UsageWindow};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::world::effects::ShipFx;
use crate::world::fixed::fx;
use crate::world::fleet_draw::ShipDraw;
use crate::world::scene::{Scene, SceneInput};
use crate::world::ship::{FLAG_BLOCKED, LANTERN_DONE, Rig, Sails, ShipLook};

/// Frames per second: the main loop's rate.
const FPS: u16 = 5;
/// Frames each step of the climb is held.
const STEP_FRAMES: u64 = 3;
/// Steps of the climb: 0 to 1000 in hundreds.
const STEPS: u64 = 11;
/// Frames the full ice is held before the reset.
const HOLD_FRAMES: u64 = 10;
/// Frames after the reset: the four-second thaw and a second of open water.
const THAW_FRAMES: u64 = 25;

/// Frames each stage of the setting story lasts: the four-second thaw and a second more.
const STAGE_FRAMES: u64 = 25;
/// The clock the setting story starts from, in milliseconds.
const NOW_MS: u64 = 1_700_006_400_000;

/// A few ships: two on the fishing grounds, one at anchor, one waiting at the pier, as
/// (world x, world y, rig, sails).
const FLEET: [(i32, i32, Rig, Sails); 4] = [
    (-12, 70, Rig::Ship, Sails::Set),
    (290, 52, Rig::Brig, Sails::Set),
    (120, 28, Rig::Sloop, Sails::Furled),
    (30, 100, Rig::Brig, Sails::Half),
];

/// Whether some tick of `sea-ice` can show the tick before it: the snow, the sea, the flag's
/// hoist and ripple, the ice's climb and thaw and the hulls' bob, at the bob's `rate`, all rest
/// together.
#[cfg(test)]
pub(super) fn climb_holds(
    rate: crate::world::fixed::Fx,
    level: crate::world::snowfall::Snow,
) -> bool {
    use super::holds::{bobs, has_held_tick, runs_until, steps_every};
    use crate::world::fleet_draw::{HOIST_MS, RIPPLE_MS};
    use crate::world::ice::{THAW_MS, THAW_STEP_MS};
    use crate::world::scene::SEA_STEP_S;
    let ms = 1000 / u64::from(FPS);
    let phases = fleet().iter().map(|s| s.phase).collect();
    let snow = |_: u64| level != crate::world::snowfall::Snow::Off;
    let sea = steps_every(ms, SEA_STEP_S * 1000, 0);
    let ripple = steps_every(ms, RIPPLE_MS.unsigned_abs(), RIPPLE_MS.unsigned_abs() / 4);
    let hoist = runs_until(ms, HOIST_MS.unsigned_abs());
    let bob = bobs(rate, 1, phases, ms);
    // The thaw starts when the share falls, and steps from there until it is done.
    let thaw_from = STEPS * STEP_FRAMES + HOLD_FRAMES;
    let ice = |i: u64| {
        let thawing = i > thaw_from && i * ms <= thaw_from * ms + THAW_MS;
        share_at(i) != share_at(i - 1)
            || (thawing
                && (i - thaw_from) * ms / THAW_STEP_MS != (i - 1 - thaw_from) * ms / THAW_STEP_MS)
    };
    has_held_tick(
        STEPS * STEP_FRAMES + HOLD_FRAMES + THAW_FRAMES,
        &[&snow, &sea, &ripple, &hoist, &bob, &ice],
    )
}

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "sea-ice",
            title: "Sea ice",
            what_it_shows: "The coarse harbour with the share of the limit used climbing from 0 to \
            1000 in steps of 100, held at full for two seconds, then reset to 0: the ice thaws \
            back over four seconds in ten steps, breaking up into floes.",
            check: &[
                "the ice closes in from the edges of the sea, never on land or above the horizon",
                "the open water left is one rounded pool round the island, with no straight sides",
                "more ice means more of the limit used: each step shrinks the pool further",
                "at full the whole sea is frozen, right up to the island, the pier and the anchorage",
                "the edge is ragged but still: it never shimmers while the share holds",
                "on reset the ice breaks up into loose floes that thin out and thaw back to open sea",
            ],
            fps: FPS,
            scale: 3,
            frames: climb_and_thaw,
        },
        Entry {
            name: "ice-follows-setting",
            title: "Ice follows the setting",
            what_it_shows: "The whole screen at the coarse size with the 5-hour limit at 61% and the \
            7-day limit at 23%. The setting goes auto, 7-day, 5-hour; then a plan with no \
            5-hour limit on auto; then the plan limit is hit and the ice closes in fully with \
            the ships limited; then the limit resets and the ice thaws.",
            check: &[
                "the ice follows the chosen limit: about six tenths on auto and 5-hour, about a quarter on 7-day",
                "switching the setting changes the ice at once: it closes in or starts to thaw as soon as the stage changes",
                "a plan with no 5-hour limit still shows ice on auto, at the 7-day share",
                "at the limit the ice closes in fully and the names of the limited ships can still be read over it",
                "on reset the ice thaws back to open water",
            ],
            fps: FPS,
            scale: 1,
            frames: follows_setting,
        },
    ]
}

/// The stages of the setting story: what the setting is, which windows the plan reports and
/// whether the plan limit is hit.
const STAGES: [(SeaIce, Option<u32>, Option<u32>, bool); 6] = [
    (SeaIce::Auto, Some(61), Some(23), false),
    (SeaIce::SevenDay, Some(61), Some(23), false),
    (SeaIce::FiveHour, Some(61), Some(23), false),
    (SeaIce::Auto, None, Some(23), false),
    (SeaIce::Auto, Some(100), Some(23), true),
    (SeaIce::Auto, Some(3), Some(23), false),
];

/// A session on the fishing grounds, or limited when the plan limit is hit.
fn session(id: &str, limited: bool) -> Session {
    Session {
        id: id.to_string(),
        pid: 1,
        cwd: PathBuf::from("work"),
        name: id.to_string(),
        activity: if limited {
            Activity::Limited {
                resets_at_s: NOW_MS / 1000 + 3600,
                since_ms: NOW_MS,
            }
        } else {
            Activity::Working
        },
        model: Some("opus".to_string()),
        branch: Some("main".to_string()),
        context: None,
        tokens_per_min: 2_400,
        subagents: 0,
        turn_started_ms: None,
        doing: Some("the tests".to_string()),
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

/// The fleet of stage `stage`: three ships, limited while the plan limit is hit.
fn stage_view(stage: usize) -> (FleetView, SeaIce) {
    let (choice, five, seven, hit) = STAGES[stage];
    let window = |used_pct| UsageWindow {
        used_pct,
        resets_at_s: NOW_MS / 1000 + 3600,
    };
    let ships: Vec<Session> = ["api", "web", "docs"]
        .iter()
        .map(|id| session(id, hit))
        .collect();
    let view = FleetView {
        total: ships.len(),
        ships,
        usage: Some(Usage {
            five_hour: five.map(window),
            seven_day: seven.map(window),
        }),
        plan_limit: hit.then(|| PlanLimit {
            window: "5h".to_string(),
            resets_at_s: NOW_MS / 1000 + 3600,
            hit_ms: NOW_MS,
        }),
        ..FleetView::default()
    };
    (view, choice)
}

/// Composes each frame of the setting story and hands the input and frame to `each`.
fn setting_story(mut each: impl FnMut(&ComposeInput, &Frame)) {
    let mut composer = Composer::new();
    for i in 0..STAGES.len() as u64 * STAGE_FRAMES {
        let (view, sea_ice) = stage_view(usize::try_from(i / STAGE_FRAMES).unwrap_or(0));
        let t = i * 1000 / u64::from(FPS);
        let input = ComposeInput {
            view: &view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t,
            local: LocalTime::utc(),
            t_ms: t,
            sea_ice,
            ice_start: 0,
        };
        let frame = composer.compose(&input, 136, 40);
        each(&input, &frame);
    }
}

/// The composed screen through the stages of the setting story.
fn follows_setting() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    setting_story(|_, f| out.push(raster(f, 6, 8)));
    out
}

/// The share shown to the scene in frame `i`.
fn share_at(i: u64) -> u16 {
    let step = (i / STEP_FRAMES).min(STEPS - 1);
    if i < STEPS * STEP_FRAMES + HOLD_FRAMES {
        u16::try_from(step * 100).unwrap_or(0)
    } else {
        0
    }
}

/// The fleet to draw.
fn fleet() -> Vec<ShipDraw> {
    (1..)
        .zip(FLEET)
        .map(|(seed, (x, y, rig, sails))| ShipDraw {
            look: ShipLook {
                rig,
                sails,
                ports_lit: 150,
                ports_red: false,
                flag: matches!(sails, Sails::Half).then_some(FLAG_BLOCKED),
                masthead: matches!(sails, Sails::Furled).then_some(LANTERN_DONE),
                seed,
            },
            x: fx(x),
            y: fx(y),
            mirror: x > 136,
            wake: matches!(sails, Sails::Set),
            cable: matches!(sails, Sails::Furled),
            phase: 300 * i32::try_from(seed).unwrap_or(0),
            key: seed,
            fx: ShipFx::default(),
        })
        .collect()
}

/// Every frame of the climb, the hold and the thaw, at five a second.
fn climb_and_thaw() -> Vec<RgbFrame> {
    let mut scene = Scene::new(1);
    let ships = fleet();
    (0..STEPS * STEP_FRAMES + HOLD_FRAMES + THAW_FRAMES)
        .map(|i| {
            let input = SceneInput {
                t_ms: i * 200,
                ships: &ships,
                spotlight: None,
                alarm: false,
                ice: share_at(i),
            };
            let c = scene.paint(&input).0;
            RgbFrame {
                width: u16::try_from(c.width()).unwrap_or(0),
                height: u16::try_from(c.height()).unwrap_or(0),
                px: c.pixels().to_vec(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use ccworld_term::Rgb;

    use super::climb_holds;
    use super::{
        HOLD_FRAMES, NOW_MS, STAGE_FRAMES, STAGES, STEP_FRAMES, STEPS, THAW_FRAMES, climb_and_thaw,
        follows_setting, setting_story, share_at, stage_view,
    };
    use crate::model::types::Activity;
    use crate::prefs::SeaIce;
    use crate::world::fleet_draw::BOB_RATE;
    use crate::world::snowfall::Snow;

    #[test]
    fn the_climb_holds_when_the_bob_leaves_a_tick_to_the_slow_layers_and_the_snow_is_off() {
        assert!(climb_holds(BOB_RATE, Snow::Off));
        assert!(!climb_holds(3_000, Snow::Off));
    }

    #[test]
    fn no_tick_is_held_while_any_snow_drifts() {
        for level in [Snow::Light, Snow::Normal, Snow::Heavy, Snow::ExtraHeavy] {
            assert!(!climb_holds(BOB_RATE, level), "{level:?}");
        }
    }

    /// Pixels of the pack's fill colour in a frame.
    fn pack(f: &super::RgbFrame) -> usize {
        f.px.iter()
            .filter(|&&p| p == Rgb::new(196, 212, 234))
            .count()
    }

    #[test]
    fn the_share_climbs_in_hundreds_holds_and_resets() {
        assert_eq!(share_at(0), 0);
        assert_eq!(share_at(STEP_FRAMES), 100);
        assert_eq!(share_at(STEPS * STEP_FRAMES - 1), 1000);
        assert_eq!(share_at(STEPS * STEP_FRAMES + HOLD_FRAMES - 1), 1000);
        assert_eq!(share_at(STEPS * STEP_FRAMES + HOLD_FRAMES), 0);
    }

    #[test]
    fn the_ice_grows_with_each_step_and_thaws_away_after_the_reset() {
        let frames = climb_and_thaw();
        let n = |f: u64| usize::try_from(f).unwrap_or(0);
        assert_eq!(
            frames.len(),
            n(STEPS * STEP_FRAMES + HOLD_FRAMES + THAW_FRAMES)
        );
        let climb: Vec<usize> = (0..STEPS)
            .map(|s| pack(&frames[n(s * STEP_FRAMES)]))
            .collect();
        assert_eq!(climb[0], 0);
        assert!(climb.windows(2).all(|w| w[0] < w[1]), "{climb:?}");
        let reset = n(STEPS * STEP_FRAMES + HOLD_FRAMES);
        let (held, mid) = (pack(&frames[reset - 1]), pack(&frames[reset + 10]));
        assert!(held > mid && mid > 0, "{held} {mid}");
        assert_eq!(pack(&frames[frames.len() - 1]), 0, "open sea at the end");
    }

    #[test]
    fn the_setting_story_moves_the_ice_with_each_stage() {
        let frames = follows_setting();
        let each = usize::try_from(STAGE_FRAMES).unwrap_or(0);
        let stage = |n: usize| pack(&frames[(n + 1) * each - 1]);
        let packs: Vec<usize> = (0..STAGES.len()).map(stage).collect();
        assert_eq!(frames.len(), STAGES.len() * each);
        // Auto and 5-hour show the 5-hour 61%, 7-day the 23%, the weekly-only plan 23% again.
        assert!(packs[0].abs_diff(packs[2]) < packs[0] / 50, "{packs:?}");
        assert!(packs[1] < packs[0] && packs[3] < packs[0], "{packs:?}");
        assert!(packs[1].abs_diff(packs[3]) < packs[1] / 10, "{packs:?}");
        assert!(packs[4] > packs[0], "full ice beats 61%: {packs:?}");
        assert!(packs[5] < packs[1], "thawed after the reset: {packs:?}");
    }

    #[test]
    fn each_frame_of_the_setting_story_is_timed_and_shows_its_stage() {
        let mut seen = Vec::new();
        setting_story(|input, _| {
            let usage = input.view.usage.as_ref().map(|u| {
                (
                    u.five_hour.as_ref().map(|w| (w.used_pct, w.resets_at_s)),
                    u.seven_day.as_ref().map(|w| (w.used_pct, w.resets_at_s)),
                )
            });
            seen.push((input.t_ms, input.now_ms - NOW_MS, input.sea_ice, usage));
        });
        let reset = NOW_MS / 1000 + 3600;
        let n = usize::try_from(STAGE_FRAMES).unwrap_or(0);
        assert_eq!(seen.len(), STAGES.len() * n);
        for (i, &(t, since, _, _)) in seen.iter().enumerate() {
            assert_eq!((t, since), (i as u64 * 200, i as u64 * 200), "frame {i}");
        }
        let at = |stage: usize| (seen[stage * n].2, seen[stage * n].3);
        let both = Some((Some((61, reset)), Some((23, reset))));
        assert_eq!(at(0), (SeaIce::Auto, both));
        assert_eq!(at(1), (SeaIce::SevenDay, both));
        assert_eq!(at(2), (SeaIce::FiveHour, both));
        assert_eq!(at(3), (SeaIce::Auto, Some((None, Some((23, reset))))));
        assert_eq!(
            at(4),
            (SeaIce::Auto, Some((Some((100, reset)), Some((23, reset)))))
        );
        assert_eq!(
            at(5),
            (SeaIce::Auto, Some((Some((3, reset)), Some((23, reset)))))
        );
        assert_eq!(seen[n - 1].2, SeaIce::Auto, "a stage holds its choice");
        assert_eq!(seen[2 * n - 1].2, SeaIce::SevenDay);
    }

    #[test]
    fn the_fleet_of_a_stage_is_three_ships_limited_only_when_the_plan_limit_is_hit() {
        let reset = NOW_MS / 1000 + 3600;
        for stage in 0..STAGES.len() {
            let (view, _) = stage_view(stage);
            let hit = stage == 4;
            assert_eq!((view.total, view.ships.len()), (3, 3), "stage {stage}");
            let ids: Vec<&str> = view.ships.iter().map(|s| s.id.as_str()).collect();
            assert_eq!(ids, ["api", "web", "docs"]);
            assert_eq!(view.plan_limit.is_some(), hit, "stage {stage}");
            for ship in &view.ships {
                match (&ship.activity, hit) {
                    (
                        Activity::Limited {
                            resets_at_s,
                            since_ms,
                        },
                        true,
                    ) => {
                        assert_eq!((*resets_at_s, *since_ms), (reset, NOW_MS));
                    }
                    (Activity::Working, false) => {}
                    (other, _) => panic!("stage {stage}: {other:?}"),
                }
            }
        }
        let limit = stage_view(4).0.plan_limit.expect("limit at stage 4");
        assert_eq!((limit.window.as_str(), limit.resets_at_s), ("5h", reset));
    }
}
