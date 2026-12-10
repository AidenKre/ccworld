//! A profile `command` (docs/decisions/0061): run once, detached, as the owner wrote it, and
//! nothing of ccworld's own launch is done around it.

use super::*;
use crate::testutil::{read, read_bytes};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

/// A program that records what it was given in `$1`, once all of it is known, and counts its
/// runs in `$1.count`.
const RECORDER: &str = r#"#!/bin/sh
out="$1"
{
  echo "cwd=$(pwd -P)"
  echo "args=$#"
  for a in "$@"; do echo "arg=$a"; done
  echo "mark=$KEEPER_MARK"
  echo "inherited=${CARGO_MANIFEST_DIR:-none}"
  if read -r line; then echo "stdin=readable"; else echo "stdin=eof"; fi
} > "$out.tmp"
echo run >> "$out.count"
mv "$out.tmp" "$out"
"#;

impl World {
    /// An executable file `name` of this world with the text `body`.
    pub(super) fn script(&self, name: &str, body: &str) -> PathBuf {
        let file = self.tmp.write(name, body);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// `profile` with the command `words`.
    fn running(&self, words: &[&str]) -> Profile {
        let command = words.iter().map(ToString::to_string).collect();
        Profile {
            command: Some(Ok(command)),
            ..self.profile()
        }
    }
}

/// The text of `file` once it exists.
fn appears(file: &Path) -> String {
    let end = Instant::now() + Duration::from_secs(20);
    while !file.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    read(file).unwrap()
}

/// Every file and directory under `root` with its content.
fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut all = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path.clone());
                all.push((path, None));
            } else {
                let bytes = read_bytes(&path).unwrap();
                all.push((path, Some(bytes)));
            }
        }
    }
    all.sort();
    all
}

#[test]
fn the_command_is_run_once_detached_with_its_own_arguments_and_nothing_else() {
    let mut w = World::new();
    w.env.insert("KEEPER_MARK".to_string(), "kept".to_string());
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let words = [
        text(&program),
        text(&out),
        "a b".to_string(),
        "$HOME".to_string(),
        "~/x".to_string(),
        "$(touch pwned)".to_string(),
    ];
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let profile = w.running(&words);
    let press = w.press(&profile, &Ok(Outcome::Focused));
    assert_eq!(press.answer, Ok(Outcome::Opened));
    assert_eq!((press.opened, press.focused), (0, 0), "no tab is touched");
    let work = fs::canonicalize(&profile.directory).unwrap();
    let want = format!(
        "cwd={}\nargs=5\narg={}\narg=a b\narg=$HOME\narg=~/x\narg=$(touch pwned)\nmark=kept\n\
         inherited=none\nstdin=eof\n",
        work.display(),
        out.display()
    );
    assert_eq!(appears(&out), want);
    let count = read(format!("{}.count", out.display())).unwrap();
    assert_eq!(count, "run\n", "run once");
    assert!(!work.join("pwned").exists(), "no shell ran an argument");
}

#[test]
fn a_live_keeper_means_the_command_is_not_run() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    w.tmp.write("ids/keeper", "mine-1\n");
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let profile = Profile {
        command: Some(Ok(vec![text(&program), text(&out)])),
        ..w.adopting("ids/keeper")
    };
    let press = w.press(&profile, &Ok(Outcome::Focused));
    assert_eq!(press.answer, Ok(Outcome::Focused));
    assert_eq!((press.opened, press.focused), (0, 1));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!out.exists() && !out.with_extension("count").exists());
}

#[test]
fn a_program_that_is_not_found_is_refused_and_nothing_is_run() {
    let w = World::new();
    let profile = w.running(&["no-such-program", "x"]);
    let press = w.press(&profile, &Ok(Outcome::Focused));
    let words = "no-such-program was not found on PATH".to_string();
    assert_eq!(press.answer, Err(Reason::Refused(words)));
    assert_eq!((press.opened, press.focused), (0, 0));
    assert!(!w.paths.state_dir.exists());
}

#[test]
fn a_program_that_cannot_be_started_and_a_missing_directory_are_refused() {
    let w = World::new();
    let plain = w.tmp.write("owner/plain", "not executable");
    let profile = w.running(&[&text(&plain)]);
    let words = w.press(&profile, &Ok(Outcome::Focused)).answer.unwrap_err();
    assert!(words.to_string().starts_with("cannot run "), "{words}");
    let program = w.script("owner/start", RECORDER);
    let mut profile = w.running(&[&text(&program), &text(&w.tmp.path().join("out"))]);
    profile.directory = w.tmp.path().join("missing");
    let words = w.press(&profile, &Ok(Outcome::Focused)).answer.unwrap_err();
    assert!(
        words
            .to_string()
            .starts_with("the keeper's directory does not exist: "),
        "{words}"
    );
    assert!(!w.tmp.path().join("out").exists());
}

#[test]
fn nothing_of_the_launch_is_done_for_a_command_and_safety_is_ignored() {
    let w = World::new();
    let rules = w.tmp.write("work/.claude/settings.local.json", ALLOW);
    // Both would refuse a safe launch: an argument not on the list, and instructions that
    // cannot be read.
    fs::create_dir(w.tmp.path().join("work/CLAUDE.md")).unwrap();
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let mut profile = w.running(&[&text(&program), &text(&out), "--bogus"]);
    profile.extra_args = vec!["--bogus".to_string()];
    for safety in [true, false] {
        profile.safety = safety;
        *w.command_start.lock().unwrap() = None;
        let before = tree(&profile.directory);
        let press = w.press(&profile, &Ok(Outcome::Focused));
        assert_eq!(press.answer, Ok(Outcome::Opened), "safety {safety}");
        let seen = appears(&out);
        assert!(seen.contains("args=2\n"), "no argument added: {seen}");
        assert!(
            seen.ends_with("arg=--bogus\nmark=\ninherited=none\nstdin=eof\n"),
            "{seen}"
        );
        fs::remove_file(&out).unwrap();
        assert_eq!(
            tree(&profile.directory),
            before,
            "the directory is as it was"
        );
        assert_eq!(read(&rules).unwrap(), ALLOW);
    }
    assert!(!w.settings().exists(), "no settings file");
    assert!(
        !w.paths.state_dir.exists(),
        "no state directory, record or hooks file"
    );
}

/// The number of runs the recorder has counted in `out`, once there are `want` of them.
fn runs(out: &Path, want: usize) -> usize {
    let file = PathBuf::from(format!("{}.count", out.display()));
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let seen = read(&file).map_or(0, |t| t.lines().count());
        if seen >= want || Instant::now() >= end {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_press_inside_the_window_does_not_start_the_command_again() {
    let w = World::new();
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let profile = w.running(&[&text(&program), &text(&out)]);
    let first = w.press_at(&profile, &Ok(Outcome::Focused), NOW, "/bin");
    assert_eq!(first.answer, Ok(Outcome::Opened));
    assert_eq!(runs(&out, 1), 1);
    // A held key: presses a moment later, and up to the last millisecond of the window.
    for later in [1, 500, COMMAND_WINDOW_MS - 1] {
        let press = w.press_at(&profile, &Ok(Outcome::Focused), NOW + later, "/bin");
        let words = press.answer.unwrap_err().to_string();
        assert!(
            words.starts_with("keeper command already started"),
            "{words}"
        );
    }
    std::thread::sleep(Duration::from_millis(300));
    let count = read(format!("{}.count", out.display())).unwrap();
    assert_eq!(count, "run\n", "run once");
    // The window ends: the next press runs it again, and so does one with the clock set back.
    let again = w.press_at(
        &profile,
        &Ok(Outcome::Focused),
        NOW + COMMAND_WINDOW_MS,
        "/bin",
    );
    assert_eq!(again.answer, Ok(Outcome::Opened));
    assert_eq!(runs(&out, 2), 2);
    let back = w.press_at(
        &profile,
        &Ok(Outcome::Focused),
        NOW - COMMAND_WINDOW_MS,
        "/bin",
    );
    assert_eq!(back.answer, Ok(Outcome::Opened));
    assert_eq!(runs(&out, 3), 3);
}

#[test]
fn the_refusal_tells_how_long_the_window_has_left() {
    let w = World::new();
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let profile = w.running(&[&text(&program), &text(&out)]);
    w.press(&profile, &Ok(Outcome::Focused)).answer.unwrap();
    let after = |ms| {
        w.press_at(&profile, &Ok(Outcome::Focused), NOW + ms, "/bin")
            .answer
            .unwrap_err()
            .to_string()
    };
    let rest = "keeper command already started: another start in ";
    assert_eq!(after(0), format!("{rest}10 s"));
    assert_eq!(after(1_500), format!("{rest}9 s"));
    assert_eq!(after(9_999), format!("{rest}1 s"));
}

#[test]
fn a_press_that_started_nothing_does_not_open_the_window() {
    let w = World::new();
    let missing = w.running(&["no-such-program"]);
    w.press(&missing, &Ok(Outcome::Focused)).answer.unwrap_err();
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let profile = w.running(&[&text(&program), &text(&out)]);
    let press = w.press(&profile, &Ok(Outcome::Focused));
    assert_eq!(press.answer, Ok(Outcome::Opened));
    assert_eq!(runs(&out, 1), 1);
}

#[test]
fn a_command_that_cannot_be_used_is_refused_and_ccworlds_own_launch_never_starts() {
    let w = World::new();
    let rules = w.tmp.write("work/.claude/settings.local.json", ALLOW);
    let before = tree(&w.profile().directory);
    let reasons = [
        "it is not a list of strings",
        "an element is not a string without a NUL",
        "the list is empty",
        "the program, the first, is empty",
    ];
    for why in reasons {
        for safety in [true, false] {
            let profile = Profile {
                command: Some(Err(why.to_string())),
                safety,
                ..w.profile()
            };
            let press = w.press(&profile, &Ok(Outcome::Focused));
            let want = format!("keeper command in settings is invalid: {why}");
            assert_eq!(press.answer, Err(Reason::Refused(want)));
            assert_eq!((press.opened, press.focused), (0, 0), "{why}");
        }
    }
    assert_eq!(read(&rules).unwrap(), ALLOW, "rules as they were");
    assert_eq!(tree(&w.profile().directory), before, "directory as it was");
    assert!(!w.settings().exists() && !w.paths.state_dir.exists());
}

#[test]
fn an_absolute_program_needs_no_path_and_a_bare_name_does() {
    let w = World::new();
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let profile = w.running(&[&text(&program), &text(&out)]);
    let press = w.press_at(&profile, &Ok(Outcome::Focused), NOW, "");
    assert_eq!(press.answer, Ok(Outcome::Opened));
    assert_eq!(runs(&out, 1), 1);
    *w.command_start.lock().unwrap() = None;
    let bare = w.running(&["start"]);
    let words = w.press_at(&bare, &Ok(Outcome::Focused), NOW, "").answer;
    assert_eq!(
        words,
        Err(Reason::Refused("start was not found on PATH".to_string()))
    );
    let gone = w.running(&["/no/such/program"]);
    let words = w.press_at(&gone, &Ok(Outcome::Focused), NOW, "").answer;
    assert_eq!(
        words,
        Err(Reason::Refused(
            "/no/such/program was not found on PATH".to_string()
        ))
    );
}

#[test]
fn a_command_without_a_dir_of_its_own_is_refused_whether_or_not_the_built_in_one_exists() {
    let w = World::new();
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    // ccworld's own keeper directory, which the built-in keeper makes and a command never does.
    let builtin = w.tmp.path().join("home/.config/ccworld/keeper");
    let mut profile = w.running(&[&text(&program), &text(&out)]);
    profile.directory = builtin.clone();
    let want = "the keeper's directory is ccworld's own: set \"dir\" in the settings";
    for present in [false, true] {
        if present {
            fs::create_dir_all(&builtin).unwrap();
            w.tmp
                .write("home/.config/ccworld/keeper/CLAUDE.md", "built-in notes");
        }
        let words = w.press(&profile, &Ok(Outcome::Focused)).answer.unwrap_err();
        assert_eq!(words.to_string(), want, "present {present}");
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(!out.exists(), "the command was not run");
    let notes = read(builtin.join("CLAUDE.md")).unwrap();
    assert_eq!(notes, "built-in notes");
}

#[test]
fn a_symlink_or_a_dotdot_spelling_of_ccworlds_own_directory_is_refused_too() {
    let w = World::new();
    let program = w.script("owner/start", RECORDER);
    let out = w.tmp.path().join("out");
    let builtin = w.tmp.path().join("home/.config/ccworld/keeper");
    fs::create_dir_all(&builtin).unwrap();
    let link = w.tmp.path().join("agent-link");
    std::os::unix::fs::symlink(&builtin, &link).unwrap();
    let dotdot = builtin.join("..").join("keeper");
    let want = "the keeper's directory is ccworld's own: set \"dir\" in the settings";
    for (how, spelling) in [("symlink", link), ("dotdot", dotdot)] {
        let mut profile = w.running(&[&text(&program), &text(&out)]);
        profile.directory = spelling;
        let words = w.press(&profile, &Ok(Outcome::Focused)).answer.unwrap_err();
        assert_eq!(words.to_string(), want, "{how}");
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(!out.exists(), "the command was not run");
}

#[test]
fn a_command_in_a_directory_that_does_not_exist_is_refused_naming_it() {
    let w = World::new();
    let program = w.script("owner/start", RECORDER);
    let mut profile = w.running(&[&text(&program)]);
    profile.directory = w.tmp.path().join("agent");
    let words = w.press(&profile, &Ok(Outcome::Focused)).answer.unwrap_err();
    let want = format!(
        "the keeper's directory does not exist: {}: set \"dir\" in the settings",
        profile.directory.display()
    );
    assert_eq!(words.to_string(), want);
}
