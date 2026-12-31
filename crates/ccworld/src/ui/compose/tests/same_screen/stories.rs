//! The states the harness goes through: the snow switched, the window resized, ships arriving
//! and leaving, the sea freezing and thawing, the picture hidden, a box and a failed write.
//! A font size changed in the terminal reaches ccworld as a resize, and there is no theme
//! setting, so the ice and the alarm stand for a change of the whole picture's colours.
//!
//! Must not know: how frames are compared.

use super::*;
use crate::model::types::{Usage, UsageWindow};

/// A fleet with no wide names, so that a box may lie over any label.
fn pair() -> FleetView {
    two()
}

/// `n` ships, a few blocked and the rest working, each with `subagents` to send out in dories.
fn crowd(n: u64, subagents: u32) -> Vec<Session> {
    (0..n)
        .map(|i| {
            let activity = if i % 5 == 0 {
                blocked(40 + i)
            } else {
                Activity::Working
            };
            let mut s = session(&format!("c{i}"), &format!("港 crew-{i}"), activity);
            s.subagents = subagents;
            s
        })
        .collect()
}

/// Switches the snow between every pair of levels that drops or rebuilds the snowfall, on a
/// tick and between a tick and its snow frame.
fn snow_switched(size: (u16, u16)) -> Tally {
    let mut r = Rig::new(size, pair());
    r.run(3);
    // Off and then another level must leave no flake of the first behind.
    for level in [
        Snow::Off,
        Snow::Heavy,
        Snow::Normal,
        Snow::Light,
        Snow::ExtraHeavy,
        Snow::Heavy,
        Snow::Off,
        Snow::Normal,
    ] {
        r.snow(level);
        r.run(2);
    }
    for level in [Snow::Off, Snow::Heavy, Snow::Normal] {
        r.tick();
        r.snow(level);
        r.snow_frame();
        r.run(1);
    }
    // Twice with no frame between, and a level taken back before anything showed it.
    r.snow(Snow::Off);
    r.snow(Snow::Heavy);
    r.run(2);
    r.tick();
    r.snow(Snow::Off);
    r.snow(Snow::Heavy);
    r.snow_frame();
    r.run(2);
    // A key's frame after a snow frame keeps the snow where it was.
    r.tick();
    r.snow_frame();
    r.selected = Some("s2".to_owned());
    r.redraw();
    r.run(2);
    r.tally
}

#[test]
fn the_screen_holds_while_the_snow_is_switched_in_a_small_window() {
    let tally = snow_switched(SMALL);
    assert!(tally.patches >= 20 && tally.held >= 10, "{tally:?}");
    assert_eq!(tally.blocks, 0, "{tally:?}");
}

#[test]
fn the_screen_holds_while_the_snow_is_switched_where_blocks_are_taken_back() {
    let tally = snow_switched(LARGE);
    assert!(tally.patches >= 20 && tally.held >= 10, "{tally:?}");
    assert!(tally.blocks >= tally.whole, "{tally:?}");
}

#[test]
fn the_screen_holds_over_resizes_to_both_sides_of_every_limit() {
    let mut r = Rig::new(SMALL, pair());
    r.run(2);
    let sizes = [
        LARGE,
        (150, 45),
        (100, 30),
        LARGE,
        // One column short of taking blocks back.
        (299, 100),
        LARGE,
        // Only the rows change.
        (300, 110),
        SMALL,
    ];
    for size in sizes {
        r.size = size;
        r.run(2);
    }
    // Resized between a tick and its snow frame.
    for size in &sizes[..4] {
        r.tick();
        r.size = *size;
        r.snow_frame();
        r.run(1);
    }
    let tally = r.tally;
    assert!(tally.patches >= 10 && tally.blocks >= 10, "{tally:?}");
    assert!(tally.held >= 8, "{tally:?}");
}

#[test]
fn the_screen_holds_for_dories_and_voyages_after_a_resize() {
    let fleet = crowd(12, 3);
    let mut r = Rig::new(SMALL, view(fleet[..10].to_vec()));
    r.run(1);
    // The new size puts every ship at its slot, so their dories go out here.
    r.size = LARGE;
    r.run(4);
    for (size, ships) in [(SMALL, 12), ((150, 45), 10), (LARGE, 12), (SMALL, 10)] {
        r.size = size;
        r.run(2);
        // Some sail in or off over the sea of the new size.
        r.view = view(fleet[..ships].to_vec());
        r.run(3);
    }
    let tally = r.tally;
    assert!(tally.patches >= 20 && tally.blocks >= 8, "{tally:?}");
    assert!(tally.dories >= 20, "{tally:?}");
}

#[test]
fn the_screen_holds_while_ships_arrive_leave_and_are_picked() {
    let mut r = Rig::new(LARGE, view(vec![]));
    r.run(2);
    let mut crowd = crowd(14, 0);
    crowd[1].subagents = 3;
    r.view = view(crowd.clone());
    r.view.hidden = ["c12", "c13"].map(str::to_owned).into();
    r.run(6);
    for id in ["c0", "c5", "c1", "c12"] {
        r.selected = Some(id.to_owned());
        r.redraw();
        r.run(2);
    }
    r.selected = None;
    r.all(|c| c.select_lighthouse(true));
    r.all(|c| c.say_keeper(Some("two ships wait for you".to_owned())));
    r.run(2);
    let t = r.t_ms;
    r.all(|c| c.press_lighthouse(t));
    r.redraw();
    r.run(5);
    r.all(|c| c.select_lighthouse(false));
    r.all(|c| c.say_keeper(None));
    // Ghosts sail off while the rest stay.
    r.view = view(crowd[..4].to_vec());
    r.run(4);
    r.view = view(vec![]);
    r.run(3);
    r.view = view(crowd[2..7].to_vec());
    r.run(4);
    let tally = r.tally;
    assert!(tally.patches >= 20, "{tally:?}");
}

#[test]
fn the_screen_holds_while_the_sea_freezes_thaws_and_the_alarm_sounds() {
    let mut r = Rig::new(LARGE, pair());
    let used = |pct| {
        Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct: pct,
                resets_at_s: 1_700_010_000,
            }),
            seven_day: None,
        })
    };
    r.run(2);
    for pct in [20, 45, 70, 100] {
        r.view.usage = used(pct);
        r.run(3);
    }
    r.view.plan_limit = Some(PlanLimit {
        window: "5h".to_owned(),
        resets_at_s: 1_700_010_000,
        hit_ms: NOW_MS,
    });
    r.run(3);
    r.view.plan_limit = None;
    // A fall thaws over several ticks.
    r.view.usage = used(10);
    r.run(12);
    // The beam glides from one waiting ship to another.
    r.view.ships[1].activity = blocked(90);
    r.run(3);
    r.selected = Some("s1".to_owned());
    r.run(6);
    let pressed = r.t_ms;
    r.all(|c| c.press_lighthouse(pressed));
    r.tick();
    r.snow_frame();
    r.size = (301, 101);
    r.run(2);
    let tally = r.tally;
    assert!(tally.patches >= 30 && tally.held >= 30, "{tally:?}");
}

#[test]
fn the_screen_holds_as_snow_reaches_the_keepers_shaded_answer() {
    let mut r = Rig::new(LARGE, pair());
    r.snow(Snow::ExtraHeavy);
    r.run(1);
    assert!(r.composer.snowing.ops.is_empty());
    r.all(|c| c.say_keeper(Some("two ships wait for you".to_owned())));
    r.run(1);
    let answer = "wait for the ships ".repeat(24);
    r.all(|c| c.say_keeper(Some(answer.clone())));
    let answer_cells = |frame: &Frame| -> Vec<_> {
        (1..3)
            .flat_map(|row| (0..frame.cols()).map(move |col| frame.get(col, row)))
            .collect()
    };
    let mut snow_on_answer = false;
    for _ in 0..8 {
        r.tick();
        let before = answer_cells(r.shown.as_ref().unwrap());
        let patches = r.tally.patches;
        r.snow_frame();
        snow_on_answer |=
            r.tally.patches > patches && before != answer_cells(r.shown.as_ref().unwrap());
    }
    assert!(snow_on_answer, "snow never changed a cell in the answer");

    r.all(|c| c.say_keeper(None));
    r.run(1);
    r.t_ms += 4_000;
    r.view.plan_limit = Some(PlanLimit {
        window: "5h".to_owned(),
        resets_at_s: 1_700_010_000,
        hit_ms: NOW_MS,
    });
    r.run(1);
    assert!(r.composer.ice_shown() > 0);
    assert!(r.composer.snowing.ops.len() > 2);
    r.view.plan_limit = None;
    r.run(1);
    r.t_ms += crate::world::ice::THAW_MS;
    r.run(2);
    assert_eq!(r.composer.ice_shown(), 0);
    assert!(r.composer.snowing.ops.is_empty());
    assert!(r.tally.held >= 10, "{:?}", r.tally);
}

#[test]
fn the_screen_holds_when_the_picture_comes_back_into_sight() {
    let mut r = Rig::new(LARGE, pair());
    r.run(3);
    r.hidden_for(15, |r| {
        r.view = view(vec![session("s3", "new", Activity::Working)]);
    });
    r.run(3);
    r.hidden_for(7, |r| r.snow(Snow::Off));
    r.run(2);
    r.hidden_for(7, |r| r.snow(Snow::Heavy));
    r.run(2);
    r.hidden_for(3, |r| r.size = SMALL);
    r.run(2);
    // Hidden between a tick and its snow frame.
    r.tick();
    r.hidden_for(2, |_| {});
    r.run(2);
    let tally = r.tally;
    assert!(tally.patches >= 10 && tally.held >= 10, "{tally:?}");
}

#[test]
fn the_screen_holds_after_a_failed_write_and_after_a_box() {
    for size in [SMALL, LARGE] {
        let mut r = Rig::new(size, pair());
        r.run(3);
        // A whole frame fails, and the snow frame after it repairs the screen.
        r.term.fail_next_write();
        r.tick();
        assert_eq!(r.tally.failed, 1, "{size:?}");
        r.snow_frame();
        r.run(2);
        // A patch fails, and the next tick repairs the screen.
        r.tick();
        r.term.fail_next_write();
        r.snow_frame();
        assert_eq!(r.tally.failed, 2, "{size:?}");
        r.run(2);
        r.boxed = true;
        r.redraw();
        r.run(3);
        r.boxed = false;
        r.redraw();
        r.run(2);
        assert!(r.tally.patches >= 6, "{size:?}: {:?}", r.tally);
        assert!(r.tally.held >= 8, "{size:?}: {:?}", r.tally);
    }
}

/// The frame shown is composed into only while every char on it fits its word, which the
/// names of `crowd` do not: these do, wide ones too, so that labels move, shrink and go over
/// a composed frame.
#[test]
fn the_screen_holds_while_labels_move_and_go_over_the_frame_shown() {
    let fleet = [
        session("p1", "あいうえおかきくけこ", blocked(40)),
        session("p2", "web", Activity::Working),
        session("p3", "queue-worker-with-a-long-name", Activity::Working),
    ];
    for size in [SMALL, LARGE] {
        let mut r = Rig::new(size, view(fleet.to_vec()));
        r.run(3);
        r.selected = Some("p3".to_owned());
        r.redraw();
        r.run(2);
        r.selected = None;
        // Two sail off, and their labels go from the open sea.
        r.view = view(fleet[..1].to_vec());
        r.run(3);
        r.view = view(vec![session("p1", "a", blocked(40))]);
        r.run(2);
        r.view = view(fleet.to_vec());
        r.run(3);
        r.all(|c| c.say_keeper(Some("two ships wait for you".to_owned())));
        r.run(2);
        r.all(|c| c.say_keeper(None));
        r.run(2);
        // The lighthouse, whose brackets and ring of light no other story lays on a held frame.
        r.all(|c| c.select_lighthouse(true));
        r.run(2);
        r.all(|c| c.select_lighthouse(false));
        let t = r.t_ms;
        r.all(|c| c.press_lighthouse(t));
        r.redraw();
        r.run(5);
        assert!(r.tally.held >= 18, "{size:?}: {:?}", r.tally);
    }
}

/// Men come out to four ships, stand, light their fires and go home, over a resize and a time
/// out of sight, on a terminal that lays pictures over its cells.
fn men_ashore(size: (u16, u16)) -> Tally {
    let ships = |waited_s: u64| -> Vec<Session> {
        (0..4)
            .map(|i| session(&format!("m{i}"), &format!("m{i}"), blocked(waited_s)))
            .collect()
    };
    let mut r = Rig::new(size, view(vec![]));
    r.all(|c| c.set_pictures(true));
    r.run(1);
    r.view = view(ships(1));
    r.run(60);
    r.size = if size == SMALL { LARGE } else { SMALL };
    r.run(2);
    r.size = size;
    r.view = view(ships(900));
    r.run(8);
    let two = r.view.ships[2..].to_vec();
    r.view = view(two);
    r.run(12);
    r.hidden_for(40, |r| r.view = view(vec![]));
    r.run(4);
    r.tally
}

#[test]
fn the_screen_holds_while_men_walk_the_snow() {
    let tally = men_ashore(SMALL);
    assert!(tally.patches >= 40, "{tally:?}");
}

#[test]
fn the_screen_holds_while_men_walk_the_snow_where_blocks_are_taken_back() {
    let tally = men_ashore(LARGE);
    assert!(tally.patches >= 40 && tally.blocks >= 60, "{tally:?}");
}

/// A fair opens on the ice, its skaters come out, a tent comes down, ships tie up on the
/// places of the tents and the limit ends, over a resize and a time out of sight, on a terminal that lays
/// pictures over its cells.
fn fair_held(size: (u16, u16)) -> Tally {
    let ship = |id: &str| session(id, id, Activity::Anchored { since_ms: NOW_MS });
    let limit = PlanLimit {
        window: "5h".to_owned(),
        // The ice takes four seconds to grow in: two tents a second later, and one from two
        // seconds after that on.
        resets_at_s: (NOW_MS + T0) / 1000 + 1_800 + 60 + 7,
        hit_ms: NOW_MS + T0 - 600_000 + 5_000,
    };
    let mut r = Rig::new(size, view(vec![ship("a")]));
    r.all(|c| c.set_pictures(true));
    r.view.plan_limit = Some(limit.clone());
    let tents = |r: &Rig| r.composer.tents_up();
    let mut stood = Vec::new();
    for _ in 0..40 {
        r.run(1);
        stood.push(tents(&r));
    }
    stood.dedup();
    assert_eq!(stood, [0, 2, 1], "{size:?}");
    r.size = if size == SMALL { LARGE } else { SMALL };
    r.run(2);
    r.size = size;
    let many = (0..9).map(|i| ship(&format!("s{i}"))).collect();
    r.view = view(many);
    r.view.plan_limit = Some(limit);
    r.run(6);
    r.hidden_for(40, |_| ());
    assert_eq!(tents(&r), 1);
    r.view.plan_limit = None;
    r.run(4);
    assert_eq!(tents(&r), 0);
    r.tally
}

#[test]
fn the_screen_holds_while_a_fair_stands_on_the_ice() {
    let tally = fair_held(SMALL);
    assert!(tally.patches >= 40 && tally.dories >= 60, "{tally:?}");
}

#[test]
fn the_screen_holds_while_a_fair_stands_where_blocks_are_taken_back() {
    let tally = fair_held(LARGE);
    assert!(tally.patches >= 40 && tally.blocks >= 40, "{tally:?}");
}
