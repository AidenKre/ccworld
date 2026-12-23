//! Gallery entries for voyages on the whole coarse screen: one ship, with its label, sails
//! from the fishing grounds to a pier berth, on to the gray dock and back out; the fleet sails
//! in at startup; the ships of sessions that go away sail off; a stopped ship fills a gap; a
//! working ship goes back to its own waters.
//!
//! Must not know: how a route is found or how long a voyage takes.

use crate::ui::text::LocalTime;
use std::path::PathBuf;

use ccworld_term::Frame;

use super::{Entry, RgbFrame, raster};
use crate::model::cap::hidden_ids;
use crate::model::types::{Activity, BlockReason, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};

/// Window size in cells: the coarse picture.
pub(super) const COLS: u16 = 136;
/// Window height in cells.
pub(super) const ROWS: u16 = 40;
/// Pixels per cell, across and down, as in the composed-frame entries.
pub(super) const CELL: (u16, u16) = (6, 8);
/// The clock at the first recorded frame, in milliseconds.
pub(super) const NOW_MS: u64 = 1_700_006_400_000;
/// The animation clock at the first recorded frame. A story that starts from a fleet in place
/// composes it every 200 ms from 0 off the record first, so its ships have sailed in.
pub(super) const WARM_MS: u64 = 6_000;
/// Frames at the fishing grounds before the first voyage.
const LEAD: u64 = 5;
/// Frames each later state lasts: 5.6 s at 5 fps, past the longest voyage of 5 s.
const HOLD: u64 = 28;
/// Frames in the whole story.
const FRAMES: u64 = LEAD + 3 * HOLD;
/// Frames of the startup story: 0 to 5.4 s at 5 fps.
const STARTUP_FRAMES: u64 = 28;
/// Frames of the sail-off story: the lead, then the end and the wake, each held `HOLD`.
const SAIL_OFF_FRAMES: u64 = LEAD + 2 * HOLD;

/// Frames of the gap story: the lead, then the moves held.
const GAP_FRAMES: u64 = LEAD + HOLD;
/// Frames of the home-waters story: the lead, then its four moves, each held `HOLD`.
const HOME_FRAMES: u64 = LEAD + 4 * HOLD;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "ship-voyage",
            title: "Ship voyage",
            what_it_shows: "The whole screen at the coarse size while one session goes Working, \
                Blocked, Done and Working again, so its ship sails from the fishing grounds to \
                a pier berth, on to the gray dock and back to the fishing grounds, its label waiting at the slot it sails to.",
            check: &[
                "the ship never crosses land, a pier, a wharf or the breakwater",
                "the new flag, lantern or sails show from the first frame of each voyage",
                "it faces the way it sails, with a wake, and lies in its slot's own facing once there",
                "it moves in small steps and each voyage takes a few seconds",
                "its label waits under the slot it sails to, and it ends in the same fishing slot each time round",
            ],
            fps: 5,
            scale: 1,
            frames,
        },
        Entry {
            name: "startup-sail-in",
            title: "Startup sail-in",
            what_it_shows: "ccworld starting with twelve sessions, 4 working, 3 blocked and 5 \
                anchored: the sea is empty, then every ship sails in from the side edge nearer \
                its slot and lies in place before 5 seconds.",
            check: &[
                "the first frame shows an empty sea",
                "every ship is in place before 5 s, and nothing moves after",
                "ships come from the nearer edge and never cross land",
                "each label waits at the slot its ship sails to",
            ],
            fps: 5,
            scale: 1,
            frames: startup_frames,
        },
        Entry {
            name: "sail-off",
            title: "Sail off",
            what_it_shows: "A fleet in place: one working session ends and its ship sails off \
                to the nearer edge; then two new sessions start and sail in to the fishing \
                grounds, which makes thirteen, so the cap of twelve hides the longest-idle \
                anchored ship: it sails out and the top bar says +1 hidden.",
            check: &[
                "a ship that leaves has no label from its first frame out",
                "it sails off from where it lay, never across land, and nothing lingers",
                "the new ships sail in from the nearer edge as the idle one leaves",
                "no working or blocked ship moves, and just one anchored ship sails into the \
                    berth the leaver had",
            ],
            fps: 5,
            scale: 1,
            frames: sail_off_frames,
        },
        Entry {
            name: "gap-fills",
            title: "A gap fills",
            what_it_shows: "A fleet in place with three ships blocked at the pier and five at \
                anchor. The first ship of each of those two areas goes back to work and sails \
                out, and one ship of the same area, the last to be numbered, sails into its \
                place.",
            check: &[
                "at the pier and at anchor exactly one ship moves into the berth left empty",
                "every other stopped ship, and every working one, does not move at all",
                "the two that left sail out to the fishing grounds",
                "the ships left behind lie on both sides of the island, north and south",
                "each label stays under its ship's slot and says what the ship is doing",
            ],
            fps: 5,
            scale: 1,
            frames: gap_frames,
        },
        Entry {
            name: "home-waters",
            title: "Home waters",
            what_it_shows: "Six working sessions, one in each quadrant of the fishing grounds. \
                api (east) and web (south west) finish and tie up at the gray dock; api starts \
                again and sails back to where it fished; two new sessions, ci and ops, fill the \
                south west; then web starts again and sails to the nearest quadrant with room, \
                west of the island.",
            check: &[
                "when api and web leave, no other working ship moves",
                "api sails back to the very spot it left",
                "ci and ops take the two places in the south west, where web fished",
                "web then goes one row north, on the same side, not across the island",
                "cli, docs, auth and db never move",
            ],
            fps: 5,
            scale: 1,
            frames: home_frames,
        },
    ]
}

/// A session `id` named `name`, in `activity`.
fn session(id: &str, name: &str, activity: Activity) -> Session {
    Session {
        id: id.to_string(),
        pid: 1,
        cwd: PathBuf::from("work"),
        name: name.to_string(),
        activity,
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

/// The fleet of `ships`, with the ships past the cap of twelve left out of the picture.
pub(super) fn fleet_view(ships: Vec<Session>) -> FleetView {
    FleetView {
        total: ships.len(),
        hidden: hidden_ids(&ships),
        ships,
        ..FleetView::default()
    }
}

/// Composes `view_at(i)` for frames `i` of `0..frames`, 200 ms apart from animation clock
/// `from_ms`, handing each to `each` with the composer and its input. The wall clock is
/// `NOW_MS` at animation clock `WARM_MS`.
fn compose_story(
    composer: &mut Composer,
    (from_ms, frames): (u64, u64),
    view_at: impl Fn(u64) -> FleetView,
    mut each: impl FnMut(&Composer, &ComposeInput, &Frame),
) {
    for i in 0..frames {
        let view = view_at(i);
        let t_ms = from_ms + i * 200;
        let input = ComposeInput {
            view: &view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms - WARM_MS,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        let frame = composer.compose(&input, COLS, ROWS);
        each(composer, &input, &frame);
    }
}

/// A composer that has drawn `view` every 200 ms up to `WARM_MS`, so its ships lie in place.
pub(super) fn warmed(view: &FleetView) -> Composer {
    let mut composer = Composer::new();
    compose_story(
        &mut composer,
        (0, WARM_MS / 200),
        |_| view.clone(),
        |_, _, _| {},
    );
    composer
}

/// The session's state at frame `i`: fishing, then the pier, the gray dock and fishing again,
/// each state since the first frame of its hold.
fn activity(i: u64) -> Activity {
    let stage = i.saturating_sub(LEAD) / HOLD;
    let since_ms = NOW_MS + (LEAD + stage * HOLD) * 200;
    match stage {
        _ if i < LEAD => Activity::Working,
        0 => Activity::Blocked {
            reason: BlockReason::Question,
            since_ms,
        },
        1 => Activity::Done { since_ms },
        _ => Activity::Working,
    }
}

/// The voyage story's fleet at frame `i`: the one ship in `activity(i)`.
fn voyage_view(i: u64) -> FleetView {
    fleet_view(vec![session("voyager", "api", activity(i))])
}

/// Composes every frame of the story, handing each to `each` with the composer and its input.
fn story(each: impl FnMut(&Composer, &ComposeInput, &Frame)) {
    let mut composer = warmed(&voyage_view(0));
    compose_story(&mut composer, (WARM_MS, FRAMES), voyage_view, each);
}

/// The story as gallery frames.
fn frames() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    story(|_, _, f| out.push(raster(f, CELL.0, CELL.1)));
    out
}

/// Twelve sessions: 4 working, 3 blocked, then 5 anchored with `a0` idle longest.
pub(super) fn twelve() -> Vec<Session> {
    let mut out: Vec<Session> = (0..)
        .zip(["api", "web", "cli", "docs"])
        .map(|(i, n)| session(&format!("w{i}"), n, Activity::Working))
        .collect();
    for (i, n) in (1_u64..).zip(["auth", "db", "ci"]) {
        let reason = BlockReason::Question;
        let since_ms = NOW_MS - 60_000 * i;
        out.push(session(
            &format!("b{i}"),
            n,
            Activity::Blocked { reason, since_ms },
        ));
    }
    for (i, n) in (0_u64..).zip(["ops", "ml", "ios", "infra", "blog"]) {
        let since_ms = NOW_MS - 3_600_000 * (5 - i);
        out.push(session(
            &format!("a{i}"),
            n,
            Activity::Anchored { since_ms },
        ));
    }
    out
}

/// The startup story: twelve sessions from the first frame on.
fn startup_story(mut each: impl FnMut(&Composer, &ComposeInput, &Frame)) {
    let view = fleet_view(twelve());
    // The first 200 ms is left out: every ship is still wholly outside the picture, so the
    // next frame would show nothing new.
    let mut first = true;
    compose_story(
        &mut Composer::new(),
        (WARM_MS, STARTUP_FRAMES + 1),
        |_| view.clone(),
        |c, input, f| {
            if !std::mem::take(&mut first) {
                each(c, input, f);
            }
        },
    );
}

/// The startup story as gallery frames.
fn startup_frames() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    startup_story(|_, _, f| out.push(raster(f, CELL.0, CELL.1)));
    out
}

/// The sail-off story's fleet at frame `i`: twelve; after the lead `w3` ends; a hold later `h0`
/// and `h1` start working, which makes thirteen, so the cap hides `a0`, the anchored ship idle
/// longest, and it sails off.
fn sail_off_view(i: u64) -> FleetView {
    let mut ships = twelve();
    if i >= LEAD {
        ships.retain(|s| s.id != "w3");
    }
    if i >= LEAD + HOLD {
        ships.insert(3, session("h0", "game", Activity::Working));
        ships.insert(4, session("h1", "chat", Activity::Working));
    }
    fleet_view(ships)
}

/// The sail-off story, from a fleet in place.
fn sail_off_story(each: impl FnMut(&Composer, &ComposeInput, &Frame)) {
    let mut composer = warmed(&sail_off_view(0));
    compose_story(
        &mut composer,
        (WARM_MS, SAIL_OFF_FRAMES),
        sail_off_view,
        each,
    );
}

/// The sail-off story as gallery frames.
fn sail_off_frames() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    sail_off_story(|_, _, f| out.push(raster(f, CELL.0, CELL.1)));
    out
}

/// The gap story's fleet at frame `i`: twelve, and after the lead the first ship at the pier
/// and the first at anchor are working again.
fn gap_view(i: u64) -> FleetView {
    let mut ships = twelve();
    if i >= LEAD {
        for s in &mut ships {
            if s.id == "b1" || s.id == "a0" {
                s.activity = Activity::Working;
            }
        }
    }
    fleet_view(ships)
}

/// The gap story, from a fleet in place.
fn gap_story(each: impl FnMut(&Composer, &ComposeInput, &Frame)) {
    let mut composer = warmed(&gap_view(0));
    compose_story(&mut composer, (WARM_MS, GAP_FRAMES), gap_view, each);
}

/// The gap story as gallery frames.
fn gap_frames() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    gap_story(|_, _, f| out.push(raster(f, CELL.0, CELL.1)));
    out
}

/// The home-waters story's fleet at frame `i`: six at sea; after the lead `api` and `web` are
/// done; a hold later `api` works again, a hold after that `ci` and `ops` start, and then `web`
/// works again.
fn home_view(i: u64) -> FleetView {
    let stage = i.checked_sub(LEAD).map(|n| n / HOLD);
    let done = Activity::Done {
        since_ms: NOW_MS + LEAD * 200,
    };
    let mut ships: Vec<Session> = ["api", "web", "cli", "docs", "auth", "db"]
        .into_iter()
        .map(|n| {
            let resting = match n {
                "api" => stage == Some(0),
                "web" => stage.is_some_and(|s| s < 3),
                _ => false,
            };
            let activity = if resting {
                done.clone()
            } else {
                Activity::Working
            };
            session(n, n, activity)
        })
        .collect();
    if stage.is_some_and(|s| s >= 2) {
        ships.extend(["ci", "ops"].map(|n| session(n, n, Activity::Working)));
    }
    fleet_view(ships)
}

/// The home-waters story, from a fleet in place.
fn home_story(each: impl FnMut(&Composer, &ComposeInput, &Frame)) {
    let mut composer = warmed(&home_view(0));
    compose_story(&mut composer, (WARM_MS, HOME_FRAMES), home_view, each);
}

/// The home-waters story as gallery frames.
fn home_frames() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    home_story(|_, _, f| out.push(raster(f, CELL.0, CELL.1)));
    out
}

#[cfg(test)]
mod tests;
