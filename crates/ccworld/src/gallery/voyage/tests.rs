use super::*;

#[test]
fn the_entry_is_registered_as_ship_voyage() {
    let names: Vec<&str> = entries().iter().map(|e| e.name).collect();
    let want = [
        "ship-voyage",
        "startup-sail-in",
        "sail-off",
        "gap-fills",
        "home-waters",
    ];
    assert_eq!(names, want);
    for name in names {
        assert!(crate::gallery::registry().iter().any(|e| e.name == name));
    }
}

#[test]
fn the_states_change_after_the_lead_and_each_hold() {
    let began = |n: u64| NOW_MS + (LEAD + n * HOLD) * 200;
    let kind = |i: u64| match activity(i) {
        Activity::Working => "working",
        Activity::Blocked { since_ms, .. } if since_ms == began(0) => "blocked",
        Activity::Done { since_ms } if since_ms == began(1) => "done",
        _ => "other",
    };
    let edges = [
        0,
        LEAD - 1,
        LEAD,
        LEAD + HOLD - 1,
        LEAD + HOLD,
        FRAMES - HOLD - 1,
    ];
    assert_eq!(
        edges.map(kind),
        ["working", "working", "blocked", "blocked", "done", "done"]
    );
    assert_eq!(kind(FRAMES - HOLD), "working");
}

#[test]
fn the_ship_sails_in_small_steps_rests_in_each_slot_and_comes_back_to_where_it_began() {
    let mut spots = Vec::new();
    let mut times = Vec::new();
    story(|c, input, f| {
        assert_eq!(input.view.total, 1);
        assert_eq!(input.t_ms - WARM_MS, input.now_ms - NOW_MS);
        assert_eq!(input.t_ms % 200, 0);
        times.push(input.t_ms);
        assert_eq!((f.cols(), f.rows()), (COLS, ROWS));
        spots.push((c.positions()[0].1, c.positions()[0].2));
    });
    assert_eq!(spots.len(), usize::try_from(FRAMES).unwrap_or(0));
    let want: Vec<u64> = (0..FRAMES).map(|i| WARM_MS + i * 200).collect();
    assert_eq!(times, want, "one frame every 200 ms from the warm-up's end");
    assert_eq!(spots.first(), spots.last(), "back in the same slot");
    let at = |i: u64| spots[usize::try_from(i).unwrap_or(0)];
    let mut rests = vec![at(0)];
    for end in [LEAD + HOLD, LEAD + 2 * HOLD, FRAMES] {
        // Resting in its slot for the last frames of each state.
        assert_eq!(at(end - 1), at(end - 3), "rests by frame {end}");
        rests.push(at(end - 1));
    }
    rests.dedup();
    assert_eq!(rests.len(), 4, "three slots and back: {rests:?}");
    for w in spots.windows(2) {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        // The wooden docks to the gray dock goes round the island and still takes 5 s at most,
        // which needs 9 (docs/decisions/0096).
        assert!(dx.abs() <= 9 && dy.abs() <= 9, "a step of {dx}, {dy}");
    }
    let moving = spots.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(moving >= 30, "{moving} frames under way");
}

/// Each frame's positions, (id, x, y) in picture pixels, of the story `run`.
type Positions = Vec<Vec<(String, i32, i32)>>;

/// What a story hands each frame to.
type Each<'a> = &'a mut dyn FnMut(&Composer, &ComposeInput, &Frame);

/// The positions of every frame of `run`.
fn positions(run: fn(Each)) -> Positions {
    let mut out = Vec::new();
    run(&mut |c, _, _| out.push(c.positions().to_vec()));
    out
}

/// Whether picture x `x` is off the coarse picture, 272 pixels wide.
fn off_picture(x: i32) -> bool {
    !(0..272).contains(&x)
}

/// Whether picture x `x` is within a few pixels of a side of the coarse picture: where a
/// ship sailing in first has half its hull in.
fn at_an_edge(x: i32) -> bool {
    x.min(271 - x) < 8
}

#[test]
fn at_startup_every_ship_sails_in_from_the_nearer_edge_and_is_in_place_by_five_seconds() {
    let all = positions(|each| startup_story(each));
    assert_eq!(all.len(), 28, "0.2 to 5.6 s");
    assert_eq!(all[0], [], "no ship is in the picture at first");
    let last = &all[27];
    assert_eq!(last.len(), 12);
    for end in last {
        let seen: Vec<i32> = all
            .iter()
            .filter_map(|f| f.iter().find(|p| p.0 == end.0).map(|p| p.1))
            .take(2)
            .collect();
        let entered = seen.first().copied().unwrap_or(i32::MIN);
        // One frame earlier it was still outside the picture. A long way in, round the mole's
        // end to an inner berth, makes that frame's step longer than a slow ship's.
        let step = (seen.get(1).copied().unwrap_or(entered) - entered).abs();
        assert!(
            at_an_edge(entered) || entered.min(271 - entered) < step,
            "{} enters at {entered} stepping {step}",
            end.0
        );
        assert_eq!(entered < 136, end.1 < 136, "{} from the nearer edge", end.0);
        assert!(!off_picture(end.1), "{} ends on the picture", end.0);
    }
    // Frame 24 is 5.0 s after the harbour's first frame, which the story leaves out.
    for (i, frame) in all.iter().enumerate().skip(24) {
        assert_eq!(frame, last, "frame {i} still moving");
    }
    assert_ne!(&all[10], last, "under way at 2 s");
}

#[test]
fn a_ship_that_leaves_sails_off_and_the_rest_of_the_fleet_stays_put() {
    let all = positions(|each| sail_off_story(each));
    assert_eq!(all.len(), usize::try_from(SAIL_OFF_FRAMES).unwrap_or(0));
    let ids = |i: u64| -> Vec<String> {
        let mut ids: Vec<String> = all[usize::try_from(i).unwrap_or(0)]
            .iter()
            .map(|p| p.0.clone())
            .collect();
        ids.sort_unstable();
        ids
    };
    let has = |i: u64, id: &str| ids(i).iter().any(|x| x == id);
    assert_eq!(ids(0).len(), 12);
    assert!(has(LEAD - 1, "w3") && !has(LEAD, "w3"), "gone at once");
    assert_eq!(ids(LEAD).len(), 11);
    assert!(has(LEAD + HOLD - 1, "a0") && !has(LEAD + HOLD, "a0"));
    assert!(!has(LEAD + HOLD - 1, "h0") && !has(LEAD + HOLD, "h0"));
    assert!(!has(LEAD + HOLD - 1, "h1") && !has(LEAD + HOLD, "h1"));
    assert_eq!(ids(SAIL_OFF_FRAMES - 1).len(), 12);
    let spot = |i: usize, id: &str| all[i].iter().find(|p| p.0 == id).map(|p| (p.1, p.2));
    let woke = usize::try_from(LEAD + HOLD).unwrap_or(0);
    let end = all.len() - 1;
    for id in ["h0", "h1"] {
        let entered = all
            .iter()
            .find_map(|f| f.iter().find(|p| p.0 == id))
            .map_or((i32::MIN, 0), |p| (p.1, p.2));
        assert!(at_an_edge(entered.0), "{id} enters at {entered:?}");
        assert_ne!(spot(end, id), Some(entered));
        // A voyage of at most 5 s from frame `woke` ends by frame `woke + 25`.
        assert_eq!(spot(end, id), spot(woke + 25, id), "{id} in place");
    }
    for p in &all[0] {
        if ["w3", "a0", "a4"].contains(&p.0.as_str()) {
            continue;
        }
        for (i, frame) in all.iter().enumerate() {
            assert!(frame.contains(p), "{} moved at {i}", p.0);
        }
    }
    // One anchored ship, the last numbered, takes the hidden one's berth; the rest stay.
    assert_eq!(spot(end, "a4"), spot(0, "a0"), "a4 takes a0's berth");
    assert_eq!(spot(woke - 1, "a4"), spot(0, "a4"), "a4 waits its turn");
    for id in ["a1", "a2", "a3"] {
        assert_eq!(spot(end, id), spot(0, id), "{id} stays");
    }
}

#[test]
fn when_ships_go_back_to_sea_one_ship_of_each_area_fills_the_gap() {
    let all = positions(|each| gap_story(each));
    assert_eq!(all.len(), usize::try_from(GAP_FRAMES).unwrap_or(0));
    let spot = |i: usize, id: &str| all[i].iter().find(|p| p.0 == id).map(|p| (p.1, p.2));
    let end = all.len() - 1;
    for (left, mover) in [("b1", "b3"), ("a0", "a4")] {
        assert_eq!(
            spot(end, mover),
            spot(0, left),
            "{mover} takes {left}'s berth"
        );
        assert_ne!(spot(end, left), spot(0, left), "{left} is out at sea");
    }
    for id in ["b2", "a1", "a2", "a3", "w0", "w1", "w2", "w3"] {
        assert_eq!(spot(end, id), spot(0, id), "{id} stays");
    }
}

#[test]
fn a_ship_goes_back_to_its_own_waters_and_to_the_nearest_when_they_are_full() {
    let all = positions(|each| home_story(each));
    assert_eq!(all.len(), usize::try_from(HOME_FRAMES).unwrap_or(0));
    let spot = |i: u64, id: &str| {
        let frame = &all[usize::try_from(i).unwrap_or(0)];
        frame.iter().find(|p| p.0 == id).map(|p| (p.1, p.2))
    };
    for id in ["cli", "docs", "auth", "db"] {
        for i in 0..HOME_FRAMES {
            assert_eq!(spot(i, id), spot(0, id), "{id} moved at {i}");
        }
    }
    // Each state's last frame.
    let [away, back, joined, end] = [1, 2, 3, 4].map(|n| LEAD + n * HOLD - 1);
    assert_ne!(spot(away, "api"), spot(0, "api"));
    assert_eq!(spot(back, "api"), spot(0, "api"), "api is back");
    assert_eq!(spot(end, "api"), spot(0, "api"));
    assert_eq!(spot(joined, "ci"), spot(0, "web"), "ci takes web's slot");
    // web ends west of the island, north of where it first fished.
    let (first, last) = (spot(0, "web"), spot(end, "web"));
    let ((x0, y0), (x1, y1)) = (first.unwrap_or_default(), last.unwrap_or_default());
    assert!(x0 < 136 && x1 < 136, "{first:?} {last:?}");
    assert!(y1 < y0, "{first:?} {last:?}");
}

#[test]
fn the_cap_hides_the_longest_idle_anchored_ship_once_there_are_thirteen() {
    assert!(sail_off_view(LEAD + HOLD - 1).hidden.is_empty());
    let view = sail_off_view(LEAD + HOLD);
    assert_eq!(view.ships.len(), 13);
    assert_eq!(
        view.hidden,
        std::collections::BTreeSet::from(["a0".to_owned()])
    );
    let bar: String = crate::ui::text::top_bar(&view, NOW_MS, LocalTime::utc())
        .iter()
        .map(|(t, _)| t.as_str())
        .collect();
    assert!(
        bar.contains("13 sessions") && bar.contains("+1 hidden"),
        "{bar}"
    );
}
