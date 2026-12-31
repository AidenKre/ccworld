use super::super::fleet_draw::ShipDraw;
use super::super::geo::View;
use super::super::ship::{Rig, hull_len};
use super::tests::{LOW, at_ms, count, dories, ship};
use super::{Crews, DoryPhase, FLEET_DORIES, fair_shares, spot};

#[test]
fn spots_on_both_sides_and_bow_directions_are_pinned() {
    let hull = hull_len(Rig::Ship);
    assert_eq!(spot(5, 0, hull), (9728, 0, false));
    assert_eq!(spot(5, 3, hull), (-13312, 4608, true));
    assert_eq!(spot(5, 4, hull), (9728, -4608, true));
    assert_eq!(spot(5, 5, hull), (-13312, -4608, true));
}

#[test]
fn the_sway_moves_a_fishing_dory_both_ways_along_the_ship() {
    let view = View::new(2);
    let mut s = ship(0, 5);
    let mut at = |ms| dories(&view, &mut s, DoryPhase::Out, at_ms(ms))[0];
    assert_eq!(at(0), (308, 239));
    assert_eq!(at(4_000), (311, 239));
    assert_eq!(at(12_000), (306, 239));
}

#[test]
fn a_crew_is_not_empty_once_a_ship_has_one() {
    let mut crews = Crews::new();
    crews.advance(&mut [ship(0, 1)], 0);
    assert!(!crews.is_empty());
}

#[test]
fn the_fleet_shares_its_dories_one_at_a_time_in_turn() {
    assert_eq!(fair_shares(&[12, 12, 12], 6), [2, 2, 2]);
    assert_eq!(fair_shares(&[1, 12, 0, 3], 9), [1, 5, 0, 3]);
    assert_eq!(fair_shares(&[2, 1], 12), [2, 1]);
    assert_eq!(fair_shares(&[5], 0), [0]);
}

#[test]
fn twelve_ships_with_twelve_subagents_each_lower_only_the_fleet_cap() {
    let mut crews = Crews::new();
    let mut draws: Vec<ShipDraw> = (1..=12).map(|k| ship(12, k)).collect();
    crews.advance(&mut draws, 0);
    let out = |d: &ShipDraw| {
        let on = |p: &&DoryPhase| **p != DoryPhase::Aboard;
        d.fx.crew.phases.iter().filter(on).count()
    };
    assert_eq!(draws.iter().map(out).sum::<usize>(), FLEET_DORIES);
    assert!(draws.iter().take(FLEET_DORIES).all(|d| out(d) == 1));
}

#[test]
fn a_ship_underway_gives_its_share_to_the_others() {
    let mut crews = Crews::new();
    let mut draws = [ship(12, 1), ship(12, 2)];
    draws[0].fx.underway = true;
    crews.advance(&mut draws, 0);
    assert_eq!(count(&draws, LOW), 0);
    assert_eq!(
        draws[1]
            .fx
            .crew
            .phases
            .iter()
            .filter(|p| **p == LOW)
            .count(),
        FLEET_DORIES
    );
}

#[test]
fn the_fleet_cap_goes_to_the_lowest_keys_whatever_the_slice_order() {
    let mut crews = Crews::new();
    let mut draws: Vec<ShipDraw> = (1..=12).rev().map(|k| ship(12, k)).collect();
    crews.advance(&mut draws, 0);
    let out = |d: &ShipDraw| d.fx.crew.phases.iter().any(|p| *p != DoryPhase::Aboard);
    let keyed: Vec<(u64, bool)> = draws.iter().map(|d| (d.key, out(d))).collect();
    assert!(
        keyed
            .iter()
            .all(|(key, has)| *has == (*key <= FLEET_DORIES as u64))
    );
    assert_eq!(keyed.iter().filter(|k| k.1).count(), FLEET_DORIES);
}

#[test]
fn a_crew_is_in_use_up_to_its_last_dory_that_is_not_aboard() {
    let mut crews = Crews::new();
    assert_eq!(crews.in_use(7), 0);
    let mut in_use = |subagents, t_ms| {
        crews.advance(&mut [ship(subagents, 7)], t_ms);
        (crews.in_use(7), crews.in_use(8))
    };
    assert_eq!(in_use(0, 0), (0, 0));
    assert_eq!(in_use(2, 200), (2, 0));
    // Two row home while two others leave: all four are on the water.
    assert_eq!(in_use(2, 5_000), (2, 0));
    assert_eq!(in_use(0, 5_200), (2, 0));
    assert_eq!(in_use(2, 5_400), (4, 0));
    assert_eq!(in_use(0, 10_000), (4, 0));
    assert_eq!(in_use(0, 15_000), (0, 0));
}
