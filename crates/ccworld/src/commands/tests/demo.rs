//! `ccworld demo` end to end over a fake terminal: that it leaves no file behind, what the
//! terminal is told, and how it ends.

use ccworld_term::{Cell as Drawn, without_remote};

use super::*;

/// A home, a state and a config directory that do not exist, inside an empty directory.
fn nowhere(dir: &TempDir) -> BTreeMap<String, String> {
    let under = |name: &str| dir.path().join(name).display().to_string();
    BTreeMap::from([
        ("HOME".to_string(), under("home")),
        ("CCWORLD_STATE_DIR".to_string(), under("state")),
        ("CCWORLD_CONFIG_DIR".to_string(), under("config")),
        ("CLAUDE_CONFIG_DIR".to_string(), under("claude")),
        ("TMPDIR".to_string(), under("tmp")),
        ("PATH".to_string(), "/bin:/usr/bin".to_string()),
        ("TERM".to_string(), "xterm".to_string()),
        ("CCWORLD_DEBUG".to_string(), "trace".to_string()),
    ])
}

/// Runs `demo` over `shared` in the environment `env`, and also returns what the terminal
/// was opened with.
fn demo(env: BTreeMap<String, String>, shared: &Shared) -> (Done, BTreeMap<String, String>) {
    let told = RefCell::new(BTreeMap::new());
    let open = |args: &OpenArgs| -> io::Result<Box<dyn Terminal>> {
        told.borrow_mut().clone_from(args.env);
        Ok(Box::new(shared.clone()))
    };
    let done = run_with(env, 1, &mut io::empty(), true, &open, &["demo"]);
    (done, told.into_inner())
}

#[test]
fn the_demo_draws_a_fleet_and_creates_nothing_anywhere() {
    let dir = TempDir::new("demo");
    let mut inputs = vec![vec![Input::Key(Key::Enter)]];
    inputs.extend([vec![], vec![Input::Key(Key::Char('q'))]]);
    let shared = script(inputs);
    shared.term.borrow_mut().size = (136, 40);
    let (done, told) = demo(nowhere(&dir), &shared);
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (0, "", "")
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let term = shared.term.borrow();
    assert_ne!(term.frames.len(), 0);
    assert!(term.notes.is_empty() && term.switches.is_empty() && term.focus_asks.is_empty());
    assert_eq!(term.visibility_asks, 0);
    // Only where `stty` is, what kind of terminal this is, and that there is no socket.
    assert_eq!(told, without_remote(&nowhere(&dir)));
    let names: Vec<&str> = told.keys().map(String::as_str).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.contains(&"PATH") && names.contains(&"TERM"));
}

#[test]
fn without_a_terminal_the_demo_says_so_and_prints_the_usage_text() {
    let w = World::new();
    let done = run(&w, "", &["demo"]);
    assert_eq!(done.code, 0);
    assert!(done.out.contains(USAGE), "{}", done.out);
    assert!(done.err.contains("needs a terminal"), "{}", done.err);
}

#[test]
fn a_signal_ends_the_demo_and_is_passed_on_after_the_terminal_is_back() {
    let dir = TempDir::new("demo-signal");
    let shared = script(vec![]);
    shared.term.borrow_mut().signalled = Some(15);
    let (done, _) = demo(nowhere(&dir), &shared);
    assert_eq!((done.code, done.ended), (143, Some(15)));
    assert_eq!(*shared.log.borrow(), ["terminal restored"]);
}

#[test]
fn a_demo_that_cannot_show_a_frame_or_open_the_terminal_says_why() {
    let dir = TempDir::new("demo-broken");
    let shared = script(vec![]);
    shared.term.borrow_mut().remote = Some("break".to_string());
    let (done, _) = demo(nowhere(&dir), &shared);
    assert_eq!(
        (done.code, done.err.as_str()),
        (1, "ccworld: screen gone\n")
    );
    let done = run_with(
        nowhere(&dir),
        1,
        &mut io::empty(),
        true,
        &no_terminal,
        &["demo"],
    );
    assert_eq!(done.err, "ccworld: open must not be called\n");
    assert_eq!(done.code, 1);
}

#[test]
fn demo_takes_no_argument() {
    let w = World::new();
    let done = run(&w, "", &["demo", "now"]);
    assert_eq!(done.code, 2);
    assert!(
        done.err.contains("'demo' takes no argument"),
        "{}",
        done.err
    );
}

#[test]
fn a_demo_with_only_one_end_on_a_terminal_does_not_open_it() {
    for (stdin_tty, stdout_tty) in [(true, false), (false, true)] {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_args(
            &["demo".to_string()],
            &mut Ctx {
                env: BTreeMap::new(),
                stdin: &mut io::empty(),
                stdout: &mut out,
                stderr: &mut err,
                now_ms: &|| 1_700_000_000_000,
                exe: PathBuf::from("/opt/bin/ccworld"),
                uid: 1,
                stdin_tty,
                stdout_tty,
                proc_exists: false,
                open: &no_terminal,
                end_by_signal: &|_| {},
            },
        );
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("needs a terminal"), "{err}");
        assert_eq!(code, 0);
    }
}

#[test]
fn the_reset_times_are_in_the_zone_date_gives() {
    let dir = TempDir::new("demo-zone");
    let date = dir.write("bin/date", "#!/bin/sh\n[ \"$1\" = +%z ] && echo +0200\n");
    fs::set_permissions(&date, fs::Permissions::from_mode(0o755)).unwrap();
    let mut env = nowhere(&dir);
    let bin = dir.path().join("bin").display().to_string();
    env.insert("PATH".to_string(), bin);
    let shared = script(quit_after_one_tick());
    shared.term.borrow_mut().size = (136, 40);
    let (done, _) = demo(env, &shared);
    assert_eq!(done.code, 0, "{}", done.err);
    let term = shared.term.borrow();
    let frame = term.frames.last().unwrap();
    let shown: String = (0..frame.rows())
        .flat_map(|row| (0..frame.cols()).map(move |col| (col, row)))
        .filter_map(|(col, row)| match frame.get(col, row) {
            Some(Drawn::Glyph { ch, .. } | Drawn::Scaled { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect();
    // 22:13:20 UTC; the five-hour window resets three hours later.
    assert!(shown.contains("resets 03:13"), "{shown}");
}
