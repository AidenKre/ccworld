//! The built binary's `statusline` (spec R3) under hostile input: bytes that are not UTF-8,
//! nesting too deep to parse, every exit code, output past a pipe's size, a broken state
//! directory and twenty writers at once.

use super::*;

#[test]
fn statusline_passes_bytes_that_are_not_utf8_through_unchanged() {
    let dir = TempDir::new("sl-bytes");
    let body: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    let (out, _) = feed(
        &mut ccworld(dir.dir(), &["statusline", "--", "cat"]),
        body.clone(),
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, body);
    assert_eq!(names_in(&dir.state().join("statusline")), NONE);
}

#[test]
fn statusline_runs_the_original_on_a_payload_nested_too_deep_to_parse() {
    let dir = TempDir::new("sl-deep");
    let mut body = br#"{"session_id":"sess-d","x":"#.to_vec();
    body.extend(std::iter::repeat_n(b'{', 50_000));
    let want = body.len();
    let (out, _) = feed(
        &mut ccworld(dir.dir(), &["statusline", "--", "wc -c"]),
        body,
    );
    assert_eq!(out.status.code(), Some(0));
    let counted: usize = String::from_utf8(out.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_eq!(counted, want);
    assert_eq!(names_in(&dir.state().join("statusline")), NONE);
}

#[test]
fn statusline_passes_every_exit_code_through() {
    let dir = TempDir::new("sl-codes");
    // Each code starts the binary and a shell, so four threads take a quarter of them each.
    std::thread::scope(|scope| {
        for first in [0, 64, 128, 192] {
            let dir = &dir;
            scope.spawn(move || {
                for code in first..first + 64 {
                    let cmd = format!("printf 'c{code}'; exit {code}");
                    let (out, _) = feed(
                        &mut ccworld(dir.dir(), &["statusline", "--", &cmd]),
                        b"{}".to_vec(),
                    );
                    assert_eq!(out.status.code(), Some(code), "{code}");
                    assert_eq!(out.stdout, format!("c{code}").as_bytes());
                }
            });
        }
    });
}

#[test]
fn statusline_output_larger_than_a_pipe_while_input_is_unread_does_not_hang() {
    let dir = TempDir::new("sl-pipe");
    let mut body = br#"{"session_id":"sess-p","pad":""#.to_vec();
    body.resize(512 << 10, b'c');
    body.extend_from_slice(b"\"}");
    let original = "head -c 300000 /dev/zero | tr '\\0' z";
    let (out, _) = feed(
        &mut ccworld(dir.dir(), &["statusline", "--", original]),
        body,
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout.len(), 300_000);
    assert!(out.stdout.iter().all(|b| *b == b'z'));
}

#[test]
fn statusline_with_a_broken_state_dir_still_runs_the_original() {
    let dir = TempDir::new("sl-broken");
    let state = dir.dir().join("not-a-dir");
    fs::write(&state, b"x").unwrap();
    let body = br#"{"session_id":"sess-b","rate_limits":{}}"#.to_vec();
    let mut cmd = ccworld(
        dir.dir(),
        &["statusline", "--", "printf ok; cat >/dev/null"],
    );
    cmd.env("CCWORLD_STATE_DIR", &state);
    let (out, _) = feed(&mut cmd, body);
    assert_eq!(
        (out.status.code(), out.stdout.as_slice()),
        (Some(0), &b"ok"[..])
    );
    assert_eq!(fs::read(&state).unwrap(), b"x");
}

#[test]
fn statusline_without_an_original_prints_nothing_even_for_garbage() {
    let dir = TempDir::new("sl-none");
    for body in [
        &b""[..],
        b"\xff\xfe",
        b"{",
        b"[]",
        b"{\"session_id\":\"../x\"}",
    ] {
        let (out, _) = feed(&mut ccworld(dir.dir(), &["statusline"]), body.to_vec());
        assert_eq!(
            (out.status.code(), out.stdout.len()),
            (Some(0), 0),
            "{body:?}"
        );
    }
    assert!(!dir.dir().join("x").exists() && !dir.state().join("x").exists());
}

#[test]
fn twenty_concurrent_statuslines_leave_one_whole_snapshot_and_no_temp() {
    let dir = TempDir::new("sl-race");
    let body = |pct: u32| {
        format!(
            r#"{{"session_id":"sess-c","rate_limits":{{"five_hour":{{"used_percentage":{pct},"resets_at":1900000000}}}}}}"#
        )
    };
    let children: Vec<_> = (0..20)
        .map(|i| {
            let mut child = ccworld(dir.dir(), &["statusline"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(body(i).as_bytes())
                .unwrap();
            child
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    }
    let snaps = dir.state().join("statusline");
    assert_eq!(names_in(&snaps), ["sess-c.json"]);
    let text = fs::read_to_string(snaps.join("sess-c.json")).unwrap();
    let snap = ccworld::statusline::decode_snapshot(&text).expect(&text);
    let pct = snap.usage.five_hour.unwrap().used_pct;
    assert!(pct < 20, "{text}");
}
