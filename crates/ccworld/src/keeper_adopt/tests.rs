//! The file that names an adopted keeper, and which live session it names, over hand-written
//! files in a temporary directory.

use super::*;
use crate::testutil::TempDir;
use std::path::PathBuf;

fn session(pid: u32, id: &str, started_at_ms: Option<u64>) -> SessionFile {
    SessionFile {
        pid,
        session_id: id.to_string(),
        cwd: PathBuf::from("/work/boat"),
        name: None,
        name_source: None,
        status: None,
        started_at_ms,
        status_updated_at_ms: None,
    }
}

fn ps() -> Option<PathBuf> {
    ccworld_term::find_program("ps", Some("/bin:/usr/bin"), &|p| p.is_file())
}

fn now_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// A pid that existed and was reaped.
fn gone_pid() -> u32 {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

#[test]
fn the_first_line_of_the_file_is_the_id() {
    let dir = TempDir::new("adopt");
    let file = dir.write("keeper-id", "  abc-123 \nsecond line is not looked at\n");
    assert_eq!(session_id(&file).as_deref(), Some("abc-123"));
    dir.write("keeper-id", "abc-123");
    assert_eq!(session_id(&file).as_deref(), Some("abc-123"), "no newline");
}

#[test]
fn the_file_is_read_again_at_every_call() {
    let dir = TempDir::new("adopt");
    let file = dir.write("keeper-id", "first\n");
    assert_eq!(session_id(&file).as_deref(), Some("first"));
    dir.write("keeper-id", "second\n");
    assert_eq!(session_id(&file).as_deref(), Some("second"));
}

#[test]
fn a_missing_blank_or_unfit_file_names_nothing() {
    let dir = TempDir::new("adopt");
    assert_eq!(session_id(&dir.path().join("none")), None, "missing");
    for text in [
        "",
        "\n",
        "   \n",
        "\nabc\n",
        "a/b\n",
        "../x\n",
        "has space\n",
    ] {
        let file = dir.write("keeper-id", text);
        assert_eq!(session_id(&file), None, "{text:?}");
    }
    assert_eq!(session_id(dir.path()), None, "a directory is unreadable");
    let long = format!("{}\n", "a".repeat(5000));
    assert_eq!(session_id(&dir.write("keeper-id", &long)), None, "too long");
}

#[test]
fn the_live_file_with_the_id_gives_its_pid_and_the_last_one_wins() {
    let files = [
        session(1, "a", None),
        session(2, "b", None),
        session(3, "b", None),
    ];
    assert_eq!(pid_of("a", &files), Some(1));
    assert_eq!(pid_of("b", &files), Some(3));
    assert_eq!(pid_of("c", &files), None);
    assert_eq!(pid_of("a", &[]), None);
}

#[test]
fn a_running_process_is_the_keeper_a_gone_one_is_not() {
    let dir = TempDir::new("adopt");
    let file = dir.write("keeper-id", "mine\n");
    let me = std::process::id();
    let live = [session(me, "mine", None)];
    let got = running(&file, &live, now_s(), false, ps().as_deref());
    assert_eq!(got, Ok(Some(me)));
    let dead = [session(gone_pid(), "mine", None)];
    assert_eq!(
        running(&file, &dead, now_s(), false, ps().as_deref()),
        Ok(None)
    );
}

#[test]
fn another_session_that_runs_is_not_the_one_named() {
    let dir = TempDir::new("adopt");
    let file = dir.write("keeper-id", "mine\n");
    let files = [session(std::process::id(), "other", None)];
    assert_eq!(
        running(&file, &files, now_s(), false, ps().as_deref()),
        Ok(None)
    );
}

#[test]
fn a_reused_pid_is_not_the_session() {
    let dir = TempDir::new("adopt");
    let file = dir.write("keeper-id", "mine\n");
    // A process that has just started, held open by a pipe nobody writes to.
    let mut child = std::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let at = |started_s: u64| {
        let files = [session(pid, "mine", Some(started_s * 1000))];
        running(&file, &files, now_s(), false, ps().as_deref())
    };
    let (same, stale) = (at(now_s()), at(now_s() - 86_400));
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(same, Ok(Some(pid)));
    assert_eq!(stale, Ok(None), "the file says it started a day ago");
}

#[test]
fn nothing_is_alive_when_the_file_names_nothing_or_ps_cannot_run() {
    let dir = TempDir::new("adopt");
    let files = [session(std::process::id(), "mine", None)];
    let blank = dir.write("blank", "\n");
    assert_eq!(
        running(&blank, &files, now_s(), false, None),
        Ok(None),
        "a file that names nothing needs no probe"
    );
    let named = dir.write("keeper-id", "mine\n");
    assert_eq!(
        running(&named, &files, now_s(), false, None),
        Err(ProbeFailed),
        "a probe that cannot run is not an answer of none"
    );
}

#[test]
fn a_file_that_is_not_utf8_names_nothing() {
    let dir = TempDir::new("adopt");
    let file = dir.path().join("keeper-id");
    std::fs::write(&file, b"mine\n\xff\xfe").unwrap();
    assert_eq!(session_id(&file), None);
}

#[test]
fn a_link_to_the_file_is_read_as_the_file() {
    let dir = TempDir::new("adopt");
    let real = dir.write("real/keeper-id", "mine\n");
    let link = dir.path().join("keeper-id");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(session_id(&link).as_deref(), Some("mine"));
    let dangling = dir.path().join("dangling");
    std::os::unix::fs::symlink(dir.path().join("nowhere"), &dangling).unwrap();
    assert_eq!(session_id(&dangling), None);
}

#[test]
fn a_file_longer_than_the_size_read_names_nothing_however_good_its_first_line() {
    let dir = TempDir::new("adopt");
    let size = usize::try_from(MAX_FILE).unwrap();
    let padded = |len: usize| format!("mine\n{}", "x".repeat(len - "mine\n".len()));
    let file = dir.write("keeper-id", &padded(size));
    assert_eq!(
        session_id(&file).as_deref(),
        Some("mine"),
        "exactly the limit"
    );
    let file = dir.write("keeper-id", &padded(size + 1));
    assert_eq!(session_id(&file), None, "one byte over");
    let file = dir.write("keeper-id", &padded(3 * size));
    assert_eq!(session_id(&file), None, "far over");
}
