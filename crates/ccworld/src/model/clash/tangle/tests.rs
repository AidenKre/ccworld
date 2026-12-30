//! Tests for the numbers of tangles.

use super::*;

/// Clashes as (told, other, the number held), by the id of the session told.
fn clashes(named: &[(&str, &str, u32)]) -> BTreeMap<String, Clash> {
    let clash = |&(id, other, tangle): &(&str, &str, u32)| {
        let clash = Clash {
            other: other.to_owned(),
            file: "x".to_owned(),
            at_ms: 1,
            until_ms: 2,
            weak: false,
            tangle,
        };
        (id.to_owned(), clash)
    };
    named.iter().map(clash).collect()
}

/// The numbers `now`, as (told, other), gets after `before`, when the clashes told are all.
fn numbered(before: &[(&str, &str, u32)], now: &[(&str, &str)]) -> Vec<(String, u32)> {
    numbered_with(before, now, &[])
}

/// The numbers `now`, as (told, other), gets after `before`, when the pairs `untold` clash too.
fn numbered_with(
    before: &[(&str, &str, u32)],
    now: &[(&str, &str)],
    untold: &[(&str, &str)],
) -> Vec<(String, u32)> {
    let fresh: Vec<_> = now.iter().map(|&(id, other)| (id, other, 0)).collect();
    let mut met: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for &(id, other) in now.iter().chain(untold) {
        met.entry(id.to_owned())
            .or_default()
            .insert(other.to_owned());
    }
    let mut now = clashes(&fresh);
    number(&clashes(before), &met, &mut now);
    now.into_iter().map(|(id, c)| (id, c.tangle)).collect()
}

fn want(ids: &[(&str, u32)]) -> Vec<(String, u32)> {
    ids.iter().map(|&(id, n)| (id.to_owned(), n)).collect()
}

#[test]
fn both_sessions_of_a_pair_get_one_number_and_each_pair_its_own() {
    let got = numbered(
        &[],
        &[
            ("a", "f"),
            ("b", "d"),
            ("c", "e"),
            ("d", "b"),
            ("e", "c"),
            ("f", "a"),
        ],
    );
    let all = [("a", 0), ("b", 1), ("c", 2), ("d", 1), ("e", 2), ("f", 0)];
    assert_eq!(got, want(&all));
}

#[test]
fn sessions_joined_by_a_chain_of_clashes_are_one_tangle() {
    // `c` is told of `a`, which is told of `b`; `e` joins two pairs seen before it.
    let got = numbered(
        &[],
        &[("a", "b"), ("b", "a"), ("c", "a"), ("x", "y"), ("y", "x")],
    );
    assert_eq!(
        got,
        want(&[("a", 0), ("b", 0), ("c", 0), ("x", 1), ("y", 1)])
    );
    let got = numbered(
        &[],
        &[
            ("a", "b"),
            ("b", "a"),
            ("c", "d"),
            ("d", "c"),
            ("e", "c"),
            ("f", "a"),
        ],
    );
    let two = [("a", 0), ("b", 0), ("c", 1), ("d", 1), ("e", 1), ("f", 0)];
    assert_eq!(got, want(&two));
    let got = numbered(&[], &[("a", "z"), ("b", "y"), ("y", "z"), ("z", "a")]);
    assert_eq!(got, want(&[("a", 0), ("b", 0), ("y", 0), ("z", 0)]));
}

#[test]
fn a_clash_nobody_is_told_of_joins_two_pairs() {
    let pairs = [("a", "b"), ("b", "a"), ("c", "d"), ("d", "c")];
    let two = [("a", 0), ("b", 0), ("c", 1), ("d", 1)];
    assert_eq!(numbered(&[], &pairs), want(&two));
    let got = numbered_with(&[], &pairs, &[("b", "c"), ("c", "b")]);
    assert_eq!(got, want(&[("a", 0), ("b", 0), ("c", 0), ("d", 0)]));
}

#[test]
fn a_pair_keeps_its_number_while_others_come_and_go() {
    let before = [("a", "b", 0), ("b", "a", 0), ("m", "n", 1), ("n", "m", 1)];
    let got = numbered(&before, &[("m", "n"), ("n", "m")]);
    assert_eq!(got, want(&[("m", 1), ("n", 1)]), "the first is over");
    // The new pair comes first by its ids, and must not take the number the old one holds.
    let got = numbered(
        &before[2..],
        &[("c", "d"), ("d", "c"), ("m", "n"), ("n", "m")],
    );
    assert_eq!(got, want(&[("c", 0), ("d", 0), ("m", 1), ("n", 1)]));
    let held = [("m", "n", 0), ("n", "m", 0)];
    let got = numbered(&held, &[("c", "d"), ("d", "c"), ("m", "n"), ("n", "m")]);
    assert_eq!(got, want(&[("c", 1), ("d", 1), ("m", 0), ("n", 0)]));
}

#[test]
fn a_session_that_goes_from_one_clash_to_another_brings_its_number() {
    let before = [("a", "b", 3), ("b", "a", 3)];
    let got = numbered(&before, &[("a", "c"), ("c", "a")]);
    assert_eq!(got, want(&[("a", 3), ("c", 3)]));
}

#[test]
fn tangles_that_join_go_on_under_the_lower_number() {
    let before = [("a", "b", 2), ("b", "a", 2), ("c", "d", 1), ("d", "c", 1)];
    let got = numbered(&before, &[("a", "b"), ("b", "c"), ("c", "b"), ("d", "c")]);
    assert_eq!(got, want(&[("a", 1), ("b", 1), ("c", 1), ("d", 1)]));
}

#[test]
fn when_a_tangle_parts_one_side_keeps_the_number_and_the_other_gets_a_free_one() {
    let before = [
        ("a", "b", 0),
        ("b", "c", 0),
        ("c", "b", 0),
        ("d", "c", 0),
        ("x", "y", 1),
        ("y", "x", 1),
    ];
    let got = numbered(
        &before,
        &[
            ("a", "b"),
            ("b", "a"),
            ("c", "d"),
            ("d", "c"),
            ("x", "y"),
            ("y", "x"),
        ],
    );
    let all = [("a", 0), ("b", 0), ("c", 2), ("d", 2), ("x", 1), ("y", 1)];
    assert_eq!(got, want(&all));
}
