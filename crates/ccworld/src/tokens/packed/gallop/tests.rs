//! Tests for the hinted search against the binary search it stands for.

use super::*;

/// What the search gives for `items` looking for `want` from `hint`, and how many elements it
/// compared.
fn run(items: &[u32], hint: usize, want: u32) -> (Result<usize, usize>, usize) {
    let mut compared = 0;
    let found = search(items, hint, |x| {
        compared += 1;
        x.cmp(&want)
    });
    (found, compared)
}

#[test]
fn it_gives_what_a_binary_search_gives_from_any_hint_for_any_probe() {
    for len in [0_usize, 1, 2, 3, 7, 8, 33] {
        // Even numbers, so that the odd ones and both ends are absent.
        let items: Vec<u32> = (0..len)
            .map(|i| u32::try_from(i * 2 + 2).unwrap())
            .collect();
        for hint in [
            0,
            1,
            len / 2,
            len.saturating_sub(1),
            len,
            len + 5,
            usize::MAX,
        ] {
            for want in 0..=u32::try_from(len * 2 + 3).unwrap() {
                let expect = items.binary_search(&want);
                assert_eq!(run(&items, hint, want).0, expect, "{len} {hint} {want}");
            }
        }
    }
}

#[test]
fn a_neighbour_of_the_hint_takes_few_compares_and_a_far_one_not_many_more_than_a_bisection() {
    let items: Vec<u32> = (0..20_000).map(|i| i * 2).collect();
    assert_eq!(run(&items, 9_000, 18_000), (Ok(9_000), 1));
    assert_eq!(run(&items, 9_000, 18_002), (Ok(9_001), 2));
    assert_eq!(run(&items, 9_000, 18_001), (Err(9_001), 2));
    assert_eq!(run(&items, 9_000, 17_998), (Ok(8_999), 2));
    let (found, compared) = run(&items, 9_000, 18_000 + 12);
    assert_eq!(found, Ok(9_006));
    assert!(compared <= 8, "{compared}");
    let (found, compared) = run(&items, 0, 39_998);
    assert_eq!(found, Ok(19_999));
    assert!(compared <= 2 * 15 + 1, "{compared}");
    let (found, compared) = run(&items, 19_999, 0);
    assert_eq!(found, Ok(0));
    assert!(compared <= 2 * 15 + 1, "{compared}");
}
