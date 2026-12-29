//! Adversarial tests of `ccworld setup` (spec R4) through `run_args`: odd settings files that
//! must come back byte for byte, hostile binary paths, answers, links and read-only targets.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use ccworld::commands::{Ctx, run_args};
use ccworld_json::Value;

/// A home directory with `.claude` in it, removed on drop. There is no `PATH` unless a test
/// puts a `claude` of its own in `bin`, so no real one is ever asked its version.
struct Home(PathBuf);

#[cfg(test)]
impl Home {
    fn new(tag: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("ccw-hunt-setup-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(dir.join(".claude")).unwrap();
        Home(dir)
    }

    fn settings(&self) -> PathBuf {
        self.0.join(".claude/settings.json")
    }

    /// The one per-config-dir restore directory setup made, or the parent when none exists yet.
    fn setup_dir(&self) -> PathBuf {
        let parent = self.0.join(".local/state/ccworld/setup");
        let mut dirs = fs::read_dir(&parent)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path());
        match (dirs.next(), dirs.next()) {
            (Some(only), None) => only,
            _ => parent,
        }
    }

    /// Runs `ccworld setup <args>` as `exe`, answering with `answers`; exit code and stdout.
    fn run_as(&self, exe: &str, args: &[&str], answers: &str) -> (u8, String) {
        let mut env = BTreeMap::from([
            ("HOME".to_string(), self.0.display().to_string()),
            ("TMPDIR".to_string(), "/scratch-temp".to_string()),
        ]);
        let bin = self.0.join("bin");
        if bin.is_dir() {
            env.insert("PATH".to_string(), bin.display().to_string());
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let clock = || 1_700_000_000_000;
        let open =
            |_: &ccworld_term::OpenArgs| -> std::io::Result<Box<dyn ccworld_term::Terminal>> {
                Err(std::io::Error::other("not wanted"))
            };
        let mut stdin = answers.as_bytes();
        let mut ctx = Ctx {
            env,
            stdin: &mut stdin,
            stdout: &mut out,
            stderr: &mut err,
            now_ms: &clock,
            exe: PathBuf::from(exe),
            uid: fs::metadata(&self.0).unwrap().uid(),
            stdin_tty: false,
            stdout_tty: false,
            proc_exists: false,
            open: &open,
            end_by_signal: &|_| {},
        };
        let mut words = vec!["setup".to_string()];
        words.extend(args.iter().map(|a| (*a).to_string()));
        let code = run_args(&words, &mut ctx);
        let text = String::from_utf8(out).unwrap() + &String::from_utf8(err).unwrap();
        (code, text)
    }

    fn run(&self, args: &[&str], answers: &str) -> (u8, String) {
        self.run_as("/opt/tools/ccworld", args, answers)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        for path in [self.settings(), self.0.join("dotfiles/real.json")] {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).ok();
        }
        fs::set_permissions(self.0.join(".claude"), fs::Permissions::from_mode(0o700)).ok();
        fs::remove_dir_all(&self.0).ok();
    }
}

#[cfg(test)]
fn parsed(path: &Path) -> Value {
    ccworld_json::parse(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every hook command in the settings at `path`.
fn hook_commands(path: &Path) -> Vec<(String, Option<bool>, Option<u64>)> {
    let value = parsed(path);
    let mut found = Vec::new();
    for (_, groups) in value.get("hooks").and_then(Value::as_object).unwrap_or(&[]) {
        for group in groups.as_array().unwrap_or(&[]) {
            for h in group.get("hooks").and_then(Value::as_array).unwrap_or(&[]) {
                let cmd = h.get("command").and_then(Value::as_str).unwrap_or("");
                let flags = (
                    h.get("async").and_then(Value::as_bool),
                    h.get("timeout").and_then(Value::as_u64),
                );
                found.push((cmd.to_string(), flags.0, flags.1));
            }
        }
    }
    found
}

const ODD_ORIGINALS: [&str; 9] = [
    "{}",
    "{}\n\n\n",
    "{\r\n  \"model\": \"x\"\r\n}\r\n",
    "{\t\"théme\":\t\"dàrk 🌊\",\"n\":1.50,\"e\":1E3,\"z\":-0}",
    "  {\"hooks\":{}}  ",
    "{\"esc\":\"\\u00e9\\n\\\"\",\"empty\":[],\"o\":{}}",
    "{\"hooks\":{\"Stop\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"other-tool hook\"}]}]}}",
    "{\"statusLine\":{\"type\":\"command\",\"command\":\"printf '%s' \\\"$PWD\\\"\"}}",
    "{\"\\u0000key\":\"\",\"\u{202e}rtl\":\"\u{200b}\"}",
];

#[test]
fn install_then_remove_restores_odd_files_byte_for_byte() {
    for (i, original) in ODD_ORIGINALS.iter().enumerate() {
        let home = Home::new(&format!("odd{i}"));
        fs::write(home.settings(), original).unwrap();
        let (code, text) = home.run(&["--yes"], "");
        assert_eq!(code, 0, "{original:?}: {text}");
        assert_ne!(fs::read(home.settings()).unwrap(), original.as_bytes());
        let (code, text) = home.run(&["--remove", "--yes"], "");
        assert_eq!(code, 0, "{original:?}: {text}");
        let back = fs::read_to_string(home.settings()).unwrap();
        assert_eq!(back, *original, "{text}");
    }
}

#[test]
fn install_remove_install_remove_restores_the_file_each_time() {
    let home = Home::new("cycle");
    let original = "{\n    \"a\": [1, 2,3]\n}";
    fs::write(home.settings(), original).unwrap();
    for round in 0..3 {
        assert_eq!(home.run(&["--yes"], "").0, 0, "round {round}");
        assert_eq!(home.run(&["--yes"], "").0, 0, "round {round}");
        assert_eq!(home.run(&["--remove", "--yes"], "").0, 0, "round {round}");
        assert_eq!(fs::read_to_string(home.settings()).unwrap(), original);
    }
}

#[test]
fn the_interrupt_hook_is_added_when_the_claude_on_path_is_new_enough() {
    let home = Home::new("version");
    let bin = home.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let claude = bin.join("claude");
    fs::write(&claude, "#!/bin/sh\necho '2.1.335 (Claude Code)'\n").unwrap();
    fs::set_permissions(&claude, fs::Permissions::from_mode(0o700)).unwrap();
    let (code, text) = home.run(&["--yes"], "");
    assert_eq!(code, 0, "{text}");
    assert!(
        parsed(&home.settings())
            .get("hooks")
            .unwrap()
            .get("Interrupt")
            .is_some()
    );
    assert_eq!(hook_commands(&home.settings()).len(), 15);
}

#[test]
fn a_hook_command_quotes_any_path_without_quote_or_control_chars() {
    let exe = "/opt/my tools/$HOME/`x`/\"q\"\\b/é 🌊/ccworld";
    let home = Home::new("quote");
    let (code, text) = home.run_as(exe, &["--yes"], "");
    assert_eq!(code, 0, "{text}");
    let hooks = hook_commands(&home.settings());
    assert_eq!(hooks.len(), 14, "{hooks:?}");
    let want = format!("'{exe}' hook");
    assert!(
        hooks
            .iter()
            .all(|h| *h == (want.clone(), Some(true), Some(10))),
        "{hooks:?}"
    );
    assert_eq!(home.run_as(exe, &["--remove", "--yes"], "").0, 0);
    assert!(!home.settings().exists());
}

#[test]
fn a_binary_path_with_any_control_char_or_quote_is_refused_and_nothing_changes() {
    let original = "{\"keep\": true}";
    for bad in [
        "/opt/a\tb/ccworld",
        "/opt/a\nb/ccworld",
        "/opt/a\rb/ccworld",
        "/opt/a\u{7f}b/ccworld",
        "/opt/a\u{1b}[31mb/ccworld",
        "/opt/a\u{85}b/ccworld",
        "/opt/a\u{9b}b/ccworld",
        "/opt/a\u{0}b/ccworld",
        "/opt/it's/ccworld",
    ] {
        let home = Home::new("badexe");
        fs::write(home.settings(), original).unwrap();
        let (code, text) = home.run_as(bad, &["--yes"], "");
        assert_eq!(code, 1, "{bad:?}: {text}");
        assert_eq!(fs::read_to_string(home.settings()).unwrap(), original);
        assert!(!home.setup_dir().exists(), "{bad:?}");
        assert!(
            !text.contains('\u{1b}') && !text.contains('\u{9b}'),
            "{text:?}"
        );
    }
}

#[test]
fn only_a_clear_yes_applies_and_every_other_answer_changes_nothing() {
    let original = "{\"x\":1}";
    for (answer, applied) in [
        ("", false),
        ("\n", false),
        ("n\n", false),
        ("yes please\n", false),
        ("yy\n", false),
        ("oui\n", false),
        ("y", true),
        ("Y\r\n", true),
        ("  YeS \t\n", true),
    ] {
        let home = Home::new("answers");
        fs::write(home.settings(), original).unwrap();
        // The no is to the status line setup offers first; `answer` is to the changes.
        let (code, text) = home.run(&[], &format!("n\n{answer}"));
        assert_eq!(code, 0, "{answer:?}: {text}");
        let now = fs::read_to_string(home.settings()).unwrap();
        assert_eq!(now != original, applied, "{answer:?}: {text}");
        assert!(text.contains("[y/N]"), "{text}");
    }
}

#[test]
fn the_status_line_is_asked_about_first_and_a_no_there_still_installs_hooks() {
    let home = Home::new("order");
    let original = "{\"statusLine\":{\"type\":\"command\",\"command\":\"echo hi\"}}";
    fs::write(home.settings(), original).unwrap();
    let (code, text) = home.run(&[], "n\ny\n");
    assert_eq!(code, 0, "{text}");
    let value = parsed(&home.settings());
    assert_eq!(
        value
            .get_path(&["statusLine", "command"])
            .and_then(Value::as_str),
        Some("echo hi")
    );
    assert_eq!(hook_commands(&home.settings()).len(), 14);
    assert_eq!(text.matches("[y/N]").count(), 2, "{text}");
}

#[test]
fn a_chain_of_relative_links_is_edited_at_its_end_and_restored_with_links_kept() {
    let home = Home::new("chain");
    fs::create_dir_all(home.0.join("dotfiles")).unwrap();
    let real = home.0.join("dotfiles/real.json");
    let original = "{ \"linked\" : 1 }";
    fs::write(&real, original).unwrap();
    symlink("real.json", home.0.join("dotfiles/middle.json")).unwrap();
    symlink("../dotfiles/middle.json", home.settings()).unwrap();
    assert_eq!(home.run(&["--yes"], "").0, 0);
    assert!(
        fs::symlink_metadata(home.settings())
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::symlink_metadata(home.0.join("dotfiles/middle.json"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(hook_commands(&real).len(), 14);
    assert_eq!(home.run(&["--remove", "--yes"], "").0, 0);
    assert!(
        fs::symlink_metadata(home.settings())
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), original);
}

#[test]
fn a_target_made_read_only_after_install_refuses_the_removal_unchanged() {
    let home = Home::new("ro");
    fs::write(home.settings(), "{}").unwrap();
    assert_eq!(home.run(&["--yes"], "").0, 0);
    let installed = fs::read(home.settings()).unwrap();
    fs::set_permissions(home.settings(), fs::Permissions::from_mode(0o444)).unwrap();
    let (code, text) = home.run(&["--remove", "--yes"], "");
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("read-only"), "{text}");
    assert_eq!(fs::read(home.settings()).unwrap(), installed);
    fs::set_permissions(home.settings(), fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(home.run(&["--remove", "--yes"], "").0, 0);
    assert_eq!(fs::read_to_string(home.settings()).unwrap(), "{}");
}

#[test]
fn a_read_only_link_target_is_refused_and_left_alone() {
    let home = Home::new("rolink");
    fs::create_dir_all(home.0.join("dotfiles")).unwrap();
    let real = home.0.join("dotfiles/real.json");
    fs::write(&real, "{}").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o400)).unwrap();
    symlink(&real, home.settings()).unwrap();
    let (code, text) = home.run(&["--yes"], "");
    assert_eq!(code, 1, "{text}");
    assert_eq!(fs::read_to_string(&real).unwrap(), "{}");
    assert!(
        fs::symlink_metadata(home.settings())
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn settings_that_are_not_clean_json_are_refused_both_ways_with_nothing_changed() {
    for bad in [
        "",
        " ",
        "null",
        "[]",
        "\"{}\"",
        "{\"a\":1,}",
        "{\"a\":1} // note",
        "\u{feff}{}",
        "{\"a\":1}{\"b\":2}",
        "{\"a\":{\"b\":1,\"b\":2}}",
        "{\"a\":\"\u{0}\"}",
        "{\"a\":NaN}",
    ] {
        for args in [&["--yes"][..], &["--remove", "--yes"]] {
            let home = Home::new("badjson");
            fs::write(home.settings(), bad).unwrap();
            let (code, text) = home.run(args, "");
            assert_eq!(code, 1, "{bad:?} {args:?}: {text}");
            assert_eq!(fs::read_to_string(home.settings()).unwrap(), bad);
            assert!(!home.setup_dir().exists(), "{bad:?}");
        }
    }
}

#[test]
fn backups_are_private_files_in_a_private_dir() {
    let home = Home::new("modes");
    fs::write(home.settings(), "{\"secret\":\"k\"}").unwrap();
    assert_eq!(home.run(&["--yes"], "").0, 0);
    let dir = home.setup_dir();
    assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
    let names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(names.len(), 2, "{names:?}");
    for entry in names {
        assert_eq!(entry.metadata().unwrap().mode() & 0o777, 0o600, "{entry:?}");
    }
}

#[test]
fn a_second_install_keeps_the_first_pristine_copy_even_after_a_status_line_is_wrapped() {
    let home = Home::new("pristine");
    let original = "{\"statusLine\":{\"type\":\"command\",\"command\":\"echo a\"}}";
    fs::write(home.settings(), original).unwrap();
    assert_eq!(home.run(&[], "n\ny\n").0, 0);
    assert_eq!(home.run(&[], "y\ny\n").0, 0);
    let value = parsed(&home.settings());
    let wrapped = value
        .get_path(&["statusLine", "command"])
        .and_then(Value::as_str);
    assert_eq!(wrapped, Some("'/opt/tools/ccworld' statusline -- 'echo a'"));
    assert_eq!(home.run(&["--remove", "--yes"], "").0, 0);
    assert_eq!(fs::read_to_string(home.settings()).unwrap(), original);
}
