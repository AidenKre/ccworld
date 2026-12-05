//! Hook payloads that are hostile as JSON or as input: nesting at the parser's limit, a byte
//! order mark, trailing bytes, two objects, duplicate and wrong-typed fields, huge padding, a
//! bad session id, and events for sessions that were never seen. Every one either is rejected
//! or names an event the state machine has no answer to, so none moves a session's state.
//!
//! Must not know: where the payload goes or what the app makes of it.

use ccworld::world::rng::Rng;

use super::{esc, sid};

/// How many shapes there are; a seed picks shape `seed % SHAPES`.
pub(crate) const SHAPES: u64 = 17;

/// The shape that is a full event for a session no slot has: a fresh id per seed.
pub(crate) const FRESH: u64 = 14;

/// The event name no state rule answers.
const PROBE: &str = "Probe";

/// How deep the JSON parser lets values nest, the object itself counted.
const DEPTH: usize = 128;

/// The fields every payload of the shapes below starts with.
fn head(slot: u8, event: &str) -> String {
    format!(
        r#""session_id":"{}","hook_event_name":"{event}","transcript_path":"/t/x.jsonl""#,
        sid(slot)
    )
}

/// A field whose value is an array nested `levels` deep.
fn nested(levels: usize) -> String {
    format!(r#","x":{}{}"#, "[".repeat(levels), "]".repeat(levels))
}

/// The hostile payload `seed` stands for, aimed at the session in `slot`.
pub(crate) fn hostile(slot: u8, seed: u64) -> Vec<u8> {
    let mut r = Rng::new(seed);
    let shape = seed % SHAPES;
    let whole = format!("{{{}}}", head(slot, PROBE));
    let text = match shape {
        // One, two and three levels about the limit: 127, 128 and 129 deep with the object.
        0..=2 => {
            let levels = DEPTH - 2 + usize::try_from(shape).unwrap_or(0);
            format!("{{{}{}}}", head(slot, PROBE), nested(levels))
        }
        3 => format!("\u{feff}{whole}"),
        4 => format!("{{\r\n{},\r\n\"x\":1\r\n}}\r\n", head(slot, PROBE)),
        5 => format!("{whole}xx"),
        6 => format!("{whole}{whole}"),
        7 => format!(r#"{{"session_id":"{}",{}}}"#, sid(slot), head(slot, PROBE)),
        8 => format!(r#"{{"session_id":5,"hook_event_name":{}}}"#, r.below(100)),
        9 => format!(
            r#"{{"session_id":"{}","hook_event_name":"Stop"}}"#,
            "k".repeat(129)
        ),
        // The name comes before 64 KiB of padding, so a scan of the header finds it.
        10 => format!(
            "{{{},\"pad\":\"{}\"}}",
            head(slot, PROBE),
            "a".repeat(70_000)
        ),
        // The name comes after the padding, past a header scan's reach.
        11 => format!(
            "{{\"pad\":\"{}\",{}}}",
            "a".repeat(70_000),
            head(slot, PROBE)
        ),
        12 => format!(
            "{{{},\"pad\":\"{}\"}}",
            head(slot, PROBE),
            "b".repeat(300_000)
        ),
        13 => format!(r#"{{"session_id":"\u0000","hook_event_name":"{PROBE}"}}"#),
        FRESH => format!(
            r#"{{"session_id":"fresh-{seed:016x}","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{{}},"transcript_path":"/t/x.jsonl"}}"#
        ),
        15 => format!(
            r#"{{{},"cwd":"{}\ud83d"}}"#,
            head(slot, PROBE),
            esc("/srv/x")
        ),
        _ => format!(
            "{{{},\"cwd\":\"{}\"}}",
            head(slot, PROBE),
            "港".repeat(1 + usize::try_from(r.below(300)).unwrap_or(0))
        ),
    };
    text.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parses(seed: u64) -> bool {
        let text = String::from_utf8(hostile(0, seed)).unwrap();
        ccworld_json::parse(&text).is_ok()
    }

    #[test]
    fn every_shape_makes_bytes() {
        for seed in 0..SHAPES * 3 {
            assert!(!hostile(0, seed).is_empty(), "{seed}");
        }
    }

    #[test]
    fn nesting_lands_on_the_parsers_limit() {
        assert!(parses(0));
        assert!(parses(1));
        assert!(!parses(2));
    }

    #[test]
    fn marks_trailing_bytes_and_two_objects_are_what_they_say() {
        let text = |seed: u64| String::from_utf8(hostile(0, seed)).unwrap();
        assert!(text(3).starts_with('\u{feff}'));
        assert!(text(4).contains("\r\n"));
        assert!(!parses(5));
        assert!(!parses(6));
    }

    #[test]
    fn padding_sits_either_side_of_the_header() {
        let at = |seed: u64| {
            let text = String::from_utf8_lossy(&hostile(0, seed)).to_string();
            text.find("hook_event_name").unwrap_or(0)
        };
        assert!(at(10) < 1_000);
        assert!(at(11) > 65_536);
        assert!(hostile(0, 12).len() > 300_000);
    }

    #[test]
    fn a_fresh_payload_names_a_session_of_its_own_per_seed() {
        let (a, b) = (hostile(0, FRESH), hostile(0, FRESH + SHAPES));
        assert_ne!(a, b);
        let text = String::from_utf8(a).unwrap();
        assert!(text.contains("fresh-") && !text.contains(&sid(0)));
    }

    #[test]
    fn a_seed_gives_the_same_bytes() {
        for seed in 0..SHAPES * 2 {
            assert_eq!(hostile(3, seed), hostile(3, seed));
        }
    }
}
