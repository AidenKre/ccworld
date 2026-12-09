//! A profile `command` (docs/decisions/0061): run once, detached, as the owner wrote it, and
//! nothing of ccworld's own launch is done around it.

use super::*;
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
    fn script(&self, name: &str, body: &str) -> PathBuf {
        let file = self.tmp.write(name, body);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// `profile` with the command `words`.
    fn running(&self, words: &[&str]) -> Profile {
        let command = words.iter().map(ToString::to_string).collect();
        Profile {
            command: Some(command),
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
    fs::read_to_string(file).unwrap()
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
                let bytes = fs::read(&path).unwrap();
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
    let count = fs::read_to_string(format!("{}.count", out.display())).unwrap();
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
        command: Some(vec![text(&program), text(&out)]),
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
        assert_eq!(fs::read_to_string(&rules).unwrap(), ALLOW);
    }
    assert!(!w.settings().exists(), "no settings file");
    assert!(
        !w.paths.state_dir.exists(),
        "no state directory, record or hooks file"
    );
}
