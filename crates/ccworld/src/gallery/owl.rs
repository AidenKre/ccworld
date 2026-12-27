//! Gallery entries for the keeper's owls: one owl's whole trip, three and six of them round the
//! island in a whole window, and a still sheet of every heading and wing position on the sea,
//! on snow and on the night sky.
//!
//! Must not know: where a keeper's subagents are counted; a story gives their number by hand.

use std::sync::Arc;

use ccworld_term::{Rgb, Sprite};

use super::compose::{FPS, NOW_MS, WARM_MS, fleet, session};
use super::raster::{composed, overlay};
use super::{Entry, RgbFrame};
use crate::model::types::{Activity, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::geo::View;
use crate::world::owl::{HEADINGS, Look, Pictures, Pose, WINGS};

/// The window of the stories, in cells.
const SIZE: (u16, u16) = (136, 40);
/// Pixels per cell: half as wide as high, as a terminal's cells are, so a picture pixel is
/// square.
const CELL: (u16, u16) = (6, 12);
/// The frame the single owl is called home at.
const HOME_AT: u64 = 110;
/// Frames of the single owl's trip: it is inside again before the last.
const TRIP: u64 = 220;
/// Frames of the story with three owls, from the moment they are wanted.
const THREE: u64 = 200;
/// Frames stepped before the story with six is filmed: time for all of them to reach the
/// circle and spread out.
const SETTLE: u64 = 450;
/// Frames of the story with six owls: a lap and a little.
const SIX: u64 = 140;

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    let story = |name, title, what_it_shows, check, frames| Entry {
        name,
        title,
        what_it_shows,
        check,
        fps: 5,
        scale: 1,
        frames,
    };
    vec![
        story(
            "owl-trip",
            "One owl out and home",
            "One owl comes up through the roof of the lighthouse, spirals down round the tower, \
             circles the island and, called home, climbs round the tower and goes in.",
            &[
                "the owl comes out of the roof and goes back into it, never appearing in open air",
                "on the far half of a turn it passes behind the lighthouse",
                "its wings beat smoothly and it stays the same bird through its turns",
                "the orange lantern hangs under it all the way",
            ],
            trip,
        ),
        story(
            "owls-three",
            "Three owls",
            "Three owls are sent out one after another and spread out round the island.",
            &[
                "the owls leave one at a time and never share a place",
                "each is small and easy to find without shouting",
                "no owl lies over a label, a bar or the panel",
            ],
            three,
        ),
        story(
            "owls-six",
            "Six owls",
            "The most owls there are, evenly spread on their circle.",
            &[
                "six owls keep their spacing round the island",
                "those behind the lighthouse are hidden by it and those in front are not",
                "the harbour and the keeper's label read as before",
            ],
            six,
        ),
        Entry {
            name: "owl-sheet",
            title: "Owl sheet",
            what_it_shows: "Every picture of the owl, on the dark sea, on snow and on the night \
                sky: a row for each heading, counter-clockwise from right, its five wing \
                positions from up to down, and last the owl sitting folded and half open.",
            check: &[
                "it is the same white bird in every heading",
                "the wings rise and fall by even steps",
                "it shows on all three grounds and no dark line crosses it",
            ],
            fps: 1,
            scale: 6,
            frames: sheet,
        },
    ]
}

/// A keeper at work with `agents` subagents and a few ships in the harbour round it.
fn view(agents: usize) -> FleetView {
    let ship = |id: &str, model: &str, activity: Activity, subagents: u32| Session {
        subagents,
        ..session(id, model, activity)
    };
    let done = Activity::Done {
        since_ms: NOW_MS - 90_000,
    };
    let mut view = fleet(vec![
        ship("api", "opus", Activity::Working, 2),
        ship("web", "sonnet", Activity::Working, 0),
        ship("docs", "haiku", done, 0),
    ]);
    view.keeper = Some(Session {
        subagents: u32::try_from(agents).unwrap_or(u32::MAX),
        ..session("keeper", "opus", Activity::Working)
    });
    view
}

/// Frames `keep` to `until` of a story in which `want(i)` owls are wanted from frame `i`.
fn film(want: &dyn Fn(u64) -> usize, keep: u64, until: u64) -> Vec<RgbFrame> {
    let mut composer = Composer::new();
    let mut out = Vec::new();
    let warm = WARM_MS * FPS / 1000;
    for n in 0..warm + until {
        let i = n.saturating_sub(warm);
        let view = view(if n < warm { 0 } else { want(i) });
        let t_ms = n * 1000 / FPS;
        let input = ComposeInput {
            view: &view,
            selected: Some("web"),
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        let frame = composer.compose(&input, SIZE.0, SIZE.1);
        if n >= warm + keep {
            out.push(composed(&mut composer, &frame, CELL.0, CELL.1));
        }
    }
    out
}

fn trip() -> Vec<RgbFrame> {
    film(&|i| usize::from((5..HOME_AT).contains(&i)), 0, TRIP)
}

fn three() -> Vec<RgbFrame> {
    film(&|_| 3, 0, THREE)
}

fn six() -> Vec<RgbFrame> {
    film(&|_| 6, SETTLE, SETTLE + SIX)
}

/// The dark sea, snow, and the night sky: the grounds of the sheet.
const GROUNDS: [Rgb; 3] = [
    Rgb::new(14, 34, 62),
    Rgb::new(232, 238, 248),
    Rgb::new(6, 10, 28),
];
/// One place of the sheet, in picture pixels.
const PLACE: (i32, i32) = (15, 14);
/// Places across one ground: five wing positions and a sitting owl.
const ACROSS: i32 = 6;

/// The looks of the sheet with the column and row each stands at.
fn places() -> Vec<(Look, i32, i32)> {
    let mut all = Vec::new();
    for (row, h) in (0..).zip(HEADINGS) {
        for (col, w) in (0..).zip(WINGS) {
            all.push((Look::Flying(h, w), col, row));
        }
    }
    all.push((Look::Perched, ACROSS - 1, 0));
    all.push((Look::Spread, ACROSS - 1, 1));
    all
}

/// The sheet: one still picture.
fn sheet() -> Vec<RgbFrame> {
    let (wide, high) = (
        PLACE.0 * ACROSS * 3,
        PLACE.1 * i32::try_from(HEADINGS.len()).unwrap_or(0),
    );
    let side = |v: i32| u16::try_from(v).unwrap_or(0);
    let mut out = RgbFrame {
        width: side(wide),
        height: side(high),
        px: (0..wide * high)
            .map(|i| {
                GROUNDS[usize::try_from(i % wide / (PLACE.0 * ACROSS))
                    .unwrap_or(0)
                    .min(2)]
            })
            .collect(),
    };
    let view = View::sized(SIZE.0, SIZE.1);
    let mut pictures = Pictures::default();
    for ground in 0..3 {
        for (look, col, row) in places() {
            let pose = Pose {
                at: (
                    (ground * ACROSS + col) * PLACE.0 + PLACE.0 / 2,
                    row * PLACE.1 + PLACE.1 / 2,
                ),
                look,
                far: false,
                floor: None,
            };
            if let Some(owl) = pictures.of(&view, 0, pose) {
                let sprite = Sprite {
                    key: (0, 0),
                    picture: Arc::clone(&owl.picture),
                    x: owl.at.0,
                    y: owl.at.1,
                    z: 0,
                    clip: None,
                };
                // Cells of 2 x 4 pixels: one device pixel to a picture pixel.
                overlay(&mut out, &sprite, (2, 4));
            }
        }
    }
    vec![out]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// The owls among the pictures of each frame of a story in which `want(i)` are wanted.
    fn flown(want: &dyn Fn(u64) -> usize, ticks: u64) -> Vec<Vec<Sprite>> {
        let mut composer = Composer::new();
        (0..ticks)
            .map(|i| {
                let view = view(want(i));
                let input = ComposeInput {
                    view: &view,
                    selected: None,
                    rename: None,
                    notices: &[],
                    now_ms: NOW_MS + i * 200,
                    local: LocalTime::utc(),
                    t_ms: i * 200,
                    sea_ice: SeaIce::Auto,
                    ice_start: 0,
                };
                composer.compose(&input, SIZE.0, SIZE.1);
                let mut all = composer.sprites();
                all.retain(|s| s.key.0 == u64::MAX);
                all
            })
            .collect()
    }

    /// How many owls `sprites` show: the pieces of one have keys six apart.
    fn slots(sprites: &[Sprite]) -> usize {
        let slots: BTreeSet<u32> = sprites.iter().map(|s| s.key.1 % 6).collect();
        slots.len()
    }

    #[test]
    fn a_composer_nobody_asked_for_owls_shows_none() {
        assert!(flown(&|_| 0, 60).iter().all(Vec::is_empty));
    }

    #[test]
    fn six_settled_owls_are_all_shown_round_the_whole_circle() {
        let frames = flown(&|_| 6, 600);
        // An owl under the keeper's label shows in the cells it has left, maybe in pieces.
        for (i, owls) in frames.iter().enumerate().skip(450) {
            assert_eq!(slots(owls), 6, "frame {i}");
        }
    }

    #[test]
    fn the_stories_send_one_owl_out_and_home_then_three_round() {
        assert_eq!(places().len(), HEADINGS.len() * WINGS.len() + 2);
        let trip = flown(&|i| usize::from((5..HOME_AT).contains(&i)), TRIP);
        assert_eq!(trip[4], []);
        assert_eq!(slots(&trip[60]), 1, "it is out");
        assert!(trip[trip.len() - 5..].iter().all(Vec::is_empty), "and home");
        assert_eq!(slots(&flown(&|_| 3, THREE)[190]), 3);
    }
}
