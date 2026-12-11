//! Tests for the cost of the commands, over a made-up runner. The real children are `sh`
//! scripts that check their input, and `false`.

use std::path::PathBuf;

use ccworld_json::Value;

use super::*;
use crate::testutil::TempDir;

#[test]
fn the_hooks_large_payload_is_judged_and_the_rest_recorded() {
    let mut asked = Vec::new();
    let mut n = 0_u64;
    let mut run = |command: &str, input: &[u8]| {
        asked.push((command.to_string(), input.len()));
        // 1.001 ms, 2.001 ms ... 10.001 ms, then again.
        n = n % 10 + 1;
        Ok(Duration::from_micros(n * 1_000 + 1))
    };
    let mut out = Vec::new();
    let figures = measure(&mut run, &mut out).unwrap();
    assert_eq!(asked.len(), 40);
    assert_eq!(asked[0], ("hook".to_string(), 5_000_000));
    assert_eq!(asked[39], ("statusline".to_string(), 1_700));
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.starts_with("hook, 5 MB: median 5501 us · largest 10001 us\n"),
        "{text}"
    );
    assert_eq!(text.lines().count(), 4);
    let got: Vec<(&str, u64, Unit, Option<&str>)> = figures
        .iter()
        .map(|f| (f.key, f.value, f.unit, f.budget))
        .collect();
    assert_eq!(got.len(), 8);
    assert_eq!(got[0], ("hook_median", 6, Unit::Ms, Some("hook")));
    assert_eq!(got[1], ("hook_max", 11, Unit::Ms, Some("hook")));
    assert_eq!(got[2], ("hook_median", 5_501, Unit::Us, None));
    assert_eq!(got[7], ("statusline_max", 10_001, Unit::Us, None));
}

#[test]
fn a_run_that_fails_fails_the_measurement() {
    let mut run = |_: &str, _: &[u8]| Err(io::Error::other("no child"));
    assert!(measure(&mut run, &mut Vec::new()).is_err());
}

#[test]
fn a_payload_is_json_of_the_size_asked() {
    let bytes = payload(1_700);
    assert_eq!(bytes.len(), 1_700);
    let text = String::from_utf8(bytes).unwrap();
    let value = ccworld_json::parse(&text).unwrap();
    assert_eq!(
        value.get("session_id").and_then(Value::as_str),
        Some("bench-cost")
    );
}

#[test]
fn a_child_that_cannot_start_or_fails_is_an_error() {
    let dir = TempDir::new("cost-child");
    let script = dir.path().join("reads-input.sh");
    std::fs::write(&script, "read -r line\n[ \"$line\" = '{}' ]\n").unwrap();
    let script = script.to_str().unwrap();
    // `true` can exit before its input is written (a broken pipe), so the success case
    // needs a child that reads its input. The script exits 0 only if the input arrived.
    let sh = Path::new("/bin/sh");
    assert!(crate::sys::time_run(sh, script, dir.path(), b"{}").unwrap() > Duration::ZERO);
    assert!(crate::sys::time_run(sh, script, dir.path(), b"[]").is_err());
    let mut fails = child(Path::new("/usr/bin/false"), dir.path());
    assert!(fails("hook", b"").is_err());
    let missing = PathBuf::from("/nonexistent/ccworld");
    assert!(child(&missing, dir.path())("hook", b"{}").is_err());
}
