//! The gallery entries for the 12-hour and 24-hour clock setting: the top bar's reset times
//! and the hours of the token usage detail, each written both ways.
//!
//! Must not know: how the frames become a GIF, where the setting is stored.

use super::hud::{picture_at, view_of, working};
use super::tokens::hours_story;
use super::{Entry, RgbFrame};
use crate::clock::Hours;
use crate::model::types::{FleetView, PlanLimit, Usage, UsageWindow};
use crate::ui::text::LocalTime;

/// 2023-11-15 13:05:00 UTC, a Wednesday afternoon, a little after the top bar's own clock.
const FIVE_HOUR_RESET_S: u64 = 1_700_053_500;
/// 2023-11-17 15:45:00 UTC, two days on, a Friday afternoon.
const SEVEN_DAY_RESET_S: u64 = 1_700_235_900;

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "clock-12-24",
            title: "Clock 12 or 24 hour in the top bar",
            what_it_shows: "The top bar with its two reset times, then the plan limit with its \
                reset time, each in 24-hour time and then in 12-hour time with AM or PM, and \
                back to 24-hour.",
            check: &[
                "the reset time reads 13:05 in 24-hour time and 1:05 PM in 12-hour time",
                "a reset on another day keeps its weekday in front: Fri 15:45 and Fri 3:45 PM",
                "the 12-hour time has no leading zero and AM or PM after it",
                "nothing else in the bar changes between the two",
                "the plan limit's reset time follows the same setting",
            ],
            fps: 1,
            scale: 1,
            frames: bar_frames,
        },
        Entry {
            name: "tokens-hours-12",
            title: "Token usage hours in 12-hour time",
            what_it_shows: "The hours of one session in the usage table written in 12-hour \
                time, the range stepping from five to six hours, then to two weeks, where the \
                rows become days, and closing.",
            check: &[
                "each hour row reads a weekday and the hour with AM or PM, such as Fri 3:00 AM",
                "the columns are in the same places as in the 24-hour form",
                "the day rows at two weeks are dates and do not change with the setting",
                "an hour is never written with a leading zero",
            ],
            fps: 1,
            scale: 1,
            frames: || hours_story(Hours::Twelve),
        },
    ]
}

/// A fleet whose two windows reset at the times above.
fn fleet(limit: bool) -> FleetView {
    FleetView {
        usage: Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct: 61,
                resets_at_s: FIVE_HOUR_RESET_S,
            }),
            seven_day: Some(UsageWindow {
                used_pct: 23,
                resets_at_s: SEVEN_DAY_RESET_S,
            }),
        }),
        plan_limit: limit.then(|| PlanLimit {
            window: "5h".to_string(),
            resets_at_s: FIVE_HOUR_RESET_S,
            hit_ms: 0,
        }),
        ..view_of(
            vec![working(0, "api", 3_120), working(1, "web", 2_460)],
            false,
        )
    }
}

/// The top bar in 24-hour time, in 12-hour time, with the plan limit in each, and back.
fn bar_frames() -> Vec<RgbFrame> {
    let at = |limit, hours| {
        picture_at(
            &fleet(limit),
            0,
            None,
            &[],
            LocalTime::utc().with_hours(hours),
        )
    };
    vec![
        at(false, Hours::TwentyFour),
        at(false, Hours::Twelve),
        at(true, Hours::Twelve),
        at(true, Hours::TwentyFour),
        at(false, Hours::TwentyFour),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_changes_with_the_setting_and_closes() {
        let f = bar_frames();
        assert_eq!(f.len(), 5);
        assert_eq!(f[0], f[4]);
        for pair in f[..4].windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }

    #[test]
    fn the_hours_story_differs_from_the_24_hour_one() {
        let (a, b) = (hours_story(Hours::TwentyFour), hours_story(Hours::Twelve));
        assert_eq!(a.len(), b.len());
        assert_ne!(a[2], b[2], "the hour rows are written differently");
        assert_eq!(a[0], b[0], "nothing is drawn before the screen opens");
    }
}
