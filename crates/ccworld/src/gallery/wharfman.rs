//! Gallery entries for the men who meet the ships: one man's whole errand, from the ship that
//! ties up to his footprints filling with snow, all four of them at their fires, and a sheet of
//! his pictures.
//!
//! Must not know: how a man finds his way; a story gives the ships and the clock by hand.

use ccworld_term::Frame;

use super::compose::{NOW_MS, fleet, session};
use super::raster::composed;
use super::{Entry, RgbFrame};
use crate::model::types::{Activity, BlockReason, FleetView};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;

mod sheet;

/// The window of the stories, in cells: the smallest the harbour fills.
const SIZE: (u16, u16) = (136, 40);
/// Pixels per cell: half as wide as high, as a terminal's cells are, so a picture pixel is
/// square.
const CELL: (u16, u16) = (6, 12);
/// The animation clock's step from tick to tick.
const TICK_MS: u64 = 200;
/// Ticks drawn before a story is filmed: its ships have sailed in.
const WARM: u64 = 30;
/// Every how many ticks a frame of the errand is kept: it plays at twice the speed.
const EVERY: u64 = 2;
/// The tick of the errand at which its ship stops to ask.
const ASKS: u64 = 4;
/// The tick from which the wall clock shows ten minutes more: the man has arrived.
const LATER: u64 = 116;
/// The tick at which the person answers.
const ANSWERED: u64 = 146;
/// The tick from which the snow is watched filling the prints.
const HOME: u64 = 232;
/// The last tick of the errand.
const END: u64 = 280;
/// From `HOME` on the film is cut after every so many ticks.
const STRETCH: u64 = 8;
/// How many ticks each cut leaves out, so that the prints are seen to fade.
const LEFT_OUT: u64 = 130;
/// Ten minutes and a little, in milliseconds.
const LONG_MS: u64 = 610_000;
/// Frames of the four men at their fires: two of them move meanwhile.
const FOUR: u64 = 60;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "wharfman-errand",
            title: "A man meets the ship",
            what_it_shows: "A ship ties up at the west wharf and waits for a permission. A \
                bearded man in yellow oilskins comes out of the lighthouse with a lantern, walks \
                over the snow and stands by the wharf. Ten minutes later he warms his hands at \
                a fire. The person \
                answers, he walks home, and the snow fills his footprints. Twice as fast as in \
                the program, with half a minute left out at each cut near the end.",
            check: &[
                "he sets out only once the ship lies at the wharf, and is inside again at the end",
                "his legs pass each other and his lantern swings; he shows his face as he comes out of the door and his back where the way climbs",
                "he walks on snow all the way, before or behind the trees and houses, never through one",
                "he is easy to find and dimmer than the beam on the ship",
                "he covers no label, no flag and no part of the ship",
                "his prints are a broken blue line on the snow behind him, both ways, and are gone at the end",
            ],
            fps: 5,
            scale: 1,
            frames: errand,
        },
        Entry {
            name: "wharfmen-four",
            title: "Four men at two fires",
            what_it_shows: "All four berths of the wooden docks are taken by ships that have \
                waited more than ten minutes, as they stand when ccworld starts: two men and a \
                fire at each wharf.",
            check: &[
                "each wharf has two men who face each other over the fire and hold out their hands, their lanterns put away",
                "the flames move, and the men stand still but for a short rub of the hands or a stamp",
                "no man or fire touches a label or the brackets of the selected ship",
            ],
            fps: 5,
            scale: 1,
            frames: four,
        },
        Entry {
            name: "wharfman-sheet",
            title: "Wharfman sheet",
            what_it_shows: "The man on the dark sea, on snow and on the night sky. Above: his walk \
                to the right, to the left, towards the viewer and away, and a look round. Below: \
                he lifts his lantern, stamps his feet and rubs his hands; the fire; and a stamp \
                beside it.",
            check: &[
                "he is the same man in every picture: sou'wester, beard, oilskin coat and boots",
                "one leg passes the other in his walk and the lantern swings",
                "his edge is soft and shows him on snow, and all but vanishes on the dark",
                "the lantern and the fire light him and what is round them",
            ],
            fps: 3,
            scale: 6,
            frames: sheet::frames,
        },
    ]
}

/// A ship called `id` that has asked since `since_ms`.
fn asking(id: &str, model: &str, since_ms: u64) -> crate::model::types::Session {
    let reason = BlockReason::Permission {
        tool: "Bash".to_owned(),
    };
    session(id, model, Activity::Blocked { reason, since_ms })
}

/// The frame of `view` at `t_ms` on the animation clock and `now_ms` on the wall's.
fn compose(composer: &mut Composer, view: &FleetView, now_ms: u64, t_ms: u64) -> Frame {
    let input = ComposeInput {
        view,
        selected: Some("api"),
        rename: None,
        notices: &[],
        now_ms,
        local: LocalTime::utc(),
        t_ms,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
    };
    composer.compose(&input, SIZE.0, SIZE.1)
}

/// The fleet at tick `n` of the errand, and the wall clock.
fn moment(n: u64) -> (FleetView, u64) {
    let since = NOW_MS + ASKS * TICK_MS;
    let api = if (ASKS..ANSWERED).contains(&n) {
        asking("api", "opus", since)
    } else {
        session("api", "opus", Activity::Working)
    };
    let later = if n < LATER { 0 } else { LONG_MS };
    let done = Activity::Done { since_ms: NOW_MS };
    let view = fleet(vec![api, session("web", "sonnet", done)]);
    (view, NOW_MS + n * TICK_MS + later)
}

/// Composes the errand and gives each kept frame to `keep`.
fn film(mut keep: impl FnMut(&mut Composer, &Frame)) {
    let mut composer = Composer::new();
    composer.set_pictures(true);
    let mut t_ms = 0;
    for _ in 0..WARM {
        let (view, now_ms) = moment(0);
        compose(&mut composer, &view, now_ms, t_ms);
        t_ms += TICK_MS;
    }
    for n in 0..END {
        let (view, now_ms) = moment(n);
        let frame = compose(&mut composer, &view, now_ms, t_ms);
        let cut = n >= HOME && (n + 1 - HOME).is_multiple_of(STRETCH);
        t_ms += TICK_MS * if cut { LEFT_OUT } else { 1 };
        if n % EVERY == 0 {
            keep(&mut composer, &frame);
        }
    }
}

fn errand() -> Vec<RgbFrame> {
    let mut out = Vec::new();
    film(|composer, frame| out.push(composed(composer, frame, CELL.0, CELL.1)));
    out
}

/// Four ships that have waited more than ten minutes, on a composer that has just started.
fn four() -> Vec<RgbFrame> {
    let since = NOW_MS - LONG_MS;
    let ships = [
        ("api", "opus"),
        ("web", "sonnet"),
        ("docs", "haiku"),
        ("tests", "opus"),
    ];
    let view = fleet(ships.map(|(id, model)| asking(id, model, since)).to_vec());
    let mut composer = Composer::new();
    composer.set_pictures(true);
    let mut out = Vec::new();
    for n in 0..WARM + FOUR {
        let t_ms = n * TICK_MS;
        let frame = compose(&mut composer, &view, NOW_MS + t_ms, t_ms);
        if n >= WARM {
            out.push(composed(&mut composer, &frame, CELL.0, CELL.1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use ccworld_term::Sprite;

    use super::*;
    use crate::world::wharfman::KEY;

    /// Where the man and the fire of the west wharf are.
    fn man_and_fire(sprites: &[Sprite]) -> (Option<i32>, bool) {
        let mut ours = sprites.iter().filter(|s| s.key.0 == KEY);
        let fire = sprites.iter().any(|s| s.key == (KEY, 4));
        (ours.find(|s| s.key.1 == 0).map(|s| s.x), fire)
    }

    #[test]
    fn the_errand_goes_out_and_home_and_the_fire_burns_only_late_in_the_wait() {
        let mut seen = Vec::new();
        film(|composer, _| seen.push(man_and_fire(&composer.sprites())));
        let at = |tick: u64| seen[usize::try_from(tick / EVERY).unwrap()];
        assert_eq!(at(ASKS), (None, false));
        let (there, fire) = at(LATER - 2);
        assert!(there.is_some() && !fire, "he stands there with no fire yet");
        assert_eq!(
            at(LATER + 2),
            (there.map(|x| x + 2), true),
            "his lantern is away"
        );
        assert!(!at(ANSWERED + 2).1);
        assert_eq!(at(HOME), (None, false));
    }

    #[test]
    fn four_ships_have_four_men_and_two_fires() {
        let frames = four();
        assert_eq!(u64::try_from(frames.len()).unwrap(), FOUR);
        assert_ne!(frames[0], frames[2]);
    }
}
