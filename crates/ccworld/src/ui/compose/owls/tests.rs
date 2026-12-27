//! Tests of the owls as the composer flies them: their number follows the keeper's subagents,
//! whole frames at a time.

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

/// The owls shown over the frame of tick `tick`, in a `size` window.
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
        .map(|t| shown(composer, &view, t, SIZE).len())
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
        assert!(
            seen[0] >= 5,
            "they fly home, they do not vanish: {}",
            seen[0]
        );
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
    assert!(back[..20].iter().all(|&n| n >= 4), "{:?}", &back[..20]);
    assert!(back[644] >= 5, "{}", back[644]);
}

/// The most frames in a row in which one of six settled owls is not shown.
fn longest_gap(composer: &mut Composer) -> (usize, u64) {
    let view = fleet(Some(6));
    let mut gone = [0_usize; 6];
    let (mut longest, mut missing) = (0, 0);
    for tick in 0..1200 {
        let owls = shown(composer, &view, tick, SIZE);
        if tick < 450 {
            continue;
        }
        for (slot, run) in (0..).zip(&mut gone) {
            if owls.iter().any(|o| o.key.1 == slot) {
                *run = 0;
            } else {
                *run += 1;
                missing += 1;
                longest = longest.max(*run);
            }
        }
    }
    (longest, missing)
}

/// An owl passing under a label is hidden whole. With the longest label the keeper has, that
/// is 14 ticks at most, under three seconds.
#[test]
fn the_longest_keeper_label_and_a_selected_lighthouse_hide_no_owl_for_long() {
    for selected in [false, true] {
        let mut composer = Composer::new();
        composer.select_lighthouse(selected);
        let (longest, _) = longest_gap(&mut composer);
        assert!(longest <= 14, "selected {selected}: {longest}");
    }
}

#[test]
fn a_window_too_small_for_the_picture_shows_no_owl_and_they_come_back_with_it() {
    let mut composer = Composer::new();
    let view = fleet(Some(6));
    story(&mut composer, Some(6), 0..450);
    assert_eq!(shown(&mut composer, &view, 450, (100, 30)), []);
    assert!(shown(&mut composer, &view, 451, SIZE).len() >= 4);
}

#[test]
fn a_resized_window_has_the_owls_in_their_new_places_at_once() {
    let view = fleet(Some(6));
    let mut composer = Composer::new();
    let wide = (272, 80);
    for tick in 0..450 {
        shown(&mut composer, &view, tick, wide);
    }
    for owl in shown(&mut composer, &view, 449, SIZE) {
        assert!(owl.x >= 0 && owl.x < 2 * 136, "{}", owl.x);
        assert!(owl.y >= 0 && owl.y < 4 * 40, "{}", owl.y);
    }
}
