//! Tests of the countdown's words: each unit boundary, the zero and negative cases, the
//! width of the text and the ladder the top bar steps down.

use super::*;

const NOW: u64 = 1_700_000_000;

fn after(secs: u64) -> Option<String> {
    countdown(NOW + secs, NOW)
}

fn some(secs: u64) -> String {
    after(secs).unwrap()
}

#[test]
fn forty_eight_hours_or_more_is_days_and_hours() {
    assert_eq!(some(48 * 3600), "2d 0h");
    assert_eq!(some(48 * 3600 + 3599), "2d 0h");
    assert_eq!(some(3 * 86_400 + 4 * 3600 + 59 * 60 + 59), "3d 4h");
    assert_eq!(some(7 * 86_400), "7d 0h");
}

#[test]
fn under_forty_eight_hours_every_unit_from_the_largest_shows_with_seconds() {
    assert_eq!(some(48 * 3600 - 1), "1d 23h 59m 59s");
    assert_eq!(some(86_400 + 1), "1d 00h 00m 01s");
    assert_eq!(some(86_400), "1d 00h 00m 00s");
}

#[test]
fn under_a_day_the_days_go() {
    assert_eq!(some(86_400 - 1), "23h 59m 59s");
    assert_eq!(some(4 * 3600 + 3 * 60 + 12), "4h 03m 12s");
    assert_eq!(some(3600), "1h 00m 00s");
}

#[test]
fn under_an_hour_the_hours_go() {
    assert_eq!(some(3599), "59m 59s");
    assert_eq!(some(9 * 60 + 9), "9m 09s");
    assert_eq!(some(60), "1m 00s");
}

#[test]
fn under_a_minute_only_seconds_show() {
    assert_eq!(some(59), "59s");
    assert_eq!(some(10), "10s");
    assert_eq!(some(9), "9s");
    assert_eq!(some(1), "1s");
}

#[test]
fn a_reset_that_is_here_or_past_shows_nothing() {
    assert_eq!(after(0), None);
    assert_eq!(countdown(NOW - 1, NOW), None);
    assert_eq!(countdown(0, NOW), None);
    assert_eq!(countdown(0, 0), None);
}

#[test]
fn a_larger_unit_that_is_zero_never_shows_but_a_smaller_one_does() {
    for secs in (1..48 * 3600).step_by(37) {
        let text = some(secs);
        let first = text.split(' ').next().unwrap();
        assert!(!first.starts_with('0'), "{text}: leads with a zero unit");
        for later in text.split(' ').skip(1) {
            assert_eq!(later.len(), 3, "{text}: {later} is two digits and a letter");
        }
    }
    assert_eq!(some(5 * 3600 + 7), "5h 00m 07s");
}

#[test]
fn the_text_keeps_its_width_until_the_leading_unit_gains_a_digit() {
    let width = |secs| some(secs).len();
    for secs in 60..3600 {
        let want = if secs >= 600 { 7 } else { 6 };
        assert_eq!(width(secs), want, "{secs}");
    }
    for secs in 3600..86_400 {
        let want = if secs >= 36_000 { 11 } else { 10 };
        assert_eq!(width(secs), want, "{secs}");
    }
}

#[test]
fn the_text_names_the_seconds_left_down_to_the_hour_from_48_hours() {
    for secs in 1..=2 * 86_400 + 5 {
        let want = if secs >= 48 * 3600 {
            secs / 3600 * 3600
        } else {
            secs
        };
        assert_eq!(parse(&some(secs)), want, "{secs}");
    }
}

/// The seconds a countdown's text names.
fn parse(text: &str) -> u64 {
    text.split(' ')
        .map(|part| {
            let (n, unit) = part.split_at(part.len() - 1);
            let n: u64 = n.parse().unwrap();
            n * match unit {
                "d" => 86_400,
                "h" => 3600,
                "m" => 60,
                _ => 1,
            }
        })
        .sum()
}

#[test]
fn the_ladder_hides_the_seven_day_countdown_before_the_five_hour_one_and_then_both() {
    assert_eq!(
        Counting::LADDER,
        [
            Counting {
                five: true,
                seven: true
            },
            Counting {
                five: true,
                seven: false
            },
            Counting::NONE,
        ]
    );
    assert_eq!(
        Counting::NONE,
        Counting {
            five: false,
            seven: false
        }
    );
}
