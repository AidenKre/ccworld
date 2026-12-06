//! Tests for `setup`, each with its own settings file inside a `TempDir`; the real home
//! directory is never read.

use super::*;
use crate::claude::settings::HOOK_EVENTS;
use crate::testutil::TempDir;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::PathBuf;

struct Fixture {
    dir: TempDir,
    paths: Paths,
}

impl Fixture {
    fn new() -> Fixture {
        let dir = TempDir::new("setup");
        let home = dir.path().join("home");
        let claude_dir = home.join(".claude");
        fs::create_dir_all(&claude_dir).unwrap();
        let state_dir = dir.path().join("state");
        let config_dir = home.join("config");
        let paths = Paths {
            home,
            claude_dir,
            state_dir,
            config_dir,
        };
        Fixture { dir, paths }
    }

    fn with_settings(text: &str) -> Fixture {
        let fixture = Fixture::new();
        fs::write(fixture.file(), text).unwrap();
        fixture
    }

    fn file(&self) -> PathBuf {
        self.paths.settings_file()
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }

    fn run_exe(&self, args: SetupArgs, exe: &str, answers: &str) -> (i32, String) {
        let uid = fs::metadata(self.dir.path()).unwrap().uid();
        let env = SetupEnv {
            paths: &self.paths,
            uid,
            exe: Path::new(exe),
            temp_dir: Path::new("/scratch-temp"),
        };
        let mut out = Vec::new();
        let code = run_setup(args, &env, &mut answers.as_bytes(), &mut out).unwrap();
        (code, String::from_utf8(out).unwrap())
    }

    fn run(&self, args: SetupArgs, answers: &str) -> (i32, String) {
        self.run_exe(args, "/opt/bin/ccworld", answers)
    }

    fn install(&self) -> String {
        let (code, out) = self.run(SetupArgs::default(), "y\n");
        assert_eq!(code, 0, "{out}");
        out
    }

    fn remove(&self) -> String {
        let (code, out) = self.run(REMOVE, "y\n");
        assert_eq!(code, 0, "{out}");
        out
    }

    fn image_count(&self) -> usize {
        fs::read_dir(self.paths.setup_dir()).map_or(0, Iterator::count)
    }

    fn is_link(&self) -> bool {
        fs::symlink_metadata(self.file())
            .unwrap()
            .file_type()
            .is_symlink()
    }
}

const REMOVE: SetupArgs = SetupArgs {
    remove: true,
    yes: false,
};
const YES: SetupArgs = SetupArgs {
    remove: false,
    yes: true,
};

#[test]
fn install_then_remove_leaves_an_absent_file_absent() {
    let f = Fixture::new();
    f.install();
    assert!(f.text().contains("ccworld"));
    let out = f.remove();
    assert!(!f.file().exists());
    assert!(out.contains("back as it was"));
    assert_eq!(f.image_count(), 0);
}

#[test]
fn install_then_remove_restores_four_space_file_without_newline_byte_for_byte() {
    let original = "{\n    \"model\": \"opus\",\n    \"env\": {\"A\": \"1\"}\n}";
    let f = Fixture::with_settings(original);
    f.install();
    assert_ne!(f.text(), original);
    f.remove();
    assert_eq!(f.text(), original);
}

#[test]
fn install_then_remove_restores_the_file_when_the_binary_has_another_name() {
    for exe in [
        "/opt/tools/ccw",
        "/opt/tools/ccworld-0.2",
        "/opt/tools/CCWorld",
    ] {
        let original = "{\"keep\": 1}";
        let f = Fixture::with_settings(original);
        assert_eq!(f.run_exe(YES, exe, "").0, 0, "{exe}");
        let (code, out) = f.run_exe(
            SetupArgs {
                remove: true,
                yes: true,
            },
            exe,
            "",
        );
        assert_eq!(code, 0, "{exe}: {out}");
        assert_eq!(f.text(), original, "{exe}: {out}");
    }
}

#[test]
fn a_second_install_under_another_name_does_not_duplicate_the_hooks() {
    let f = Fixture::with_settings("{}");
    assert_eq!(f.run_exe(YES, "/opt/tools/ccw", "").0, 0);
    let first = f.text();
    assert!(first.contains("'/opt/tools/ccw' hook"), "{first}");
    let (_, out) = f.run_exe(YES, "/opt/tools/ccw", "");
    assert!(out.contains("already set up"), "{out}");
    assert_eq!(f.text(), first);
}

#[test]
fn a_moved_binary_installs_again_and_remove_still_restores_the_original() {
    let original = "{\"model\":\"opus\"}";
    let f = Fixture::with_settings(original);
    f.install();
    let (code, out) = f.run_exe(SetupArgs::default(), "/new/place/ccworld", "y\n");
    assert_eq!(code, 0);
    assert!(out.contains("/new/place/ccworld"));
    assert!(f.text().contains("/new/place/ccworld"));
    f.remove();
    assert_eq!(f.text(), original);
}

#[test]
fn a_user_edit_before_a_second_install_keeps_the_edit_and_drops_only_ours_on_remove() {
    let f = Fixture::with_settings("{\"model\":\"opus\"}");
    f.install();
    let edited = f
        .text()
        .replace("\"model\": \"opus\"", "\"model\": \"sonnet\"");
    fs::write(f.file(), &edited).unwrap();
    f.run_exe(SetupArgs::default(), "/new/place/ccworld", "y\n");
    let out = f.remove();
    assert!(out.contains("reformatted"));
    let text = f.text();
    assert!(text.contains("\"sonnet\""));
    assert!(!text.contains("ccworld"));
}

#[test]
fn another_key_edited_after_install_survives_a_structural_remove_and_is_reported() {
    let f = Fixture::with_settings("{\"model\":\"opus\"}");
    f.install();
    let edited = f.text().replace("\"opus\"", "\"haiku\"");
    fs::write(f.file(), edited).unwrap();
    let out = f.remove();
    assert!(out.contains("reformatted"));
    assert_eq!(f.text(), "{\n  \"model\": \"haiku\"\n}\n");
    assert_eq!(f.image_count(), 0);
}

#[test]
fn a_before_image_that_holds_ccworld_hooks_is_not_restored() {
    let f = Fixture::new();
    f.install();
    // A fresh state directory, as after the first backup was lost.
    let body = f
        .text()
        .trim_end()
        .trim_end_matches('}')
        .replace("\n  }", "\n  },\n  \"x\": 1");
    let g = Fixture::with_settings(&format!("{body}\n}}\n"));
    g.run_exe(SetupArgs::default(), "/new/place/ccworld", "y\n");
    let out = g.remove();
    assert!(out.contains("reformatted"));
    assert!(!g.text().contains("ccworld"));
    assert!(g.text().contains("\"x\": 1"));
}

#[test]
fn declining_changes_nothing_and_saves_no_images() {
    let original = "{\"model\":\"opus\"}";
    let f = Fixture::with_settings(original);
    let (code, out) = f.run(SetupArgs::default(), "n\n");
    assert_eq!(code, 0);
    assert!(out.contains("Nothing changed."));
    assert_eq!(f.text(), original);
    assert!(!f.paths.setup_dir().exists());
}

#[test]
fn only_yes_or_y_in_any_case_counts_as_an_answer_to_apply() {
    for (answer, applied) in [
        ("YES\n", true),
        (" y \n", true),
        ("yep\n", false),
        ("", false),
    ] {
        let f = Fixture::with_settings("{}");
        f.run(SetupArgs::default(), answer);
        assert_eq!(f.text().contains("ccworld"), applied, "{answer:?}");
    }
}

#[test]
fn yes_applies_without_reading_input_and_wraps_an_existing_status_line() {
    let f = Fixture::with_settings("{\"statusLine\":{\"type\":\"command\",\"command\":\"mine\"}}");
    let (code, out) = f.run(YES, "");
    assert_eq!(code, 0);
    assert!(!out.contains("[y/N]"));
    assert!(f.text().contains("ccworld' statusline"));
    assert!(f.text().contains("mine"));
}

#[test]
fn yes_does_not_create_a_status_line() {
    let f = Fixture::with_settings("{}");
    f.run(YES, "");
    assert!(!f.text().contains("statusLine"));
}

#[test]
fn the_status_line_question_comes_only_when_one_exists_and_is_cleaned() {
    let f = Fixture::with_settings("{}");
    let (_, out) = f.run(SetupArgs::default(), "y\ny\n");
    assert!(!out.contains("status line"));
    let f = Fixture::with_settings(
        "{\"statusLine\":{\"type\":\"command\",\"command\":\"echo \\u001b[31mhi\"}}",
    );
    let (_, out) = f.run(SetupArgs::default(), "n\ny\n");
    assert!(out.contains("Also wrap your status line so ccworld can show plan usage? [y/N]"));
    assert!(out.contains("Your status line runs: echo [31mhi"));
    assert!(!out.contains('\u{1b}'));
    assert!(!f.text().contains("ccworld' statusline"));
    assert!(f.text().contains("ccworld"));
}

#[test]
fn a_yes_to_the_status_line_wraps_it_and_remove_restores_it() {
    let original = "{\"statusLine\":{\"type\":\"command\",\"command\":\"mine\"}}";
    let f = Fixture::with_settings(original);
    f.run(SetupArgs::default(), "y\ny\n");
    assert!(f.text().contains("ccworld' statusline"));
    // A second install finds the wrapper already ours and does not ask again.
    let (_, out) = f.run(SetupArgs::default(), "");
    assert!(out.contains("already set up"));
    f.remove();
    assert_eq!(f.text(), original);
}

#[test]
fn the_change_list_names_every_hook_event() {
    let f = Fixture::new();
    let (_, out) = f.run(SetupArgs::default(), "n\n");
    for (event, _) in HOOK_EVENTS {
        assert!(out.contains(event), "{event} missing from {out}");
    }
    assert!(out.contains("Apply these changes to"));
}

#[test]
fn a_second_install_with_nothing_to_change_says_so_without_asking() {
    let f = Fixture::new();
    f.install();
    let (code, out) = f.run(SetupArgs::default(), "");
    assert_eq!(code, 0);
    assert!(out.contains("ccworld is already set up in"));
    assert!(!out.contains("[y/N]"));
}

#[test]
fn removing_when_nothing_is_installed_says_so_and_touches_nothing() {
    let f = Fixture::with_settings("{ \"a\": 1 }");
    let (code, out) = f.run(REMOVE, "y\n");
    assert_eq!(code, 0);
    assert!(out.contains("ccworld is not set up in"));
    assert_eq!(f.text(), "{ \"a\": 1 }");
    assert!(!f.paths.setup_dir().exists());
}

#[test]
fn declining_a_removal_keeps_the_installed_file_and_images() {
    let f = Fixture::new();
    f.install();
    let installed = f.text();
    let (code, out) = f.run(REMOVE, "n\n");
    assert_eq!(code, 0);
    assert!(out.contains("Nothing changed."));
    assert_eq!(f.text(), installed);
    assert_eq!(f.image_count(), 2);
}

#[test]
fn invalid_json_is_refused_naming_the_file_and_the_reason() {
    let f = Fixture::with_settings("{ nope");
    let (code, out) = f.run(YES, "");
    assert_eq!(code, 1);
    assert!(out.contains("settings.json"));
    assert!(out.contains("not valid JSON"));
    assert_eq!(f.text(), "{ nope");
}

#[test]
fn settings_that_are_not_an_object_or_have_duplicate_keys_are_refused_both_ways() {
    for (text, reason) in [
        ("[1]", "not a JSON object"),
        ("{\"a\":1,\"a\":2}", "same key twice"),
    ] {
        for args in [YES, REMOVE] {
            let f = Fixture::with_settings(text);
            let (code, out) = f.run(args, "y\n");
            assert_eq!(code, 1);
            assert!(out.contains(reason), "{out}");
            assert_eq!(f.text(), text);
        }
    }
}

#[test]
fn a_file_that_is_not_utf8_is_refused() {
    let f = Fixture::new();
    fs::write(f.file(), [b'{', 0xff, b'}']).unwrap();
    let (code, out) = f.run(YES, "");
    assert_eq!(code, 1);
    assert!(out.contains("not UTF-8"));
}

#[test]
fn a_directory_in_place_of_the_file_is_refused() {
    let f = Fixture::new();
    fs::create_dir(f.file()).unwrap();
    let (code, out) = f.run(YES, "");
    assert_eq!(code, 1);
    assert!(out.contains("not a regular file"));
}

#[test]
fn a_file_over_the_size_limit_is_refused() {
    let big = format!(
        "{{\"a\":\"{}\"}}",
        "x".repeat(usize::try_from(MAX_SETTINGS).unwrap())
    );
    let f = Fixture::with_settings(&big);
    let (code, out) = f.run(YES, "");
    assert_eq!(code, 1);
    assert!(out.contains("too large"));
}

#[test]
fn a_binary_path_with_a_quote_is_refused_and_nothing_changes() {
    let f = Fixture::with_settings("{}");
    let (code, out) = f.run_exe(YES, "/it's/ccworld", "");
    assert_eq!(code, 1);
    assert!(out.contains("quote"));
    assert_eq!(f.text(), "{}");
    assert!(!f.paths.setup_dir().exists());
}

#[test]
fn a_binary_in_a_build_or_temp_directory_draws_a_warning_but_installs() {
    let f = Fixture::new();
    let (code, out) = f.run_exe(YES, "/work/proj/target/debug/ccworld", "");
    assert_eq!(code, 0);
    assert!(out.contains("Warning"));
    let (_, out) = f.run_exe(YES, "/scratch-temp/x/ccworld", "");
    assert!(out.contains("Warning"));
    let (_, out) = f.run_exe(YES, "/opt/targets/ccworld", "");
    assert!(!out.contains("Warning"));
}

#[test]
fn the_done_message_tells_the_user_to_remove_before_uninstalling() {
    let f = Fixture::new();
    let out = f.install();
    assert!(out.contains("ccworld setup --remove"));
    assert!(out.contains("restart running ones"));
}

#[test]
fn a_symlinked_settings_file_keeps_its_link_and_the_target_is_edited_and_restored() {
    let f = Fixture::new();
    let real = f.dir.write("dotfiles/settings.json", "{\"a\":1}");
    symlink(&real, f.file()).unwrap();
    f.install();
    assert!(f.is_link());
    assert!(fs::read_to_string(&real).unwrap().contains("ccworld"));
    f.remove();
    assert!(f.is_link());
    assert_eq!(fs::read_to_string(&real).unwrap(), "{\"a\":1}");
}

#[test]
fn a_file_replaced_by_a_link_after_install_is_cleaned_structurally() {
    let f = Fixture::new();
    f.install();
    let real = f.dir.write("dotfiles/settings.json", &f.text());
    fs::remove_file(f.file()).unwrap();
    symlink(&real, f.file()).unwrap();
    let out = f.remove();
    assert!(!fs::read_to_string(&real).unwrap().contains("ccworld"));
    assert!(f.is_link());
    assert!(out.contains("reformatted"));
}

const ESC_LINE: &str = "{\"statusLine\":{\"type\":\"command\",\"command\":\"echo \\u001b[31mhi\"}}";

#[test]
fn the_change_list_never_carries_escape_sequences_from_the_status_line() {
    let f = Fixture::with_settings(ESC_LINE);
    let (_, out) = f.run(SetupArgs::default(), "y\nn\n");
    assert!(out.contains("status line"));
    assert!(!out.contains('\u{1b}'));
}

#[test]
fn the_removal_list_never_carries_escape_sequences_either() {
    let f = Fixture::with_settings(ESC_LINE);
    f.run(YES, "");
    let (_, out) = f.run(REMOVE, "n\n");
    assert!(out.contains("restore status line"));
    assert!(!out.contains('\u{1b}'));
}

#[test]
fn a_status_line_that_cannot_be_wrapped_raises_no_question() {
    for text in [
        "{\"statusLine\":{\"type\":\"command\"}}",
        "{\"statusLine\":{\"type\":\"other\",\"command\":\"x\"}}",
    ] {
        let f = Fixture::with_settings(text);
        let (_, out) = f.run(SetupArgs::default(), "n\n");
        assert!(!out.contains("Also wrap"), "{text}: {out}");
    }
}

#[test]
fn a_status_line_without_a_type_is_not_asked_about_because_it_is_not_wrapped() {
    let f = Fixture::with_settings("{\"statusLine\":{\"command\":\"x\"}}");
    let (_, out) = f.run(SetupArgs::default(), "y\ny\n");
    assert!(!out.contains("Also wrap"), "{out}");
    assert!(out.contains("its type is not \"command\""), "{out}");
    assert!(f.text().contains("\"command\": \"x\""), "{}", f.text());
}

#[test]
fn a_failure_to_save_the_restore_image_after_the_write_is_reported_truthfully() {
    let f = Fixture::new();
    f.install();
    let dir = f.paths.setup_dir();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let (code, out) = f.run_exe(SetupArgs::default(), "/new/place/ccworld", "y\n");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(code, 1);
    assert!(out.contains("were written, but the restore image was not saved"));
    assert!(!out.contains("nothing was changed"));
    assert!(f.text().contains("/new/place/ccworld"));
}

#[test]
fn a_failure_to_delete_the_saved_copies_after_the_restore_is_reported_truthfully() {
    let f = Fixture::new();
    f.install();
    fs::create_dir(f.paths.setup_dir().join("settings.before.json")).unwrap();
    let (code, out) = f.run(REMOVE, "y\n");
    assert_eq!(code, 1);
    assert!(out.contains("were removed, but the saved copies were not deleted"));
    assert!(!out.contains("nothing was changed"));
    assert!(!f.file().exists());
}

#[test]
fn two_config_dirs_sharing_a_state_dir_each_restore_their_own_file_byte_for_byte() {
    let a_original = "{\n    \"model\": \"opus\"\n}";
    let a = Fixture::with_settings(a_original);
    let b_dir = a.dir.path().join("home/other");
    fs::create_dir_all(&b_dir).unwrap();
    let b_original = "{\"model\":   \"haiku\"}";
    fs::write(b_dir.join("settings.json"), b_original).unwrap();
    let b = Fixture {
        dir: TempDir::new("setup-b"),
        paths: Paths {
            claude_dir: b_dir,
            ..a.paths.clone()
        },
    };
    a.install();
    b.install();
    a.remove();
    assert_eq!(a.text(), a_original);
    b.remove();
    assert_eq!(b.text(), b_original);
}
