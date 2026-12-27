//! Tests of an owl as it turns: from one frame to the next it is the same bird, with a
//! heading that moves one picture at a time, wings that keep beating, and both eyes or none.

use super::flock::Stage;
use super::sprite::feathers;
use super::tests::{looks, six_then_none, story};
use super::track::Leg;
use super::*;

/// Where `h` is in `HEADINGS`.
pub(super) fn sector(h: Heading) -> usize {
    HEADINGS.iter().position(|&x| x == h).unwrap()
}

/// Where `w` is in `WINGS`, from up to down.
fn height(w: Wings) -> usize {
    WINGS.iter().position(|&x| x == w).unwrap()
}

/// What an owl is doing and how it is drawn, frame by frame, for each slot: six owls sent
/// out, left to settle, then all called home.
fn trips(view: &View) -> Vec<[Option<(Stage, Heading, Wings)>; MAX_OWLS]> {
    story(view, &six_then_none, 2200)
        .iter()
        .map(|(flock, poses)| {
            let stages = flock.stages();
            let mut frame = [None; MAX_OWLS];
            for &(slot, pose) in poses {
                if let Look::Flying(h, w) = pose.look {
                    frame[slot] = Some((stages[slot], h, w));
                }
            }
            frame
        })
        .collect()
}

#[test]
fn heading_turns_one_eighth_at_a_time_the_shorter_way() {
    assert_eq!(Heading::E.toward(Heading::E), Heading::E);
    assert_eq!(Heading::E.toward(Heading::N), Heading::NE);
    assert_eq!(Heading::E.toward(Heading::S), Heading::SE);
    assert_eq!(Heading::E.toward(Heading::SW), Heading::SE);
    assert_eq!(Heading::SE.toward(Heading::E), Heading::E);
    // Straight behind: the way the track turns, counter-clockwise.
    assert_eq!(Heading::E.toward(Heading::W), Heading::NE);
    assert_eq!(Heading::S.toward(Heading::N), Heading::SE);
}

#[test]
fn a_direction_is_named_by_its_nearest_heading() {
    let ring = [
        (10, 0),
        (7, -7),
        (0, -10),
        (-7, -7),
        (-10, 0),
        (-7, 7),
        (0, 10),
        (7, 7),
    ];
    assert_eq!(ring.map(|(x, y)| Heading::of(x, y)), HEADINGS);
    assert_eq!(Heading::of(10, -4), Heading::E);
    assert_eq!(Heading::of(10, -5), Heading::NE);
}

#[test]
fn through_a_turn_the_wings_keep_beating_and_change_one_position_a_tick() {
    for view in [View::sized(136, 40), View::sized(272, 80)] {
        let frames = trips(&view);
        let mut turns = 0;
        for pair in frames.windows(2) {
            for slot in 0..MAX_OWLS {
                let (Some((was, h0, w0)), Some((stage, h1, w1))) = (pair[0][slot], pair[1][slot])
                else {
                    continue;
                };
                let lifting = matches!(was, Stage::Lifting(_));
                if !matches!(stage, Stage::Flying(_))
                    || !(lifting || matches!(was, Stage::Flying(_)))
                {
                    continue;
                }
                let step = (sector(h1) + 8 - sector(h0)) % 8;
                assert!(
                    step <= 1 || step == 7,
                    "slot {slot}: {h0:?} to {h1:?} skips a picture"
                );
                assert!(
                    height(w0).abs_diff(height(w1)) <= 1,
                    "slot {slot} {stage:?}: wings {w0:?} to {w1:?} jump"
                );
                if h0 != h1 {
                    assert_ne!(w0, w1, "slot {slot} turns with still wings");
                    turns += 1;
                }
                if was == Stage::Flying(Leg::Up) && stage == was {
                    assert_ne!(w0, w1, "slot {slot}: the climb home glides");
                }
            }
        }
        assert!(turns > 200, "only {turns} turns were checked");
    }
}

#[test]
fn on_the_circle_and_the_way_down_an_owl_glides_between_its_beats() {
    let frames = trips(&View::sized(136, 40));
    let glides = |leg: Leg| {
        let gliding = |frame: Option<(Stage, Heading, Wings)>| {
            frame.is_some_and(|(stage, _, wings)| {
                stage == Stage::Flying(leg) && wings == Wings::Raised
            })
        };
        frames
            .windows(2)
            .flat_map(|pair| (0..MAX_OWLS).map(move |slot| (pair[0][slot], pair[1][slot])))
            .filter(|&(before, after)| gliding(before) && gliding(after))
            .count()
    };
    let (circle, down) = (glides(Leg::Circle), glides(Leg::Down));
    assert!(circle > 300, "only {circle} ticks of gliding on the circle");
    assert!(down > 10, "only {down} ticks of gliding on the way down");
}

#[test]
fn every_picture_that_shows_the_face_shows_both_eyes_and_the_others_none() {
    for look in looks() {
        let away = matches!(
            look,
            Look::Flying(Heading::N | Heading::NE | Heading::NW, _)
        );
        let eyes = feathers(look)
            .iter()
            .filter(|p| p.2.r < 40 && p.2.b < 40)
            .count();
        assert_eq!(eyes, if away { 0 } else { 2 }, "{look:?}");
    }
}

#[test]
fn every_picture_is_one_bird_and_west_is_east_in_a_mirror() {
    for look in looks() {
        let all = feathers(look);
        assert!(all.len() > 15, "{look:?}");
        let width = all.iter().map(|p| p.0).max().unwrap() - all.iter().map(|p| p.0).min().unwrap();
        assert!((4..=12).contains(&width), "{look:?}: {width}");
    }
    for w in WINGS {
        let east = feathers(Look::Flying(Heading::E, w));
        let mut west = feathers(Look::Flying(Heading::W, w));
        // Both anchors are on the grid's middle column, so the mirror is about it.
        for p in &mut west {
            p.0 = -p.0;
        }
        let mut east = east.clone();
        east.sort_by_key(|p| (p.1, p.0));
        west.sort_by_key(|p| (p.1, p.0));
        assert_eq!(east, west, "{w:?}");
    }
}
