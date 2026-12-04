use super::{GLIDE_MS, Glide, glide};

#[test]
fn a_glide_starts_at_from_ends_at_to_and_holds() {
    let (a, b) = ((10, 200), (110, 100));
    assert_eq!(glide(a, b, 0), a);
    assert_eq!(glide(a, b, GLIDE_MS), b);
    assert_eq!(glide(a, b, 5_000), b);
}

#[test]
fn a_glide_is_at_the_midpoint_halfway() {
    let (x, y) = glide((0, 100), (100, 0), 500);
    assert!((x - 50).abs() <= 1 && (y - 50).abs() <= 1, "{x},{y}");
}

#[test]
fn a_glide_eases_in_and_out() {
    let (x, _) = glide((0, 0), (1000, 0), 100);
    assert!(x < 100, "slow at the start: {x}");
    let (x, _) = glide((0, 0), (1000, 0), 900);
    assert!(x > 900, "slow at the end: {x}");
}

#[test]
fn a_glide_is_monotone_along_its_segment_both_ways() {
    for (a, b) in [((0, 0), (300, 90)), ((300, 90), (0, 0))] {
        let mut last = a;
        for ms in (0..=1_000).step_by(50) {
            let p = glide(a, b, ms);
            assert!((p.0 - a.0).abs() >= (last.0 - a.0).abs(), "x at {ms}");
            assert!((p.1 - a.1).abs() >= (last.1 - a.1).abs(), "y at {ms}");
            last = p;
        }
    }
}

#[test]
fn the_beam_appears_on_a_first_target_and_goes_with_it() {
    let mut s = None;
    assert_eq!(Glide::step(&mut s, None, 0), None);
    assert_eq!(Glide::step(&mut s, Some((1, (5, 6))), 10), Some((5, 6)));
    assert_eq!(Glide::step(&mut s, None, 20), None);
    assert!(s.is_none());
}

#[test]
fn a_new_key_glides_and_a_new_target_mid_glide_starts_from_the_beam() {
    let mut s = None;
    let (a, b, c) = ((0, 0), (1000, 0), (0, 1000));
    Glide::step(&mut s, Some((1, a)), 0);
    assert_eq!(Glide::step(&mut s, Some((2, b)), 2_000), Some(a));
    let mid = Glide::step(&mut s, Some((2, b)), 2_500);
    assert_eq!(mid, Some(glide(a, b, 500)));
    assert_eq!(Glide::step(&mut s, Some((3, c)), 2_500), mid);
    let from = mid.unwrap_or_default();
    assert_eq!(
        Glide::step(&mut s, Some((3, c)), 3_500),
        Some(glide(from, c, 1_000))
    );
}

#[test]
fn the_same_key_follows_a_moving_spot() {
    let mut s = None;
    Glide::step(&mut s, Some((1, (0, 0))), 5_000);
    assert_eq!(
        Glide::step(&mut s, Some((1, (40, 7))), 6_000),
        Some((40, 7))
    );
    assert_eq!(
        Glide::step(&mut s, Some((1, (41, 7))), 6_200),
        Some((41, 7))
    );
}
