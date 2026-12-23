//! Gallery entry for ship looks: one session's ship going through every state.
//!
//! Must not know: how the art is drawn; it only feeds sessions to `ui::ships`.

use super::font::glyph;
use super::{Entry, Rgb, RgbFrame};
use crate::model::types::{Activity, BlockReason, Context, FleetView, Session};
use crate::ui::ships::{Harbour, ship_draws, spotlight_target};
use crate::world::canvas::Canvas;
use crate::world::dory::Water;
use crate::world::fixed::{Fx, ONE};
use crate::world::fleet_draw::{SpriteCache, paint_fleet_cached};
use crate::world::geo::{LandMask, SNOW, View};
use crate::world::spotlight::paint_spotlight;
use crate::world::things::{paint_lamp, paint_things};

/// Frames each state is shown for, at 4 frames per second.
const HOLD: usize = 6;
/// The caption colour.
const CAPTION: Rgb = Rgb::new(235, 235, 245);

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "ship-states",
        title: "Ship states",
        what_it_shows: "One ship, one session, going through Working, Blocked, Done, Anchored, \
            Error and Limited in turn. Its sails, flag, lantern and cable change, it moves to \
            the area of its state, and the lighthouse beam picks it out while it is blocked. \
            The sprites are kept from frame to frame, as in the program, so a flag that \
            appears is seen running up its mast.",
        check: &[
            "working: every sail set, white foam behind the stern, out at sea away from the island",
            "blocked: half sails at the pier, with a yellow swallow-tailed flag that runs up the foremast in about 1.4 s and then ripples, with the lamp turned red and its beam resting on the ship",
            "done: furled sails, a gold lantern at the masthead and a cable, near the island",
            "anchored: furled sails and a cable, no lantern, no flag, in the same place as done",
            "error: half sails and a red flag that runs up the foremast and ripples, with flames on its deck, and the ship stays where it was",
            "limited: furled sails and a cable, no flag: it looks calm, not alarming",
        ],
        fps: 4,
        scale: 2,
        frames,
    }]
}

/// The session in each state, with its caption.
fn states() -> Vec<(&'static str, Activity)> {
    vec![
        ("WORKING", Activity::Working),
        (
            "BLOCKED",
            Activity::Blocked {
                reason: BlockReason::Question,
                since_ms: 1,
            },
        ),
        ("DONE", Activity::Done { since_ms: 2 }),
        ("ANCHORED", Activity::Anchored { since_ms: 3 }),
        (
            "ERROR",
            Activity::Error {
                message: "failed".to_string(),
                since_ms: 4,
            },
        ),
        (
            "LIMITED",
            Activity::Limited {
                resets_at_s: 9,
                since_ms: 5,
            },
        ),
    ]
}

/// The one session, in `activity`, with its context nearly full so the ports show.
fn session(activity: Activity) -> Session {
    Session {
        id: "demo".to_string(),
        pid: 1,
        cwd: "/work".into(),
        name: "demo".to_string(),
        activity,
        model: Some("claude-opus-4-7".to_string()),
        branch: None,
        context: Some(Context {
            used_tokens: 70,
            point_tokens: Some(100),
        }),
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

/// Night sky, sea and the island with its lighthouse; returns them with the lamp position.
fn backdrop(view: &View) -> (Canvas, (i32, i32)) {
    let mut canvas = Canvas::new(view.w, view.h);
    let sky = [(0, Rgb::new(10, 16, 36)), (256, Rgb::new(28, 40, 70))];
    let sea = [(0, Rgb::new(18, 36, 66)), (256, Rgb::new(8, 18, 38))];
    canvas.vgrad(0, view.hz + 1, &sky);
    canvas.vgrad(view.hz + 1, view.h, &sea);
    let mask = LandMask::new(view);
    for y in view.hz + 1..=view.bottom {
        for x in 0..view.w {
            if mask.is_land(x, y) {
                canvas.set(x, y, SNOW);
            }
        }
    }
    let lamp = paint_things(&mut canvas, view, &mask);
    (canvas, lamp)
}

/// `text` in the top-left corner, five by seven pixels a letter.
fn caption(canvas: &mut Canvas, text: &str) {
    for (n, ch) in (0_i32..).zip(text.chars()) {
        for (dx, bits) in (0_i32..).zip(glyph(ch).into_iter().flatten()) {
            for dy in 0..7 {
                if bits >> dy & 1 == 1 {
                    canvas.set(4 + n * 6 + dx, 4 + dy, CAPTION);
                }
            }
        }
    }
}

/// Every state held for `HOLD` frames, one layout across all of them.
fn frames() -> Vec<RgbFrame> {
    let view = View::new(2);
    let (base, lamp) = backdrop(&view);
    let water = Water::for_view(&view);
    let mut harbour = Harbour::default();
    // Kept across the frames, as the scene keeps it, so a flag is seen running up.
    let mut sprites = SpriteCache::default();
    let mut out = Vec::new();
    for (n, (name, activity)) in (0..).zip(states()) {
        let fleet = FleetView {
            ships: vec![session(activity)],
            ..FleetView::default()
        };
        // The ship sails in and between slots; 6 s later it lies in its slot, as shown.
        ship_draws(&fleet, &mut harbour, n * 12_000);
        let draws: Vec<_> = ship_draws(&fleet, &mut harbour, n * 12_000 + 6_000)
            .placed
            .into_iter()
            .map(|p| p.draw)
            .collect();
        for i in 0..HOLD {
            // 250 ms is 64 in 1/256 s; the frames stay inside one second and a half.
            let t = 64 * Fx::try_from(i).unwrap_or(0);
            let mut canvas = base.clone();
            let boxes = paint_fleet_cached(&mut canvas, &view, &water, &draws, t, &mut sprites);
            let lit = spotlight_target(&fleet, None, |_| true);
            paint_lamp(&mut canvas, &view, lamp, lit.is_some(), ONE);
            if let Some(b) = lit.and_then(|n| boxes.get(n)) {
                paint_spotlight(&mut canvas, &view, lamp, b.spot);
            }
            caption(&mut canvas, name);
            out.push(RgbFrame {
                width: u16::try_from(view.w).unwrap_or(0),
                height: u16::try_from(view.h).unwrap_or(0),
                px: canvas.pixels().to_vec(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{CAPTION, HOLD, Rgb, backdrop, caption, frames, states};
    use crate::world::canvas::Canvas;
    use crate::world::geo::View;

    #[test]
    fn every_state_is_held_and_the_ship_changes_between_states() {
        let frames = frames();
        assert_eq!(frames.len(), states().len() * HOLD);
        for pair in frames.chunks(HOLD).collect::<Vec<_>>().windows(2) {
            assert_ne!(pair[0][0], pair[1][0]);
        }
    }

    #[test]
    fn the_ship_bobs_while_a_state_is_held() {
        let frames = frames();
        assert_ne!(frames[0], frames[HOLD - 1]);
    }

    #[test]
    fn the_flags_show_in_blocked_and_error_only() {
        let frames = frames();
        let yellow = |p: &Rgb| p.r > 200 && p.g > 180 && p.b < 110;
        let red = |p: &Rgb| p.r > 200 && p.g < 60 && p.b < 60;
        let count = |n: usize, f: &dyn Fn(&Rgb) -> bool| {
            // The last held frame: the flag has run all the way up by then.
            let last = n * HOLD + HOLD - 1;
            frames[last].px.iter().filter(|p| f(p)).count()
        };
        // Lit windows on the island are yellow too, so compare with the working frame.
        assert!(count(1, &yellow) > count(0, &yellow) && count(4, &yellow) <= count(0, &yellow));
        assert!(count(4, &red) > count(0, &red));
    }

    #[test]
    fn each_frame_carries_its_state_name_in_the_corner() {
        for f in frames() {
            let corner = (4..11)
                .flat_map(|y| (4..60).map(move |x| (x, y)))
                .filter(|&(x, y)| f.px[y * usize::from(f.width) + x] == CAPTION)
                .count();
            assert!(corner > 10, "caption pixels {corner}");
        }
    }

    #[test]
    fn a_caption_draws_each_letter_six_pixels_after_the_last() {
        let mut c = Canvas::new(30, 12);
        caption(&mut c, "!!");
        // '!' is one column (index 2) with rows 0-4 and 6 lit.
        for (x, y) in [(6, 4), (6, 8), (6, 10), (12, 4), (12, 10)] {
            assert_eq!(c.get(x, y), Some(CAPTION), "({x}, {y})");
        }
        let lit = c.pixels().iter().filter(|&&p| p == CAPTION).count();
        assert_eq!(lit, 12);
        assert_ne!(c.get(6, 9), Some(CAPTION));
    }

    #[test]
    fn the_backdrop_is_sky_over_sea_with_snow_on_the_island() {
        let view = View::new(2);
        let (c, lamp) = backdrop(&view);
        let at = |y| c.get(0, y);
        assert_eq!(at(0), Some(Rgb::new(10, 16, 36)));
        assert_eq!(at(view.hz), Some(Rgb::new(28, 40, 70)));
        assert_eq!(at(view.hz + 1), Some(Rgb::new(18, 36, 66)));
        assert_eq!(at(view.h - 1), Some(Rgb::new(8, 18, 38)));
        assert!(c.pixels().contains(&crate::world::geo::SNOW));
        assert!(lamp.0 > 0 && lamp.1 > view.hz);
    }
}
