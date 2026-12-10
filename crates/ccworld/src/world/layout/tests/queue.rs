//! The queue for the two docks: who takes a berth, who waits in the anchorage and who moves.
//! Must not know: sessions; ships here are ids with an area and a rank.

use std::collections::BTreeMap;

use super::super::{ANCHORAGE, Area, CALM, Layout, URGENT};

/// What a done ship arrives with: it is served before a ship that was anchored or limited.
const DONE: u8 = 1;
/// What an anchored or limited ship arrives with.
const IDLE: u8 = 0;

/// A call of ships that all want `area`, each with its id and rank.
fn want(area: Area, ships: &[(&'static str, u8)]) -> Vec<(&'static str, Option<Area>, u8)> {
    ships
        .iter()
        .map(|&(id, rank)| (id, Some(area), rank))
        .collect()
}

/// Where each of `ids` lies now.
fn at(layout: &Layout, ids: &[&str]) -> Vec<Option<(Area, usize)>> {
    ids.iter().map(|id| layout.held(id)).collect()
}

/// The three berths of the calm dock, held by `a`, `b`, `c` in that order, each with `rank`.
fn full_calm(rank: u8) -> Layout {
    let mut l = Layout::new();
    l.place_ranked(&want(Area::Calm, &[("a", rank), ("b", rank), ("c", rank)]));
    l
}

#[test]
fn neither_dock_takes_the_others_ships_even_with_free_berths() {
    let mut l = Layout::new();
    // Five ships want three berths: the two over wait in the anchorage, though both wharves lie
    // empty.
    let calm = want(
        Area::Calm,
        &[
            ("a", IDLE),
            ("b", IDLE),
            ("c", IDLE),
            ("d", IDLE),
            ("e", IDLE),
        ],
    );
    let got = l.place_ranked(&calm);
    assert_eq!(got[..3], CALM.map(Some));
    assert_eq!(got[3..], [Some(ANCHORAGE[0]), Some(ANCHORAGE[1])]);
    assert_eq!(l.held("d"), Some((Area::Anchorage, 0)));
    // The same for the wharves, with the calm dock empty.
    let mut l = Layout::new();
    let urgent = want(Area::Pier, &[("a", IDLE), ("b", IDLE), ("c", IDLE)]);
    let got = l.place_ranked(&urgent);
    assert_eq!(got[..2], URGENT.map(Some));
    assert_eq!(got[2], Some(ANCHORAGE[0]));
}

#[test]
fn the_anchorage_holds_only_what_does_not_fit_its_dock() {
    let l = full_calm(IDLE);
    assert!(
        ["a", "b", "c"]
            .iter()
            .all(|id| l.held(id).map(|h| h.0) == Some(Area::Calm))
    );
    let mut l = Layout::new();
    l.place_ranked(&want(Area::Pier, &[("w", IDLE), ("x", IDLE), ("y", IDLE)]));
    assert_eq!(
        at(&l, &["w", "x", "y"]),
        [
            Some((Area::Pier, 0)),
            Some((Area::Pier, 1)),
            Some((Area::Anchorage, 0)),
        ]
    );
    // A ship that waits still wants its dock.
    assert_eq!(l.wants("y"), Some(Area::Pier));
    assert_eq!(l.wants("w"), Some(Area::Pier));
    assert_eq!(l.wants("nobody"), None);
}

#[test]
fn a_done_ship_at_a_full_calm_dock_moves_out_the_highest_numbered_idle_one() {
    let mut l = full_calm(IDLE);
    let mut call = want(Area::Calm, &[("a", IDLE), ("b", IDLE), ("c", IDLE)]);
    call.push(("d", Some(Area::Calm), DONE));
    let got = l.place_ranked(&call);
    assert_eq!(
        got[3],
        Some(CALM[2]),
        "the newcomer takes the number c gave up"
    );
    assert_eq!(
        at(&l, &["a", "b", "c"]),
        [
            Some((Area::Calm, 0)),
            Some((Area::Calm, 1)),
            Some((Area::Anchorage, 0)),
        ]
    );
    assert_eq!(
        l.wants("c"),
        Some(Area::Calm),
        "c waits for its berth again"
    );
}

#[test]
fn only_a_ship_of_lower_rank_is_moved_and_the_highest_of_those() {
    let mut l = Layout::new();
    // a, b and c lie in that order; a and c are done and b is idle, so only b can give way,
    // though c has the highest number.
    l.place_ranked(&[("a", Some(Area::Calm), DONE), ("b", Some(Area::Calm), IDLE)]);
    let mut call = want(Area::Calm, &[("a", DONE), ("b", IDLE), ("c", DONE)]);
    l.place_ranked(&call);
    assert_eq!(l.held("c"), Some((Area::Calm, 2)));
    call.push(("d", Some(Area::Calm), DONE));
    l.place_ranked(&call);
    assert_eq!(
        at(&l, &["a", "b", "c", "d"]),
        [
            Some((Area::Calm, 0)),
            Some((Area::Anchorage, 0)),
            Some((Area::Calm, 2)),
            Some((Area::Calm, 1)),
        ]
    );
}

#[test]
fn a_ship_of_the_same_or_lower_rank_moves_nobody_and_waits() {
    for (seated, arriving) in [(DONE, DONE), (DONE, IDLE), (IDLE, IDLE)] {
        let mut l = full_calm(seated);
        let mut call = want(Area::Calm, &[("a", seated), ("b", seated), ("c", seated)]);
        call.push(("d", Some(Area::Calm), arriving));
        l.place_ranked(&call);
        assert_eq!(
            l.held("d"),
            Some((Area::Anchorage, 0)),
            "{seated} {arriving}"
        );
        let seated: Vec<_> = (0..3).map(|i| Some((Area::Calm, i))).collect();
        assert_eq!(at(&l, &["a", "b", "c"]), seated);
    }
}

#[test]
fn rank_counts_at_arrival_only() {
    // Seated done, then called with the rank of an idle ship, as a visit turns done into
    // anchored: the rank it came with still holds, and a done ship moves nobody.
    let mut l = full_calm(DONE);
    let mut call = want(Area::Calm, &[("a", IDLE), ("b", IDLE), ("c", IDLE)]);
    call.push(("d", Some(Area::Calm), DONE));
    l.place_ranked(&call);
    assert_eq!(
        at(&l, &["a", "b", "c", "d"]),
        [
            Some((Area::Calm, 0)),
            Some((Area::Calm, 1)),
            Some((Area::Calm, 2)),
            Some((Area::Anchorage, 0)),
        ]
    );
    // Seated idle, then called as done: it still gives way.
    let mut l = full_calm(IDLE);
    let mut call = want(Area::Calm, &[("a", DONE), ("b", DONE), ("c", DONE)]);
    call.push(("d", Some(Area::Calm), DONE));
    l.place_ranked(&call);
    assert_eq!(l.held("c"), Some((Area::Anchorage, 0)));
    assert_eq!(l.held("d"), Some((Area::Calm, 2)));
}

/// Four ships hold the calm dock's... three berths, and three wait: `w1` idle, `w2` done, `w3`
/// idle, in anchorage numbers 0, 1 and 2.
fn crowded() -> Layout {
    let mut l = Layout::new();
    let mut fleet = want(Area::Calm, &[("a", DONE), ("b", DONE), ("c", DONE)]);
    for (id, rank) in [("w1", IDLE), ("w2", DONE), ("w3", IDLE)] {
        fleet.push((id, Some(Area::Calm), rank));
        l.place_ranked(&fleet);
    }
    assert_eq!(
        at(&l, &["w1", "w2", "w3"]),
        [
            Some((Area::Anchorage, 0)),
            Some((Area::Anchorage, 1)),
            Some((Area::Anchorage, 2)),
        ]
    );
    l
}

/// What `crowded` is without the ship `gone`.
fn without(gone: &str) -> Vec<(&'static str, Option<Area>, u8)> {
    [
        ("a", DONE),
        ("b", DONE),
        ("c", DONE),
        ("w1", IDLE),
        ("w2", DONE),
        ("w3", IDLE),
    ]
    .into_iter()
    .filter(|&(id, _)| id != gone)
    .map(|(id, rank)| (id, Some(Area::Calm), rank))
    .collect()
}

#[test]
fn a_berth_that_frees_goes_to_the_waiting_ship_of_the_highest_rank() {
    let mut l = crowded();
    l.place_ranked(&without("b"));
    assert_eq!(
        l.held("w2"),
        Some((Area::Calm, 1)),
        "the done ship takes the freed number"
    );
    // Its anchorage number is closed up by the highest, which is the one move besides it.
    assert_eq!(
        at(&l, &["w1", "w3"]),
        [Some((Area::Anchorage, 0)), Some((Area::Anchorage, 1))]
    );
    assert_eq!(
        at(&l, &["a", "c"]),
        [Some((Area::Calm, 0)), Some((Area::Calm, 2))]
    );
}

#[test]
fn of_equal_rank_the_highest_anchorage_number_takes_the_berth_and_nobody_else_moves() {
    let mut l = Layout::new();
    let mut fleet = want(Area::Calm, &[("a", IDLE), ("b", IDLE), ("c", IDLE)]);
    for id in ["w1", "w2", "w3"] {
        fleet.push((id, Some(Area::Calm), IDLE));
        l.place_ranked(&fleet);
    }
    fleet.remove(0);
    l.place_ranked(&fleet);
    assert_eq!(l.held("w3"), Some((Area::Calm, 0)));
    assert_eq!(
        at(&l, &["w1", "w2"]),
        [Some((Area::Anchorage, 0)), Some((Area::Anchorage, 1))]
    );
    assert_eq!(
        at(&l, &["b", "c"]),
        [Some((Area::Calm, 1)), Some((Area::Calm, 2))]
    );
}

#[test]
fn with_nobody_waiting_the_highest_berth_moves_into_the_gap() {
    let mut l = full_calm(IDLE);
    l.place_ranked(&want(Area::Calm, &[("b", IDLE), ("c", IDLE)]));
    assert_eq!(
        at(&l, &["b", "c"]),
        [Some((Area::Calm, 1)), Some((Area::Calm, 0))]
    );
}

#[test]
fn arrivals_in_one_call_are_served_by_rank_then_in_call_order() {
    let mut l = Layout::new();
    let fleet = [
        ("i1", IDLE),
        ("i2", IDLE),
        ("d1", DONE),
        ("d2", DONE),
        ("d3", DONE),
        ("i3", IDLE),
    ];
    l.place_ranked(&want(Area::Calm, &fleet));
    let ids = ["i1", "i2", "d1", "d2", "d3", "i3"];
    assert_eq!(
        at(&l, &ids),
        [
            Some((Area::Anchorage, 0)),
            Some((Area::Anchorage, 1)),
            Some((Area::Calm, 0)),
            Some((Area::Calm, 1)),
            Some((Area::Calm, 2)),
            Some((Area::Anchorage, 2)),
        ]
    );
}

#[test]
fn a_freed_berth_goes_to_an_arrival_of_higher_rank_before_a_waiting_ship() {
    let mut l = Layout::new();
    let mut fleet = want(
        Area::Calm,
        &[("a", IDLE), ("b", IDLE), ("c", IDLE), ("w", IDLE)],
    );
    l.place_ranked(&fleet);
    // a leaves as a done ship comes: it is served before w, which waits on.
    fleet.remove(0);
    fleet.push(("d", Some(Area::Calm), DONE));
    l.place_ranked(&fleet);
    assert_eq!(l.held("d"), Some((Area::Calm, 0)));
    assert_eq!(l.held("w"), Some((Area::Anchorage, 0)));
    // With equal rank the waiting ship comes first.
    let mut l = Layout::new();
    let mut fleet = want(
        Area::Calm,
        &[("a", IDLE), ("b", IDLE), ("c", IDLE), ("w", IDLE)],
    );
    l.place_ranked(&fleet);
    fleet.remove(0);
    fleet.push(("n", Some(Area::Calm), IDLE));
    l.place_ranked(&fleet);
    assert_eq!(l.held("w"), Some((Area::Calm, 0)));
    assert_eq!(l.held("n"), Some((Area::Anchorage, 0)));
}

#[test]
fn a_ship_with_no_area_is_not_moved_for_anyone() {
    let mut l = full_calm(IDLE);
    // c has errored, so it is called with no area, and a done ship arrives: b gives way, not c.
    let call = [
        ("a", Some(Area::Calm), IDLE),
        ("b", Some(Area::Calm), IDLE),
        ("c", None, IDLE),
        ("d", Some(Area::Calm), DONE),
    ];
    l.place_ranked(&call);
    assert_eq!(
        at(&l, &["a", "b", "c", "d"]),
        [
            Some((Area::Calm, 0)),
            Some((Area::Anchorage, 0)),
            Some((Area::Calm, 2)),
            Some((Area::Calm, 1)),
        ]
    );
    // A waiting ship that has errored takes no berth when one frees.
    let call = [
        ("a", Some(Area::Calm), IDLE),
        ("b", None, IDLE),
        ("c", None, IDLE),
        ("d", Some(Area::Calm), DONE),
    ];
    l.place_ranked(&call[..1]);
    l.place_ranked(&call);
    assert_eq!(l.held("b"), Some((Area::Anchorage, 0)));
}

#[test]
fn a_waiting_ship_that_wants_another_area_gives_up_its_anchorage_number() {
    let mut l = full_calm(IDLE);
    let mut call = want(Area::Calm, &[("a", IDLE), ("b", IDLE), ("c", IDLE)]);
    call.push(("w", Some(Area::Calm), IDLE));
    l.place_ranked(&call);
    assert_eq!(l.held("w"), Some((Area::Anchorage, 0)));
    call[3] = ("w", Some(Area::Pier), IDLE);
    l.place_ranked(&call);
    assert_eq!(l.held("w"), Some((Area::Pier, 0)));
    assert_eq!(l.wants("w"), Some(Area::Pier));
}

#[test]
fn a_full_anchorage_gives_a_done_ship_nowhere_to_send_the_one_it_would_move() {
    let ids = [
        "n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7", "n8", "n9", "n10", "n11",
    ];
    let mut call: Vec<(&str, Option<Area>, u8)> = ids
        .iter()
        .map(|&id| (id, Some(Area::Anchorage), IDLE))
        .collect();
    call.extend(want(Area::Calm, &[("a", IDLE), ("b", IDLE), ("c", IDLE)]));
    let mut l = Layout::new();
    let got = l.place_ranked(&call);
    assert_eq!(got[12..15], CALM.map(Some));
    // The anchorage holds twelve, so the ship that would go there cannot, and the done one
    // stays out; nobody moves.
    call.push(("d", Some(Area::Calm), DONE));
    let got = l.place_ranked(&call);
    assert_eq!(got[12..15], CALM.map(Some));
    assert_eq!(got[15], None);
    assert_eq!(l.held("d"), None);
    // An idle ship that fits neither is unplaced too.
    call[15] = ("d", Some(Area::Calm), IDLE);
    assert_eq!(l.place_ranked(&call)[15], None);
}

#[test]
fn place_serves_the_ships_of_a_call_in_the_order_listed() {
    let ships = [
        ("a", Some(Area::Calm)),
        ("b", Some(Area::Calm)),
        ("c", Some(Area::Calm)),
        ("d", Some(Area::Calm)),
    ];
    let ranked: Vec<(&str, Option<Area>, u8)> = ships.iter().map(|&(i, a)| (i, a, IDLE)).collect();
    let (mut one, mut two) = (Layout::new(), Layout::new());
    assert_eq!(one.place(&ships), two.place_ranked(&ranked));
    assert_eq!(one.held("d"), Some((Area::Anchorage, 0)));
}

/// A fixed stream of pseudo-random numbers.
struct Draws(u64);

impl Draws {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from((self.0 >> 33) % n as u64).unwrap_or(0)
    }
}

#[test]
fn any_run_keeps_each_ship_in_its_own_docks_places_leaves_no_gap_and_serves_free_berths() {
    let names: Vec<String> = (0..14).map(|i| format!("ship-{i}")).collect();
    let wants = [
        None,
        Some(Area::Fishing),
        Some(Area::Anchorage),
        Some(Area::Pier),
        Some(Area::Calm),
        Some(Area::Calm),
    ];
    for seed in 0..40 {
        let mut draws = Draws(seed);
        let mut layout = Layout::new();
        let mut areas: Vec<Option<Area>> = vec![None; names.len()];
        let mut ranks = vec![IDLE; names.len()];
        for tick in 0..60 {
            for _ in 0..=(seed % 3) {
                let ship = draws.below(names.len());
                areas[ship] = wants[draws.below(wants.len())];
                ranks[ship] = u8::try_from(draws.below(2)).unwrap_or(0);
            }
            let fleet: Vec<(&str, Option<Area>, u8)> = names
                .iter()
                .enumerate()
                .map(|(i, id)| (id.as_str(), areas[i], ranks[i]))
                .collect();
            let got = layout.place_ranked(&fleet);
            let at = format!("seed {seed} tick {tick}");
            let mut held: BTreeMap<Area, Vec<usize>> = BTreeMap::new();
            for (&(id, ..), slot) in fleet.iter().zip(&got) {
                let Some((area, number)) = layout.held(id) else {
                    assert_eq!(*slot, None, "{at}: {id}");
                    continue;
                };
                let want = layout.wants(id);
                held.entry(area).or_default().push(number);
                // A ship lies where it wants, or in the anchorage waiting for the dock it wants.
                assert!(
                    want == Some(area)
                        || (area == Area::Anchorage
                            && matches!(want, Some(Area::Calm | Area::Pier))),
                    "{at}: {id} {area:?} wants {want:?}"
                );
            }
            for (area, mut numbers) in held {
                numbers.sort_unstable();
                let first: Vec<usize> = (0..numbers.len()).collect();
                assert_eq!(numbers, first, "{at}: {area:?} has a gap");
            }
            // A dock with a free berth has nobody waiting for it who is able to move.
            for (dock, table) in [(Area::Calm, CALM.len()), (Area::Pier, URGENT.len())] {
                let seated = fleet
                    .iter()
                    .filter(|(id, ..)| layout.held(id).map(|h| h.0) == Some(dock))
                    .count();
                let waiting = fleet
                    .iter()
                    .filter(|(id, area, _)| {
                        area.is_some()
                            && layout.held(id).map(|h| h.0) == Some(Area::Anchorage)
                            && layout.wants(id) == Some(dock)
                    })
                    .count();
                assert!(
                    seated >= table.min(seated + waiting),
                    "{at}: {dock:?} has {seated} of {table} with {waiting} waiting"
                );
            }
        }
    }
}
