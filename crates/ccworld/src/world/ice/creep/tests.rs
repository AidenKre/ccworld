use super::{Creep, GROW_MS, GROW_STEP_MS, GROW_STEPS, OPENING_MS};
use crate::world::ice::{ICE_FULL, THAW_MS, THAW_STEP_MS};

/// The shares shown at each of `times` by one creep that is asked for `asked` throughout.
fn shown(mut creep: Creep, asked: u16, times: &[u64]) -> Vec<u16> {
    times.iter().map(|&t| creep.share(asked, t)).collect()
}

#[test]
fn a_creep_that_is_off_shows_what_it_is_asked() {
    for t in [0, 200, 4_000, 99_000] {
        assert_eq!(Creep::Off.share(960, t), 960);
        assert_eq!(Creep::default().share(0, t), 0);
    }
}

#[test]
fn the_ice_starts_at_nothing_and_climbs_a_step_at_a_time_to_what_is_asked() {
    let steps: Vec<u64> = (0..=GROW_STEPS + 1).map(|n| n * GROW_STEP_MS).collect();
    let got = shown(Creep::Waiting, 960, &steps);
    let ramp: Vec<u16> = (0..GROW_STEPS)
        .map(|n| u16::try_from(960 * n / GROW_STEPS).unwrap_or(0))
        .collect();
    assert_eq!(ramp[..3], [0, 96, 192]);
    assert_eq!(got[..ramp.len()], ramp[..]);
    assert_eq!(got[0], 0, "the first frame has no ice");
    assert_eq!(got[9], 864);
    assert_eq!(got[10], 960, "exactly what is asked once the ramp is full");
    assert_eq!(got[11], 960);
}

#[test]
fn the_growth_is_as_long_as_a_thaw_at_every_share_and_holds_between_its_steps() {
    assert_eq!(GROW_MS, THAW_MS);
    assert_eq!(GROW_STEP_MS, THAW_STEP_MS);
    assert_eq!(GROW_STEPS, 10);
    let got = shown(Creep::Waiting, 960, &[0, 399, 400, 799, 800, 1_200]);
    assert_eq!(got, [0, 0, 96, 96, 192, 288]);
    for asked in [30, 200, 600, 960, 1_000] {
        let mut creep = Creep::Waiting;
        creep.share(asked, 0);
        assert!(creep.share(asked, GROW_MS - 1) < asked, "{asked}: not yet");
        assert_eq!(creep.share(asked, GROW_MS), asked, "{asked}: now");
    }
}

#[test]
fn the_growth_never_goes_down_and_never_passes_what_is_asked() {
    for asked in [1, 120, 500, 960, 1_000] {
        let mut creep = Creep::Waiting;
        let mut last = 0;
        for t in (0..6_000).step_by(37) {
            let now = creep.share(asked, t);
            assert!(
                now >= last && now <= asked,
                "{asked} at {t}: {last} to {now}"
            );
            last = now;
        }
        assert_eq!(last, asked);
    }
}

#[test]
fn the_same_clock_gives_the_same_shares() {
    let times: Vec<u64> = (0..40).map(|i| i * 130).collect();
    let a = shown(Creep::Waiting, 777, &times);
    assert_eq!(a, shown(Creep::Waiting, 777, &times));
    assert_eq!((a[0], a[39]), (0, 777));
}

#[test]
fn it_waits_for_the_first_ice_and_grows_from_when_that_comes() {
    let mut creep = Creep::Waiting;
    assert_eq!(creep.share(0, 0), 0);
    assert_eq!(creep.share(0, 2_000), 0);
    assert_eq!(creep.share(800, 2_400), 0, "the ice begins from nothing");
    assert_eq!(creep.share(800, 2_800), 80);
    assert_eq!(creep.share(800, 6_400), 800);
    assert_eq!(
        creep.share(300, 6_600),
        300,
        "done: later shares are as asked"
    );
}

#[test]
fn ice_that_first_shows_after_the_opening_snaps_in() {
    let mut creep = Creep::Waiting;
    assert_eq!(creep.share(0, OPENING_MS), 0);
    assert_eq!(
        creep.share(900, OPENING_MS),
        0,
        "just inside the opening grows"
    );
    let mut late = Creep::Waiting;
    assert_eq!(late.share(900, OPENING_MS + 1), 900);
    assert_eq!(late.share(0, OPENING_MS + 2), 0);
    assert_eq!(
        late.share(900, OPENING_MS + 400),
        900,
        "and never grows later"
    );
}

#[test]
fn a_finished_growth_does_not_play_again() {
    let mut creep = Creep::Waiting;
    creep.share(960, 0);
    assert_eq!(creep.share(960, GROW_MS), 960);
    assert_eq!(creep.share(0, GROW_MS + 200), 0);
    assert_eq!(
        creep.share(960, GROW_MS + 400),
        960,
        "back at once, no ramp"
    );
    assert_eq!(creep, Creep::Done);
}

#[test]
fn a_share_that_changes_during_the_growth_follows_the_ramp() {
    let mut creep = Creep::Waiting;
    assert_eq!(creep.share(400, 0), 0);
    assert_eq!(creep.share(400, 1_200), 120);
    assert_eq!(
        creep.share(900, 1_400),
        270,
        "a rise does not jump past the ramp"
    );
    assert_eq!(creep.share(900, 2_000), 450);
    assert_eq!(creep.share(100, 2_000), 100, "a fall is the share asked");
    assert_eq!(creep.share(900, 2_400), 540, "and the ramp goes on");
}

#[test]
fn full_ice_grows_from_nothing_to_full() {
    let got = shown(Creep::Waiting, ICE_FULL, &[0, 2_000, 3_600, 4_000]);
    assert_eq!(got, [0, 500, 900, 1_000]);
}

#[test]
fn a_rise_during_the_growth_is_reached_at_the_end_of_it_and_not_in_a_jump_after() {
    let mut creep = Creep::Waiting;
    assert_eq!(creep.share(40, 0), 0);
    assert_eq!(creep.share(40, 400), 4);
    assert_eq!(
        creep.share(960, 2_000),
        480,
        "a rise is followed up to its own ramp"
    );
    assert_eq!(creep.share(960, 2_400), 576);
    assert_eq!(
        creep.share(960, 3_600),
        864,
        "still a step short of the end"
    );
    assert_eq!(
        creep.share(960, GROW_MS),
        960,
        "and exactly there at the end"
    );
}

#[test]
fn a_fall_during_the_growth_is_shown_at_once_and_the_growth_ends_on_time() {
    let mut creep = Creep::Waiting;
    creep.share(960, 0);
    assert_eq!(creep.share(960, 1_200), 288);
    assert_eq!(creep.share(100, 2_000), 100, "a fall is the share asked");
    assert_eq!(creep.share(100, 3_600), 100);
    assert_eq!(creep.share(100, GROW_MS), 100);
    assert_eq!(creep, Creep::Done);
}
