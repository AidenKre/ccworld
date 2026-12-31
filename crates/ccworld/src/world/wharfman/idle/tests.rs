//! Tests of when a man who stands moves, and how.

use super::*;

/// The steps of a whole round of movements of the man of `place`, with what he does.
fn moves(at: fn(u64, usize) -> Pose, still: Pose, place: usize) -> Vec<(u64, Pose)> {
    (0..225)
        .map(|step| (step, at(step, place)))
        .filter(|m| m.1 != still)
        .collect()
}

#[test]
fn a_man_who_waits_stamps_looks_round_and_lifts_his_lantern_in_turn() {
    let (near, far) = (Pose::Stamp(true), Pose::Stamp(false));
    let mut want = vec![(40, near), (42, far), (44, near)];
    want.extend((115..120).map(|s| (s, Pose::Glance)));
    want.extend((190..194).map(|s| (s, Pose::Lift)));
    assert_eq!(moves(waiting, Pose::Stand, 0), want);
    let round = |place| -> Vec<Pose> { (0..225).map(|s| waiting(s, place)).collect() };
    let again: Vec<Pose> = (225..450).map(|s| waiting(s, 0)).collect();
    assert_eq!(round(0), again, "and so on");
}

#[test]
fn a_man_at_the_fire_rubs_his_hands_and_stamps_in_turn() {
    let want = [
        (40, Pose::WarmStamp),
        (42, Pose::WarmStamp),
        (115, Pose::Rub),
        (117, Pose::Rub),
        (119, Pose::Rub),
        (190, Pose::WarmStamp),
        (192, Pose::WarmStamp),
    ];
    assert_eq!(moves(warming, Pose::Warm, 0), want);
}

#[test]
fn no_two_men_move_together_and_each_keeps_still_nearly_always() {
    for (at, still) in [
        (waiting as fn(u64, usize) -> Pose, Pose::Stand),
        (warming, Pose::Warm),
    ] {
        let of = |place| moves(at, still, place);
        for place in 0..4 {
            assert!((5..=12).contains(&of(place).len()), "place {place}");
            for other in 0..place {
                let theirs = of(other);
                let meets = |m: &(u64, Pose)| theirs.iter().any(|t| t.0 == m.0);
                assert!(!of(place).iter().any(meets), "{place} and {other}");
            }
        }
    }
}

#[test]
fn a_clock_at_its_end_is_still_a_time() {
    assert_eq!(waiting(u64::MAX, 0), waiting(u64::MAX - 1, 0));
}
