//! The gallery entry for the countdown beside each usage window's reset time: it counting down
//! across the units' boundaries (48 hours, an hour, a minute, zero) and giving way to a notice.
//!
//! Must not know: how the frames become a GIF, how a bar is laid out.

use super::hud::{picture_when, view_of, working};
use super::{Entry, RgbFrame};
use crate::model::types::{FleetView, Session, Usage, UsageWindow};
use crate::ui::text::LocalTime;

/// 2023-11-15 13:05:00 UTC, a Wednesday: when the five-hour window resets.
const FIVE_HOUR_RESET_S: u64 = 1_700_053_500;
/// 47 hours later, 2023-11-17 12:05:00 UTC: the seven-day window resets 48 hours and a second
/// after the clock stands where the five-hour window has 3,601 s left.
const SEVEN_DAY_RESET_S: u64 = FIVE_HOUR_RESET_S + 47 * 3600;
/// The no-hooks notice as setup would word it.
const NOTICE: &str = "no hooks: run ccworld setup";
/// Seconds left to the five-hour window in each frame: across the seven-day window's 48 hours,
/// across the minute and the last seconds, then back to the widest bar with a notice.
const LEFT_S: [u64; 13] = [3602, 3601, 3600, 3599, 62, 61, 60, 59, 58, 2, 1, 0, 3599];

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "reset-countdown",
        title: "Reset countdown in the top bar",
        what_it_shows: "The top bar's two usage windows each with the time to their reset \
            beside the reset time: the seven-day window crossing 48 hours, both crossing the \
            hour and the minute, the last seconds and the five-hour one gone at zero, then a \
            notice taking the room.",
        check: &[
            "each countdown stands in brackets right after its window's reset time",
            "the seven-day one reads 2d 0h until 48 hours, then 1d 23h 59m 59s: every unit",
            "no unit larger than the first non-zero one shows: 59m 59s, then 59s, never 0m",
            "the minutes and seconds after the first unit have two digits and the text keeps \
             its width while it counts",
            "at zero the five-hour countdown is gone and its reset time stays",
            "in the last frame a notice takes the room: the countdowns go before the notice \
             loses a cell",
        ],
        fps: 1,
        scale: 1,
        frames,
    }]
}

/// The fleet at `now_ms`, whose windows reset at the times above. Its sessions are at work, so
/// each has just shown a sign of life.
fn fleet(now_ms: u64) -> FleetView {
    let busy = |i, name, rate| Session {
        sign_ms: Some(now_ms),
        ..working(i, name, rate)
    };
    let window = |used_pct, resets_at_s| UsageWindow {
        used_pct,
        resets_at_s,
    };
    FleetView {
        usage: Some(Usage {
            five_hour: Some(window(61, FIVE_HOUR_RESET_S)),
            seven_day: Some(window(23, SEVEN_DAY_RESET_S)),
        }),
        ..view_of(vec![busy(0, "api", 3_120), busy(1, "web", 2_460)], false)
    }
}

/// The bar with `left_s` seconds to the five-hour window's reset, and a notice if asked.
fn bar_with(left_s: u64, notice: bool) -> RgbFrame {
    let notices: Vec<String> = notice.then(|| NOTICE.to_string()).into_iter().collect();
    let now_ms = (FIVE_HOUR_RESET_S - left_s) * 1000;
    picture_when(
        &fleet(now_ms),
        0,
        None,
        &notices,
        (LocalTime::utc(), now_ms),
    )
}

/// The countdown frame by frame; the last one has the notice.
fn frames() -> Vec<RgbFrame> {
    let last = LEFT_S.len() - 1;
    LEFT_S
        .iter()
        .enumerate()
        .map(|(i, &left_s)| bar_with(left_s, i == last))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_differs_from_the_one_before() {
        let f = frames();
        assert_eq!(f.len(), LEFT_S.len());
        for (i, pair) in f.windows(2).enumerate() {
            assert_ne!(pair[0], pair[1], "frame {i}");
        }
    }

    #[test]
    fn the_notice_frame_differs_from_the_same_second_without_it() {
        assert_ne!(bar_with(3599, true), bar_with(3599, false));
        assert_ne!(bar_with(0, true), bar_with(0, false));
    }
}
