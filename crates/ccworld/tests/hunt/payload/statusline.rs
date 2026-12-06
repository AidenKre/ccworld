//! Status line snapshots as the `statusline` command saves them (`<session>.json`, version 1),
//! with plan usage at its edges: 0, 100, over 100, negative, fractional, missing, quoted,
//! windows that reset in the past, now or far off, other versions, damage and padding past the
//! size limit.
//!
//! Must not know: where the file goes or what the top bar makes of the usage.

use ccworld::statusline::MAX_SNAPSHOT;
use ccworld::world::rng::Rng;

use super::{LIMIT_RESETS_S, pick, sid};

/// How many shapes of snapshot there are.
pub(crate) const SHAPES: usize = 12;

/// The percentages a window may hold, as JSON.
const PCTS: [&str; 8] = ["0", "100", "101", "-1", "50.5", "null", "\"7\"", "42"];

/// The moments a window may reset at, in seconds since the epoch: before the run starts, as it
/// starts, as the plan limit of the run's transcripts lifts, and far off.
const RESETS: [u64; 4] = [
    LIMIT_RESETS_S - 7_200,
    LIMIT_RESETS_S - 3_600,
    LIMIT_RESETS_S,
    LIMIT_RESETS_S + 9 * 86_400,
];

/// One window as JSON, drawn from `r`.
fn window(r: &mut Rng) -> String {
    format!(
        r#"{{"pct":{},"resets_at":{}}}"#,
        PCTS[pick(r, PCTS.len())],
        RESETS[pick(r, RESETS.len())]
    )
}

/// The snapshot of the session in `slot` that `seed` stands for.
pub(crate) fn snapshot(slot: u8, seed: u64) -> String {
    let mut r = Rng::new(seed);
    let ts = (LIMIT_RESETS_S - 3_600) * 1_000 + u64::from(r.below(600_000));
    let id = sid(slot);
    let whole = |five: &str, seven: &str| {
        format!(r#"{{"v":1,"ts":{ts},"session":"{id}","five_hour":{five},"seven_day":{seven}}}"#)
    };
    match pick(&mut r, SHAPES) {
        0 => whole(&window(&mut r), &window(&mut r)),
        1 => format!(
            r#"{{"v":1,"ts":{ts},"session":"{id}","five_hour":{}}}"#,
            window(&mut r)
        ),
        2 => format!(r#"{{"v":1,"ts":{ts},"session":"{id}"}}"#),
        3 => whole(r#"{"pct":100,"resets_at":0}"#, r#"{"pct":0,"resets_at":1}"#),
        4 => whole(&window(&mut r), &window(&mut r)).replace(r#""v":1"#, r#""v":2"#),
        5 => {
            let text = whole(&window(&mut r), &window(&mut r));
            let cut = pick(&mut r, text.len());
            text.chars().take(cut).collect()
        }
        6 => format!(
            r#"{{"v":1,"ts":{ts},"session":"{id}","five_hour":{{"pct":10,"resets_at":{}}}}}"#,
            u64::MAX
        ),
        7 => whole(r"[]", r#"{"pct":1}"#),
        8 => String::from("not json"),
        9 => whole(&window(&mut r), &window(&mut r)).replace(&id, "../x"),
        10 => {
            let mut text = whole(&window(&mut r), &window(&mut r));
            let pad = usize::try_from(MAX_SNAPSHOT).unwrap_or(0);
            text.extend(std::iter::repeat_n(' ', pad));
            text
        }
        _ => format!(
            r#"{{"v":1,"ts":{ts},"session":"{id}","five_hour":{},"five_hour":{}}}"#,
            window(&mut r),
            window(&mut r)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ccworld::statusline::decode_snapshot;

    #[test]
    fn a_seed_gives_the_same_snapshot() {
        for seed in 0..60 {
            assert_eq!(snapshot(1, seed), snapshot(1, seed));
        }
    }

    #[test]
    fn some_shapes_decode_and_some_are_refused() {
        let (mut good, mut bad) = (0, 0);
        for seed in 0..200 {
            match decode_snapshot(&snapshot(0, seed)) {
                Some(s) => {
                    good += 1;
                    assert_eq!(s.session_id, sid(0));
                }
                None => bad += 1,
            }
        }
        assert!(good > 40 && bad > 40, "{good} {bad}");
    }

    #[test]
    fn the_oversize_shape_passes_the_limit_and_the_shapes_differ() {
        let texts: Vec<String> = (0..400).map(|s| snapshot(0, s)).collect();
        assert!(texts.iter().any(|t| t.len() as u64 > MAX_SNAPSHOT));
        assert!(texts.iter().any(|t| t == "not json"));
        let shapes: std::collections::BTreeSet<String> = texts
            .iter()
            .map(|t| t.replace(|c: char| c.is_ascii_digit(), ""))
            .collect();
        assert!(shapes.len() >= SHAPES, "{}", shapes.len());
    }

    #[test]
    fn a_whole_snapshot_keeps_both_windows() {
        let s = (0..400)
            .filter_map(|s| decode_snapshot(&snapshot(2, s)))
            .find(|s| s.usage.five_hour.is_some() && s.usage.seven_day.is_some())
            .unwrap();
        assert!(s.ts_ms >= (LIMIT_RESETS_S - 3_600) * 1_000);
    }
}
