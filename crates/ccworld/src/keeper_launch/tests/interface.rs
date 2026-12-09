//! What a launch takes from the user's own Claude Code settings.

use super::*;
use crate::claude::compact::parse_settings;

const OWN: &str = r#"{
  "statusLine": {"type": "command", "command": "my-line --short", "padding": 0},
  "voice": {"enabled": true, "mode": "tap"},
  "voiceEnabled": true,
  "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "mine"}]}]},
  "permissions": {"allow": ["SendMessage", "Bash"]},
  "env": {"TOKEN": "x"},
  "model": "opus"
}"#;

/// The text of the settings the keeper of `world` is started with.
fn started_with(world: &World, profile: &Profile) -> String {
    assert_eq!(world.open(profile).0, Ok(Outcome::Opened));
    read_capped(&world.settings(), MAX_TEXT).unwrap().unwrap()
}

#[test]
fn a_safe_keeper_has_the_users_status_line() {
    let w = World::new();
    w.tmp.write("home/.claude/settings.json", OWN);
    let got = parse_settings(&started_with(&w, &w.profile())).unwrap();
    let want = parse_settings(OWN).unwrap();
    assert_eq!(got.get("statusLine"), want.get("statusLine"));
}

#[test]
fn a_safe_keeper_has_the_users_voice_settings() {
    let mut w = World::new();
    let dir = w.tmp.path().join("elsewhere");
    w.env.insert("CLAUDE_CONFIG_DIR".to_string(), text(&dir));
    w.paths = Paths::from_env(&w.env).unwrap();
    w.tmp.write("elsewhere/settings.json", OWN);
    let got = parse_settings(&started_with(&w, &w.profile())).unwrap();
    let want = parse_settings(OWN).unwrap();
    assert_eq!(got.get("voice"), want.get("voice"));
    assert_eq!(got.get("voiceEnabled"), want.get("voiceEnabled"));
}

#[test]
fn nothing_else_of_the_users_settings_reaches_the_keeper() {
    let w = World::new();
    let profile = w.profile();
    let mut without = parse_settings(&started_with(&w, &profile)).unwrap();
    w.tmp.write("home/.claude/settings.json", OWN);
    let mut with = parse_settings(&started_with(&w, &profile)).unwrap();
    for key in ["statusLine", "voice", "voiceEnabled"] {
        assert_eq!(without.remove(key), None, "{key}");
        assert!(with.remove(key).is_some(), "{key}");
    }
    assert_eq!(with, without);
}

#[test]
fn a_user_file_that_cannot_be_used_does_not_stop_the_keeper() {
    let w = World::new();
    let profile = w.profile();
    let plain = started_with(&w, &profile);
    // Over the cap by its padding alone.
    let large = format!("{OWN}{}", " ".repeat(1 << 20));
    let unusable = ["", "not json", "[1]", r#"{"voiceEnabled":"on"}"#, &large];
    for text in unusable {
        w.tmp.write("home/.claude/settings.json", text);
        assert_eq!(started_with(&w, &profile), plain, "{text:.20}");
    }
    let file = w.tmp.path().join("home/.claude/settings.json");
    fs::remove_file(&file).unwrap();
    // A link to itself cannot be read at all.
    std::os::unix::fs::symlink(&file, &file).unwrap();
    assert_eq!(started_with(&w, &profile), plain);
}

#[test]
fn a_keeper_with_safety_off_is_not_given_them_a_second_time() {
    let w = World::new();
    let mut profile = w.profile();
    profile.safety = false;
    w.tmp.write("home/.claude/settings.json", OWN);
    let got = parse_settings(&started_with(&w, &profile)).unwrap();
    assert_eq!(got.get("statusLine"), None);
    assert_eq!(got.get("voice"), None);
    assert_eq!(got.get("voiceEnabled"), None);
}
