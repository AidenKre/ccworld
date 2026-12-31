//! Gallery entries for the frost fair: one from the moment it opens on the frozen sea to the
//! ice breaking up under the last tent's place, and one in a bigger window with a full harbour.
//!
//! Must not know: where a tent or a skater goes; a story gives the fleet and the clock by hand.

use super::compose::{NOW_MS, fleet, session};
use super::raster::composed;
use super::{Entry, RgbFrame};
use crate::model::types::{Activity, BlockReason, FleetView, PlanLimit, Usage, UsageWindow};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::fair::{CLOSES_MS, OPENS_MS, STAY_MS, TENT_MS};
use crate::world::ice::THAW_MS;

/// The window of the story, in cells: the smallest the harbour fills.
const SMALL: (u16, u16) = (136, 40);
/// The window of the full harbour.
const LARGE: (u16, u16) = (204, 60);
/// Pixels per cell: half as wide as high, as a terminal's cells are, so a picture pixel is
/// square.
const CELL: (u16, u16) = (6, 12);
/// The animation clock's step from tick to tick.
const TICK_MS: u64 = 200;
/// Ticks drawn before a story is filmed: its ships have sailed in.
const WARM: u64 = 30;
/// How many times faster than in the program the skaters' visit plays.
const SPEED: u64 = 4;
/// How long after it was hit the story's limit resets: eight tents' time and a little.
const LIMIT_MS: u64 = OPENS_MS + 8 * TENT_MS;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "frost-fair",
            title: "The frost fair",
            what_it_shows: "The plan limit was hit ten minutes ago and the sea is frozen. A fair \
                opens on the ice: eight striped tents in a ring round the whole harbour for the \
                four hours that are left, lanterns between them, and six skaters who come out of \
                six of the tents, travel from tent to tent and go in again, at \
                four times the speed and with the middle of their visit left out. Then it is cut to every half hour, a tent \
                fewer each time, until the last comes down a minute before the reset and the ice \
                breaks up.",
            check: &[
                "the tents read as striped tents with a lantern, in a ring with even gaps, red, blue, green and blue in turn",
                "the lanterns between them make the ring plain and do not clutter the ice",
                "each cut has one tent fewer, and none of the others moves",
                "the skaters glide in long curves past the tents, halt at a door now and then, face the way they go, and are gone when the visit is over",
                "the bare ice is seen for a moment before it breaks up, never a tent on open water",
                "no tent or skater is on a ship, a label, the island, a rock or the panel",
                "the red beam and the top bar are as they are without a fair",
            ],
            fps: 5,
            scale: 1,
            frames: whole,
        },
        Entry {
            name: "frost-fair-204x60",
            title: "The frost fair in a full harbour",
            what_it_shows: "Twelve ships in a 204 x 60 window, some stopped by the limit, some \
                waiting and two still working with their dories out, with the fair at its \
                fullest. Thirty six seconds at four times the speed.",
            check: &[
                "eight tents stand round the whole harbour, off the ships, their labels and their dories",
                "every label is as easy to read as without the fair",
                "the skaters are spread over the harbour and pass over no ship, label, tent or land",
            ],
            fps: 5,
            scale: 1,
            frames: crowded,
        },
    ]
}

/// The limit of both stories, hit at `NOW_MS`.
fn limit() -> PlanLimit {
    PlanLimit {
        window: "5h".to_owned(),
        resets_at_s: (NOW_MS + LIMIT_MS) / 1000,
        hit_ms: NOW_MS,
    }
}

/// A ship the limit stopped.
fn stopped() -> Activity {
    Activity::Limited {
        resets_at_s: limit().resets_at_s,
        since_ms: NOW_MS,
    }
}

/// `ships` with the limit in force, or after its reset.
fn harbour(ships: &[(&str, &str, Activity)], in_force: bool) -> FleetView {
    let ships = ships.iter();
    let used_pct = if in_force { 100 } else { 0 };
    let sessions = ships.map(|(id, model, activity)| {
        let activity = match activity {
            Activity::Limited { .. } if !in_force => Activity::Anchored { since_ms: NOW_MS },
            other => other.clone(),
        };
        let mut session = session(id, model, activity);
        session.subagents = 2 * u32::from(session.activity == Activity::Working);
        session
    });
    FleetView {
        plan_limit: in_force.then(limit),
        usage: Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct,
                resets_at_s: limit().resets_at_s,
            }),
            seven_day: None,
        }),
        ..fleet(sessions.collect())
    }
}

/// The wall clock of each frame of the story, as milliseconds since the limit was hit.
fn moments() -> Vec<u64> {
    let mut all = Vec::new();
    let mut film = |from: u64, ticks: u64, every: u64| {
        all.extend((0..ticks).map(|n| from + n * every * TICK_MS));
    };
    // The bare ice, and then the start and the end of the skaters' visit.
    film(OPENS_MS - 3 * SPEED * TICK_MS, 3, SPEED);
    film(OPENS_MS, 45, SPEED);
    film(OPENS_MS + STAY_MS - 30_000, 42, SPEED);
    // Between two visits, a tent fewer each time.
    let closes = LIMIT_MS - CLOSES_MS;
    for left in (1..8).rev() {
        film(closes - left * TENT_MS + STAY_MS + 60_000, 4, 1);
    }
    film(closes - 600, 6, 1);
    film(LIMIT_MS - 600, 3 + THAW_MS / TICK_MS + 2, 1);
    all
}

/// Composes `view` at each of `moments` in a window of `size`, after the ships have sailed in,
/// and gives every frame to `keep`.
fn film(
    size: (u16, u16),
    view: impl Fn(u64) -> FleetView,
    moments: &[u64],
    mut keep: impl FnMut(&mut Composer, &ccworld_term::Frame),
) {
    let mut composer = Composer::new();
    composer.set_pictures(true);
    let first = moments.first().copied().unwrap_or(0);
    let warm = vec![first; usize::try_from(WARM).unwrap_or(0)];
    for (n, &at) in (0..).zip(warm.iter().chain(moments)) {
        let view = view(at);
        let input = ComposeInput {
            view: &view,
            selected: Some("api"),
            rename: None,
            notices: &[],
            now_ms: NOW_MS + at,
            local: LocalTime::utc(),
            t_ms: n * TICK_MS,
            sea_ice: SeaIce::Auto,
            ice_start: 75,
        };
        let frame = composer.compose(&input, size.0, size.1);
        if n >= WARM {
            keep(&mut composer, &frame);
        }
    }
}

/// The fleet of the story `at` milliseconds after the limit was hit.
fn story(at: u64) -> FleetView {
    let ships = [
        ("api", "opus", stopped()),
        ("web", "sonnet", stopped()),
        ("docs", "haiku", stopped()),
        ("tests", "opus", Activity::Anchored { since_ms: NOW_MS }),
    ];
    harbour(&ships, at < LIMIT_MS)
}

fn whole() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    film(SMALL, story, &moments(), |composer, frame| {
        out.push(composed(composer, frame, CELL.0, CELL.1));
    });
    out
}

/// The fleet of the full harbour.
fn full(_: u64) -> FleetView {
    let asks = || Activity::Blocked {
        reason: BlockReason::Question,
        since_ms: NOW_MS,
    };
    let ships = [
        ("api", "opus", stopped()),
        ("web", "sonnet", stopped()),
        ("docs", "haiku", stopped()),
        ("tests", "opus", stopped()),
        ("infra", "sonnet", stopped()),
        ("notes", "opus", stopped()),
        ("site", "opus", stopped()),
        ("cli", "haiku", stopped()),
        ("data", "opus", asks()),
        ("search", "sonnet", asks()),
        ("billing", "opus", Activity::Working),
        ("mobile", "sonnet", Activity::Working),
    ];
    harbour(&ships, true)
}

fn crowded() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    let moments: Vec<u64> = (0..45)
        .map(|n| OPENS_MS + 30_000 + n * SPEED * TICK_MS)
        .collect();
    film(LARGE, full, &moments, |composer, frame| {
        out.push(composed(composer, frame, CELL.0, CELL.1));
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_story_opens_with_bare_ice_loses_a_tent_at_each_cut_and_ends_on_open_water() {
        let mut stood = Vec::new();
        let mut ice = Vec::new();
        film(SMALL, story, &moments(), |composer, _| {
            stood.push(composer.tents_up());
            ice.push(composer.ice_shown());
        });
        assert_eq!(stood.len(), moments().len());
        let last_tent = stood.iter().rposition(|&n| n > 0).unwrap();
        stood.dedup();
        assert_eq!(stood, [0, 8, 7, 6, 5, 4, 3, 2, 1, 0]);
        // The bare ice is seen before it breaks up, and then the open water.
        assert!(ice[..=last_tent + 3].iter().all(|&i| i == ice[0]));
        assert_eq!(ice.last(), Some(&0));
    }

    #[test]
    fn the_full_harbour_has_eight_tents_and_its_skaters_out() {
        let frames = crowded();
        assert_eq!((frames.len(), frames[0].width), (45, 204 * 6));
        assert!(frames.windows(2).all(|w| w[0] != w[1]));
        film(LARGE, full, &[OPENS_MS + 30_000], |composer, _| {
            assert_eq!(composer.tents_up(), 8);
        });
    }
}
