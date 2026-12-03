//! Tests for the status line wrapper and its snapshots.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

fn uid() -> u32 {
    fs::metadata(".").map_or(0, |m| m.uid())
}

fn win(pct: u32, at: u64) -> UsageWindow {
    UsageWindow {
        used_pct: pct,
        resets_at_s: at,
    }
}

fn snap(id: &str, ts: u64) -> StatuslineSnapshot {
    StatuslineSnapshot {
        session_id: id.to_string(),
        ts_ms: ts,
        usage: Usage {
            five_hour: Some(win(61, 1000)),
            seven_day: Some(win(5, 2000)),
        },
    }
}

fn input(rate: &str) -> String {
    format!("{{\"session_id\":\"s-1\",\"model\":{{\"id\":\"x\"}},\"rate_limits\":{rate}}}")
}

#[test]
fn full_fixture_gives_both_windows() {
    let t = input(
        "{\"five_hour\":{\"used_percentage\":61,\"resets_at\":1000},\
         \"seven_day\":{\"used_percentage\":5,\"resets_at\":2000}}",
    );
    assert_eq!(snapshot_from_json(&t, 9), Some(snap("s-1", 9)));
}

#[test]
fn float_percent_rounds() {
    let get = |p: &str| {
        let t = input(&format!(
            "{{\"five_hour\":{{\"used_percentage\":{p},\"resets_at\":1}}}}"
        ));
        snapshot_from_json(&t, 0)
            .and_then(|s| s.usage.five_hour)
            .map(|w| w.used_pct)
    };
    assert_eq!(get("61.5"), Some(62));
    assert_eq!(get("61.4"), Some(61));
}

#[test]
fn missing_window_and_missing_limits_are_none() {
    let t = input("{\"five_hour\":{\"used_percentage\":1,\"resets_at\":3}}");
    let s = snapshot_from_json(&t, 0).unwrap();
    assert_eq!(s.usage.five_hour, Some(win(1, 3)));
    assert_eq!(s.usage.seven_day, None);
    let t = input("{\"five_hour\":{\"used_percentage\":1}}");
    assert_eq!(snapshot_from_json(&t, 0).unwrap().usage, Usage::default());
    let s = snapshot_from_json("{\"session_id\":\"a\"}", 0).unwrap();
    assert_eq!(s.usage, Usage::default());
}

#[test]
fn bad_input_or_session_id_is_none() {
    assert_eq!(snapshot_from_json("garbage", 0), None);
    assert_eq!(snapshot_from_json("{\"session_id\":\"../x\"}", 0), None);
    assert_eq!(snapshot_from_json("{\"session_id\":5}", 0), None);
    assert_eq!(snapshot_from_json("{}", 0), None);
}

#[test]
fn encode_decode_round_trip() {
    let s = snap("abc", 77);
    assert_eq!(decode_snapshot(&encode_snapshot(&s)), Some(s));
    let mut half = snap("abc", 1);
    half.usage.seven_day = None;
    let text = encode_snapshot(&half);
    assert!(!text.contains("seven_day"));
    assert_eq!(decode_snapshot(&text), Some(half));
}

#[test]
fn decode_rejects_other_versions_and_bad_ids() {
    assert_eq!(
        decode_snapshot("{\"v\":2,\"ts\":1,\"session\":\"a\"}"),
        None
    );
    assert_eq!(
        decode_snapshot("{\"v\":1,\"ts\":1,\"session\":\"../a\"}"),
        None
    );
    assert_eq!(decode_snapshot("{\"v\":1,\"session\":\"a\"}"), None);
    assert_eq!(decode_snapshot("nope"), None);
}

#[test]
fn latest_usage_picks_newest_and_skips_bad_files() {
    let d = TempDir::new("sl-latest");
    assert_eq!(latest_usage(d.path()), None);
    for (id, ts, pct) in [("a", 10, 1), ("b", 30, 3), ("c", 20, 2)] {
        let mut s = snap(id, ts);
        s.usage.five_hour = Some(win(pct, 5));
        d.write(&format!("{id}.json"), &encode_snapshot(&s));
    }
    d.write("z.json", "damaged");
    d.write("notes.txt", &encode_snapshot(&snap("n", 99)));
    symlink("/dev/zero", d.path().join("x.json")).unwrap();
    let big = " ".repeat(usize::try_from(MAX_SNAPSHOT).unwrap() + 1);
    d.write("big.json", &big);
    let (usage, ts) = latest_usage(d.path()).unwrap();
    assert_eq!(ts, 30);
    assert_eq!(usage.five_hour, Some(win(3, 5)));
}

#[test]
fn write_snapshot_replaces_and_leaves_no_temp() {
    let d = TempDir::new("sl-write");
    let dir = d.path().join("statusline");
    write_snapshot(&dir, uid(), &snap("s", 1)).unwrap();
    write_snapshot(&dir, uid(), &snap("s", 2)).unwrap();
    let names: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("s.json")]);
    let file = dir.join("s.json");
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&file), 0o600);
    assert_eq!(mode(&dir), 0o700);
    let saved = decode_snapshot(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(saved.ts_ms, 2);
}

#[test]
fn write_snapshot_refuses_bad_id() {
    let d = TempDir::new("sl-badid");
    assert!(write_snapshot(d.path(), uid(), &snap("../x", 1)).is_err());
}

fn run(stdin: &[u8], cmd: Option<&str>, dir: &Path) -> (String, i32) {
    let mut out = Vec::new();
    let original = cmd.map(|command| Original {
        command,
        shell: "sh",
    });
    let code = run_statusline(stdin, original, dir, uid(), 5, &mut out);
    (String::from_utf8(out).unwrap(), code)
}

#[test]
fn cat_echoes_stdin_and_saves_snapshot() {
    let d = TempDir::new("sl-cat");
    let text = input("{\"five_hour\":{\"used_percentage\":7,\"resets_at\":9}}");
    let (out, code) = run(text.as_bytes(), Some("cat"), d.path());
    assert_eq!((out.as_str(), code), (text.as_str(), 0));
    let (usage, ts) = latest_usage(d.path()).unwrap();
    assert_eq!((usage.five_hour, ts), (Some(win(7, 9)), 5));
}

#[test]
fn large_stdin_passes_through() {
    let d = TempDir::new("sl-big");
    let big = "x".repeat(1 << 20);
    let (out, code) = run(big.as_bytes(), Some("cat"), d.path());
    assert_eq!(code, 0);
    assert_eq!(out.len(), big.len());
}

#[test]
fn exit_code_and_output_pass_through() {
    let d = TempDir::new("sl-exit");
    let got = run(b"{}", Some("printf hi; exit 3"), d.path());
    assert_eq!(got, ("hi".to_string(), 3));
}

#[test]
fn no_original_writes_nothing() {
    let d = TempDir::new("sl-none");
    assert_eq!(run(b"{}", None, d.path()), (String::new(), 0));
}

#[test]
fn unusable_state_dir_does_not_change_output() {
    let d = TempDir::new("sl-blocked");
    let file = d.write("file", "x");
    let t = input("{}");
    let blocked = file.join("sub");
    let got = run(t.as_bytes(), Some("printf hi; exit 3"), &blocked);
    assert_eq!(got, ("hi".to_string(), 3));
}

#[test]
fn unstartable_shell_is_one() {
    let d = TempDir::new("sl-nosh");
    let mut out = Vec::new();
    let o = Original {
        command: "true",
        shell: "/nonexistent/sh",
    };
    let code = run_statusline(b"{}", Some(o), d.path(), uid(), 1, &mut out);
    assert_eq!(code, 1);
    assert_eq!(out, Vec::<u8>::new());
}

#[test]
fn signal_death_is_one() {
    let d = TempDir::new("sl-sig");
    assert_eq!(run(b"{}", Some("kill -9 $$"), d.path()), (String::new(), 1));
}
