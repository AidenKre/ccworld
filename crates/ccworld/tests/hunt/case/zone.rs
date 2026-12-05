//! What the `date` command says in a run: a script chosen by a step, because the app only asks
//! it for the offset of the local time zone, now or at an instant.
//!
//! Must not know: the app, or what the offset is used for.

/// The offset script `date` follows before a step changes it: it gives nothing.
pub(super) const SILENT: u8 = 0;

/// The zone the script `zone` stands for, in what `date +%z` prints, given the run's clock
/// (`now_ms`) and the arguments the app passed. `-r <seconds>` and `-d @<seconds>` ask for an
/// instant; the script that changes offset does so one hour after the run starts.
pub(super) fn answer(zone: u8, now_ms: u64, args: &[&str]) -> Option<String> {
    let instant_s = match args {
        ["-r", s, ..] => s.parse::<u64>().ok(),
        ["-d", s, ..] => s.strip_prefix('@').and_then(|s| s.parse().ok()),
        _ => Some(now_ms / 1_000),
    }?;
    let switch_s = super::start() / 1_000 + 3_600;
    let text = match zone % 8 {
        SILENT => return None,
        1 => "+0000",
        2 => "+0530",
        3 if instant_s < switch_s => "-0800",
        3 => "-0700",
        4 => "not an offset",
        5 => "+1400",
        6 => "-1200",
        _ => "+2460",
    };
    Some(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_767_322_800_000;

    #[test]
    fn the_silent_script_says_nothing_and_the_fixed_ones_say_one_thing() {
        for args in [&["+%z"][..], &["-r", "5", "+%z"], &["-d", "@5", "+%z"]] {
            assert_eq!(answer(0, START, args), None);
            assert_eq!(answer(1, START, args).as_deref(), Some("+0000"));
            assert_eq!(answer(2, START, args).as_deref(), Some("+0530"));
            assert_eq!(answer(5, START, args).as_deref(), Some("+1400"));
            assert_eq!(answer(6, START, args).as_deref(), Some("-1200"));
        }
    }

    #[test]
    fn the_changing_script_switches_an_hour_into_the_run() {
        let before = START + 3_599_000;
        let after = START + 3_600_000;
        assert_eq!(answer(3, before, &["+%z"]).as_deref(), Some("-0800"));
        assert_eq!(answer(3, after, &["+%z"]).as_deref(), Some("-0700"));
        let at = |s: u64| answer(3, START, &["-r", &s.to_string(), "+%z"]);
        assert_eq!(at(START / 1_000 + 3_599).as_deref(), Some("-0800"));
        assert_eq!(at(START / 1_000 + 3_600).as_deref(), Some("-0700"));
        let gnu = answer(
            3,
            START,
            &["-d", &format!("@{}", START / 1_000 + 7_200), "+%z"],
        );
        assert_eq!(gnu.as_deref(), Some("-0700"));
    }

    #[test]
    fn an_instant_that_is_not_a_number_gets_no_answer() {
        assert_eq!(answer(1, START, &["-r", "soon", "+%z"]), None);
        assert_eq!(answer(1, START, &["-d", "5", "+%z"]), None);
    }

    #[test]
    fn the_last_scripts_are_not_offsets_the_app_can_use() {
        assert_eq!(answer(4, START, &["+%z"]).as_deref(), Some("not an offset"));
        assert_eq!(answer(7, START, &["+%z"]).as_deref(), Some("+2460"));
        assert_eq!(answer(8, START, &["+%z"]), None);
    }
}
