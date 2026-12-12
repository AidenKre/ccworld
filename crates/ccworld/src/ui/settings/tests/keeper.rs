//! Tests for the keeper's lines on the settings screen.

use std::path::PathBuf;

use super::*;
use crate::claude::settings_gen::Profile;

/// A screen showing a hand-written profile.
fn showing(keeper: Profile) -> SettingsScreen {
    SettingsScreen::open(&Prefs {
        keeper,
        ..Prefs::default()
    })
}

fn mine() -> Profile {
    Profile {
        directory: PathBuf::from("/srv/h/agents/mine"),
        model: "opus".to_string(),
        name: "night watch".to_string(),
        extra_args: vec!["--effort".to_string(), "high".to_string()],
        safety: true,
        notes: None,
        session_file: None,
        command: None,
    }
}

/// The text inside the box on its row `row`.
fn inside(s: &SettingsScreen, row: u16) -> String {
    let f = drawn(s, &info("p", None, &[]));
    line(&f, X + 2, Y + row, 52).trim_end().to_string()
}

#[test]
fn the_screen_shows_each_field_of_the_profile() {
    let s = showing(mine());
    assert_eq!(inside(&s, 7), "  keeper safety   on");
    assert_eq!(inside(&s, 8), "");
    assert_eq!(inside(&s, 10), "keeper profile (change it in the file)");
    assert_eq!(inside(&s, 11), "  dir             ~/agents/mine");
    assert_eq!(inside(&s, 12), "  model           opus");
    assert_eq!(inside(&s, 13), "  name            night watch");
    assert_eq!(inside(&s, 14), "  args            --effort high");
    assert_eq!(inside(&s, 15), "");
}

#[test]
fn the_built_in_profile_is_named_as_such() {
    let s = opened();
    assert_eq!(inside(&s, 11), "  dir             built-in");
    assert_eq!(inside(&s, 12), "  model           sonnet");
    assert_eq!(inside(&s, 13), "  name            keeper");
    assert_eq!(inside(&s, 14), "  args            none");
}

#[test]
fn safety_off_shows_a_one_line_warning_in_danger() {
    let s = showing(Profile {
        safety: false,
        extra_args: vec!["--tools".to_string()],
        ..mine()
    });
    assert_eq!(inside(&s, 7), "  keeper safety   off");
    assert_eq!(
        inside(&s, 8),
        "  safety off: the keeper's sends are not asked about"
    );
    assert_eq!(inside(&s, 9), "");
    let f = drawn(&s, &info("p", None, &[]));
    assert_eq!(style_at(&f, X + 4, Y + 8).fg, tone_rgb(Tone::Danger));
}

#[test]
fn the_third_row_switches_safety_and_the_warning_follows() {
    let mut s = showing(mine());
    s.key(Key::Char('k'));
    let p = changed(s.key(Key::Char('l')));
    assert!(!p.keeper.safety);
    assert_eq!(
        p.keeper,
        Profile {
            safety: false,
            ..mine()
        }
    );
    assert_eq!(inside(&s, 7), "› keeper safety   off");
    assert!(inside(&s, 8).starts_with("  safety off: "));
    assert!(changed(s.key(Key::Char('h'))).keeper.safety);
    assert_eq!(inside(&s, 8), "");
}

#[test]
fn a_refused_argument_is_shown_with_the_reason_while_safety_is_on() {
    let s = showing(Profile {
        extra_args: vec!["--verbose".to_string(), "--tools".to_string()],
        ..mine()
    });
    assert_eq!(inside(&s, 8), "  refused while safety is on: --tools");
    let f = drawn(&s, &info("p", None, &[]));
    assert_eq!(style_at(&f, X + 4, Y + 8).fg, tone_rgb(Tone::Danger));
}

#[test]
fn long_and_unprintable_values_stay_inside_the_box() {
    let s = showing(Profile {
        directory: PathBuf::from(format!("/srv/{}/agent", "d".repeat(80))),
        model: "m\u{7}".repeat(60),
        name: "名".repeat(40),
        extra_args: vec!["x".repeat(90)],
        ..mine()
    });
    let f = drawn(&s, &info("p", None, &[]));
    for row in 8..15 {
        assert_eq!(line(&f, X + 54, Y + row, 2), " │", "row {row}");
        assert_eq!(f.get(X + 56, Y + row), blank(136, 40).get(0, 0));
    }
    let dir = inside(&s, 11);
    assert!(dir.starts_with("  dir             …"), "{dir}");
    assert!(dir.ends_with("/agent"), "{dir}");
    assert!(!inside(&s, 12).contains('\u{7}'));
    assert!(inside(&s, 8).ends_with('…'), "{}", inside(&s, 8));
    assert!(inside(&s, 14).ends_with('…'), "{}", inside(&s, 14));
}

#[test]
fn arguments_too_long_for_the_line_say_how_many_there_are() {
    let args = |all: &[&str]| {
        let s = showing(Profile {
            safety: false,
            extra_args: all.iter().map(ToString::to_string).collect(),
            ..mine()
        });
        inside(&s, 14)
    };
    let flags = [
        "--verbose",
        "--debug",
        "api",
        "--effort",
        "high",
        "--dangerously-skip-permissions",
    ];
    assert_eq!(
        args(&flags),
        "  args            6 args: --verbose --debug api --e…"
    );
    let fits = "x".repeat(34);
    assert_eq!(args(&[&fits]), format!("  args            {fits}"));
    assert_eq!(
        args(&[&"x".repeat(35)]),
        format!("  args            1 arg: {}…", "x".repeat(26))
    );
}

#[test]
fn default_profile_with_its_own_model_and_arguments_is_shown_as_it_is_launched() {
    let tmp = crate::testutil::TempDir::new("screen-builtin");
    let builtin = Profile {
        directory: PathBuf::from("/srv/h/keeper"),
        model: "built-model".to_string(),
        extra_args: vec!["--verbose".to_string()],
        ..Profile::new("")
    };
    let file =
        crate::prefs::PrefsFile::load(tmp.path().join("none.json")).with_builtin(builtin.clone());
    assert_eq!(file.prefs().keeper, file.keeper(&builtin));
    assert_eq!(file.prefs().keeper, builtin);
    let s = SettingsScreen::open(&file.prefs());
    assert_eq!(inside(&s, 11), "  dir             ~/keeper");
    assert_eq!(inside(&s, 12), "  model           built-model");
    assert_eq!(inside(&s, 14), "  args            --verbose");
}

#[test]
fn default_profile_whose_notes_cannot_be_allowed_is_shown_as_refused() {
    let with = |notes: &str, safety| {
        showing(Profile {
            notes: Some(PathBuf::from(notes)),
            safety,
            ..mine()
        })
    };
    for notes in ["/srv/h/(x)/notes.md", "/srv/h/.claude/keeper/notes.md"] {
        assert_eq!(
            inside(&with(notes, true), 8),
            "  refused while safety is on: the notes file's path"
        );
        let off = inside(&with(notes, false), 8);
        assert!(off.starts_with("  safety off: "), "{off}");
    }
    assert_eq!(inside(&with("/srv/h/keeper/notes.md", true), 8), "");
}
