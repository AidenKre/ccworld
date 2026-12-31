//! Gallery entries for the slack sails of a quiet ship: the whole screen while three working
//! sessions turn quiet and show life again, and every rig close up in both headings.
//!
//! Must not know: how a slack sail is drawn, or when a session counts as quiet beyond the age
//! its last sign has.

use super::compose::{CELL, COLS, FPS, NOW_MS, ROWS, WARM_MS, fleet, session};
use super::raster::composed;
use super::{Entry, Rgb, RgbFrame};
use crate::model::types::{Activity, BlockReason, FleetView, QUIET_AFTER_MS, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::canvas::Canvas;
use crate::world::effects::ShipFx;
use crate::world::fixed::secs;
use crate::world::fleet_draw::{ShipDraw, paint_fleet};
use crate::world::geo::View;
use crate::world::ship::{Rig, Sails, ShipLook};

/// Frames of the harbour's story.
const FRAMES: u64 = 60;
/// The quiet sessions: id, model, the frame it turns quiet in and the frame its next sign
/// comes in.
const QUIET: [(&str, &str, u64, u64); 3] = [
    ("ui", "opus", 10, 50),
    ("web", "sonnet", 15, 45),
    ("db", "haiku", 20, 40),
];

/// Frames of the close-up: one second of full sails, two of slack ones, one of full ones.
const CLOSE_FRAMES: u64 = 20;
/// The close-up's size in pixels.
const CLOSE: (i32, i32) = (176, 136);

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "limp-sails",
            title: "Limp sails",
            what_it_shows: "The whole screen at 136 x 40 cells while three of four working \
                sessions, ui, web and db, have shown no sign of life for ten minutes: one \
                after another their labels say quiet, their sails go slack and their wakes \
                end. Then each shows life again, db first. The other ships are blocked, \
                burning, finished, anchored and waiting on background work.",
            check: &[
                "a quiet ship's sails hang dull and heavy from their spars and the water behind it is dark",
                "the sails go slack in the frame the label turns to quiet, and stand full with a wake in the frame the rate is back",
                "a quiet ship is told at a glance from api, under full sail, and from the furled and half-set ships",
                "a quiet ship stays where it was and keeps bobbing, and no other ship changes",
                "nothing about a quiet ship calls for attention: no light, no flag, no bright colour",
            ],
            fps: 5,
            scale: 1,
            frames: harbour,
        },
        Entry {
            name: "limp-sails-close",
            title: "Limp sails close up",
            what_it_shows: "The three-masted ship, the brig and the sloop, each facing right \
                and left, under full sail, then with slack sails, then under full sail again: \
                large above, and at the size a window shows them in the lowest row.",
            check: &[
                "each slack sail of the ship and the brig hangs from its spar in folds, longest by the mast, and their jib hangs by the foremast with the bowsprit bare",
                "the sloop's foresail stays on its stay from masthead to bowsprit, its free corner drooping to the deck before the mast",
                "the sloop's mainsail stays on gaff, mast and boom's end, its loose edge falling in and its belly over the boom",
                "sea shows between the slack sails, and the masts, yards and hull are the same",
                "the wake and the foam at the bow are there only under full sail",
                "a ship facing left is the mirror of one facing right",
            ],
            fps: 5,
            scale: 4,
            frames: close,
        },
    ]
}

/// The fleet at frame `i`.
fn view(i: u64) -> FleetView {
    let since_ms = NOW_MS - 60_000;
    let mut ships = vec![session("api", "opus", Activity::Working)];
    ships.extend(QUIET.map(|(id, model, from, until)| {
        let quiet_at = NOW_MS + from * 1000 / FPS;
        let sign = if i < until {
            quiet_at - QUIET_AFTER_MS
        } else {
            NOW_MS + until * 1000 / FPS
        };
        Session {
            tokens_per_min: 0,
            sign_ms: Some(sign),
            ..session(id, model, Activity::Working)
        }
    }));
    let asks = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms,
    };
    let burns = Activity::Error {
        message: "server_error".to_owned(),
        since_ms,
    };
    let background = Activity::Background {
        agents: 1,
        tasks: 0,
        since_ms,
        seen: true,
    };
    ships.extend([
        session("asks", "opus", asks),
        session("burns", "sonnet", burns),
        session("docs", "sonnet", Activity::Done { since_ms }),
        session("ops", "opus", Activity::Anchored { since_ms }),
        session("later", "opus", background),
    ]);
    fleet(ships)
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
            selected: Some("ui"),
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

/// Whether the ships of the close-up's frame `i` are slack.
fn becalmed(i: u64) -> bool {
    (FPS..3 * FPS).contains(&i)
}

/// Where the hulls of the close-up lie on the row `y` of a facing: the ship's, the brig's and
/// the sloop's middle.
type Berths = ([i32; 3], i32);

/// The six ships of the close-up's frame `i` in `view`: each rig at `right`, facing right, and
/// at `left`, facing left.
fn six(view: &View, i: u64, right: Berths, left: Berths) -> Vec<ShipDraw> {
    let slack = becalmed(i);
    let mut ships = Vec::new();
    for (mirror, (middles, row)) in [(false, right), (true, left)] {
        for (rig, at) in [Rig::Ship, Rig::Brig, Rig::Sloop].into_iter().zip(middles) {
            let (x, y) = view.to_world(at, row);
            ships.push(ShipDraw {
                look: ShipLook {
                    rig,
                    sails: if slack { Sails::Slack } else { Sails::Set },
                    ports_lit: 150,
                    ports_red: false,
                    flag: None,
                    masthead: None,
                    seed: 5,
                },
                x,
                y,
                mirror,
                wake: !slack,
                cable: false,
                phase: 0,
                key: 5,
                fx: ShipFx::default(),
            });
        }
    }
    ships
}

/// The close-up's frames.
fn close() -> Vec<RgbFrame> {
    let (large, small) = (View::new(2), View::new(1));
    let large_at = |row| ([36, 94, 146], row);
    let (w, h) = CLOSE;
    let sea = [(0, Rgb::new(18, 36, 66)), (256, Rgb::new(12, 26, 50))];
    (0..CLOSE_FRAMES)
        .map(|i| {
            let mut canvas = Canvas::new(w, h);
            canvas.vgrad(0, h, &sea);
            let time = secs(i * 1000 / FPS);
            let ships = six(&large, i, large_at(44), large_at(90));
            paint_fleet(&mut canvas, &large, &ships, time);
            let ships = six(&small, i, ([20, 50, 77], 122), ([104, 134, 160], 122));
            paint_fleet(&mut canvas, &small, &ships, time);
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

    /// The ids of the ships of frame `i` whose session is quiet in it.
    fn quiet(i: u64) -> Vec<String> {
        let now_ms = NOW_MS + i * 1000 / FPS;
        let ships = view(i).ships.into_iter();
        ships
            .filter(|s| s.quiet_ms(now_ms).is_some())
            .map(|s| s.id)
            .collect()
    }

    #[test]
    fn the_three_sessions_turn_quiet_and_show_life_again_one_after_another() {
        assert!(quiet(0).is_empty() && quiet(9).is_empty());
        assert_eq!((quiet(10), quiet(15)), (vec!["ui".into()], quiet(19)));
        assert_eq!(quiet(20), ["ui", "web", "db"]);
        assert_eq!((quiet(39), quiet(40)), (quiet(20), quiet(15)));
        assert_eq!((quiet(44), quiet(45)), (quiet(15), quiet(10)));
        assert_eq!((quiet(49), quiet(50)), (quiet(10), vec![]));
    }

    #[test]
    fn the_harbour_is_the_whole_screen_for_twelve_seconds() {
        let frames = harbour();
        assert_eq!(frames.len(), 60);
        assert_eq!((frames[0].width, frames[0].height), (816, 320));
    }

    #[test]
    fn the_close_up_goes_slack_for_its_two_middle_seconds() {
        let turns: Vec<u64> = (1..CLOSE_FRAMES)
            .filter(|&i| becalmed(i) != becalmed(i - 1))
            .collect();
        assert_eq!((turns, becalmed(0)), (vec![5, 15], false));
        let foam = |f: &RgbFrame| f.px.iter().filter(|p| p.b > 200 && p.r < 200).count();
        let frames = close();
        assert_eq!(frames.len(), 20);
        assert!(foam(&frames[4]) > foam(&frames[5]));
        assert!(foam(&frames[15]) > foam(&frames[14]));
    }

    #[test]
    fn the_close_up_has_every_rig_in_both_headings() {
        let ships = six(&View::new(2), 5, ([1, 2, 3], 9), ([4, 5, 6], 9));
        let shown: Vec<_> = ships.iter().map(|s| (s.look.rig, s.mirror)).collect();
        let rigs = [Rig::Ship, Rig::Brig, Rig::Sloop];
        let want: Vec<_> = [false, true]
            .into_iter()
            .flat_map(|mirror| rigs.map(|rig| (rig, mirror)))
            .collect();
        assert_eq!(shown, want);
        assert!(
            ships
                .iter()
                .all(|s| s.look.sails == Sails::Slack && !s.wake)
        );
    }
}
