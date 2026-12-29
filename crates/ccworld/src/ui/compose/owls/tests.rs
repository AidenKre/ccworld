//! Tests of the owls as the composer flies them: their number follows the keeper's subagents,
//! whole frames at a time.

use std::collections::BTreeSet;

use ccworld_term::Sprite;

use crate::bench::synthetic_fleet;
use crate::model::types::{Activity, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;

const NOW_MS: u64 = 1_700_000_000_000;
const SIZE: (u16, u16) = (136, 40);

/// Ships that all have subagents, and a keeper with `agents` of them, or none.
fn fleet(agents: Option<u32>) -> FleetView {
    let mut view = synthetic_fleet(NOW_MS);
    view.ships.truncate(1);
    for ship in &mut view.ships {
        ship.subagents = 3;
    }
    view.keeper = agents.map(|subagents| Session {
        id: "keeper-session".to_string(),
        pid: 9,
        name: "keeper".to_string(),
        activity: Activity::Working,
        tokens_per_min: 999_000,
        subagents,
        ..view.ships[0].clone()
    });
    view
}

/// How many owls `sprites` show: an owl cut by text is more than one of them.
fn owls(sprites: &[Sprite]) -> usize {
    let slots: BTreeSet<u32> = sprites.iter().map(|s| s.key.1 % 6).collect();
    slots.len()
}

/// The owl sprites over the frame of tick `tick`, in a `size` window.
fn shown(composer: &mut Composer, view: &FleetView, tick: u64, size: (u16, u16)) -> Vec<Sprite> {
    let input = ComposeInput {
        view,
        selected: None,
        rename: None,
        notices: &[],
        now_ms: NOW_MS + tick * 200,
        local: LocalTime::utc(),
        t_ms: tick * 200,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
    };
    composer.compose(&input, size.0, size.1);
    let mut all = composer.sprites();
    all.retain(|s| s.key.0 == u64::MAX);
    all
}

/// The owls shown in each of the frames `ticks` with a keeper as `agents` says.
fn story(composer: &mut Composer, agents: Option<u32>, ticks: std::ops::Range<u64>) -> Vec<usize> {
    let view = fleet(agents);
    ticks
        .map(|t| owls(&shown(composer, &view, t, SIZE)))
        .collect()
}

#[test]
fn an_owl_flies_for_each_subagent_of_the_keeper_and_none_for_a_ship() {
    for (agents, owls) in [
        (None, 0),
        (Some(0), 0),
        (Some(1), 1),
        (Some(4), 4),
        (Some(9), 6),
    ] {
        let seen = story(&mut Composer::new(), agents, 0..600);
        // Agents already running when ccworld starts: their owls come out of the lighthouse.
        assert_eq!(seen[0], 0, "{agents:?}");
        assert_eq!(seen[599], owls, "{agents:?}");
        assert!(seen.iter().all(|&n| n <= owls), "{agents:?}");
    }
}

#[test]
fn owls_go_home_when_the_keeper_ends_or_is_replaced_by_one_with_no_agents() {
    for after in [None, Some(0)] {
        let mut composer = Composer::new();
        story(&mut composer, Some(6), 0..450);
        let seen = story(&mut composer, after, 450..900);
        assert_eq!(seen[0], 6, "they fly home, they do not vanish: {after:?}");
        assert_eq!(seen[449], 0, "{after:?}");
    }
}

#[test]
fn a_count_that_drops_and_rises_at_once_leaves_the_owls_out() {
    let mut composer = Composer::new();
    story(&mut composer, Some(6), 0..450);
    let dropped = story(&mut composer, Some(0), 450..455);
    let back = story(&mut composer, Some(6), 455..1100);
    assert!(dropped.iter().chain(&back).all(|&n| n <= 6));
    assert_eq!(dropped, [6; 5]);
    assert_eq!(back[..20], [6; 20]);
    assert_eq!(back[644], 6);
}

/// An owl passing under the keeper's label, the longest it has here, goes behind it: it
/// shows in the cells the label leaves, so it is never out of sight.
#[test]
fn the_longest_keeper_label_and_a_selected_lighthouse_hide_no_owl() {
    for selected in [false, true] {
        let mut composer = Composer::new();
        composer.select_lighthouse(selected);
        let view = fleet(Some(6));
        let mut behind = 0;
        for tick in 0..1200 {
            let sprites = shown(&mut composer, &view, tick, SIZE);
            if tick < 450 {
                continue;
            }
            assert_eq!(owls(&sprites), 6, "selected {selected}, tick {tick}");
            behind += sprites.iter().filter(|s| s.clip.is_some()).count();
        }
        // Without this the label could have stopped crossing the circle unnoticed.
        assert!(behind > 0, "selected {selected}: no owl passed behind text");
    }
}

#[test]
fn a_window_too_small_for_the_picture_shows_no_owl_and_they_come_back_with_it() {
    let mut composer = Composer::new();
    let view = fleet(Some(6));
    story(&mut composer, Some(6), 0..450);
    assert_eq!(shown(&mut composer, &view, 450, (100, 30)), []);
    assert_eq!(owls(&shown(&mut composer, &view, 451, SIZE)), 6);
}

#[test]
fn a_resized_window_has_the_owls_in_their_new_places_at_once() {
    let view = fleet(Some(6));
    let mut composer = Composer::new();
    let wide = (272, 80);
    for tick in 0..450 {
        shown(&mut composer, &view, tick, wide);
    }
    let resized = shown(&mut composer, &view, 449, SIZE);
    assert_eq!(owls(&resized), 6);
    for owl in resized {
        assert!(owl.x >= 0 && owl.x < 2 * 136, "{}", owl.x);
        assert!(owl.y >= 0 && owl.y < 4 * 40, "{}", owl.y);
    }
}
