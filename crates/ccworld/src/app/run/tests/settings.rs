//! Tests for the settings screen in the running app: opening and closing it, who gets the keys,
//! saving, reloading a hand edit, and the notifications switch.

use std::os::unix::fs::MetadataExt;

use ccworld_term::Cell;

use super::*;
use crate::claude::statusline_input::StatuslineSnapshot;
use crate::model::types::{Usage, UsageWindow};
use crate::prefs::{Prefs, SeaIce};
use crate::statusline::encode_snapshot;

/// What the screen's first row says, and so whether the box is in the frame.
const ROW: &str = "sea ice follows";

fn text(frame: &Frame) -> String {
    let mut out = String::new();
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            if let Some(Cell::Glyph { ch, .. } | Cell::Scaled { ch, .. }) = frame.get(col, row) {
                out.push(ch);
            }
        }
        out.push('\n');
    }
    out
}

fn settings_path(r: &Rig) -> PathBuf {
    r.dir.path().join("state/settings.json")
}

fn press(app: &mut App, term: &mut Term, keys: &[Key], now: u64) {
    for key in keys {
        app.handle(&Input::Key(*key), term, now);
    }
}

fn last(term: &Term) -> String {
    text(term.fake.frames.last().unwrap())
}

#[test]
fn s_opens_the_screen_and_esc_closes_it_to_the_frame_without_it() {
    let r = rig("set-open");
    r.session(11, "a");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(!last(&term).contains(ROW));
    press(&mut app, &mut term, &[Key::Char('s')], START);
    assert!(app.settings_open());
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(last(&term).contains(ROW));
    press(&mut app, &mut term, &[Key::Esc], START);
    assert!(!app.settings_open());
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(!last(&term).contains(ROW));
    assert_eq!(term.fake.frames[2], term.fake.frames[0]);
}

#[test]
fn the_path_under_the_home_directory_is_shown_with_a_tilde() {
    let r = rig("set-home");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.home = r.dir.path().to_string_lossy().into_owned();
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    let shown = last(&term);
    let line = shown.lines().find(|l| l.contains("file:")).unwrap();
    assert!(line.contains("file: ~/state/settings.json"), "{line}");
}

#[test]
fn with_the_screen_open_keys_reach_only_the_screen_and_ctrl_c_quits() {
    let r = rig("set-keys");
    r.session(11, "a");
    r.session(12, "b");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    let before = app.selection.clone();
    press(&mut app, &mut term, &[Key::Char('s')], START);
    let keys = [Key::Char('j'), Key::Char('k'), Key::Tab, Key::Enter];
    press(&mut app, &mut term, &keys, START);
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('x')],
        START,
    );
    assert_eq!(app.selection, before);
    assert!(app.rename.is_none());
    assert!(app.settings_open());
    assert_eq!(term.fake.switches, Vec::<u32>::new());
    press(&mut app, &mut term, &[Key::Char('q')], START);
    assert!(!app.quit_requested());
    assert!(!app.settings_open());
    press(&mut app, &mut term, &[Key::Char('s'), Key::CtrlC], START);
    assert!(app.quit_requested());
}

#[test]
fn s_is_a_letter_in_the_rename_editor() {
    let r = rig("set-rename");
    r.session(11, "a");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('s')],
        START,
    );
    assert!(app.rename.is_some());
    assert!(!app.settings_open());
}

#[test]
fn a_change_is_in_the_file_before_the_next_tick_returns() {
    let r = rig("set-save");
    let (mut app, mut term) = (r.app(), r.term());
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    press(
        &mut app,
        &mut term,
        &[Key::Char('s'), Key::Char('l')],
        START,
    );
    let want = Prefs {
        sea_ice: SeaIce::FiveHour,
        ..Prefs::default()
    };
    assert_eq!(app.prefs(), want);
    assert_eq!(PrefsFile::load(settings_path(&r)).prefs(), want);
    assert_eq!(app.flash(START), None);
}

#[test]
fn a_failed_save_flashes_and_the_value_stays_for_this_run() {
    let r = rig("set-nosave");
    r.dir.write("blocker", "a regular file");
    let blocked = r.dir.path().join("blocker/settings.json");
    let names = r.paths.names_file();
    let mut app = Rig::app_at(names);
    app.prefs_file = PrefsFile::load(blocked);
    let mut term = r.term();
    press(
        &mut app,
        &mut term,
        &[Key::Char('s'), Key::Char('l')],
        START,
    );
    let flash = app.flash(START).unwrap_or_default();
    assert!(flash.starts_with("could not save settings: "), "{flash}");
    assert_eq!(app.prefs().sea_ice, SeaIce::FiveHour);
}

#[test]
fn a_hand_edit_is_picked_up_on_the_five_second_check_and_shown() {
    let r = rig("set-reload");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    r.dir
        .write("state/settings.json", r#"{"notifications": false}"#);
    app.tick(&mut src, &mut term, START + 4_900).unwrap();
    assert!(app.prefs().notifications);
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    assert!(!app.prefs().notifications);
    let shown = last(&term);
    let line = shown.lines().find(|l| l.contains("notifications")).unwrap();
    assert!(line.contains("off"), "{line}");
}

/// Session "a" (pid 41) asks for permission at `START + 100`; the app starts with the
/// notifications switch as `on` says.
fn asked_with(name: &str, on: bool) -> (Rig, App, Sources, Term) {
    let r = rig(name);
    if !on {
        r.dir
            .write("state/settings.json", r#"{"notifications": false}"#);
    }
    r.session(41, "a");
    r.ev("a", START + 100, "PermissionRequest");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    (r, app, src, term)
}

#[test]
fn a_notice_decided_while_off_is_never_sent_later() {
    let (r, mut app, mut src, mut term) = asked_with("set-off", false);
    assert_eq!(app.held, Vec::new());
    assert_eq!(term.fake.focus_asks, Vec::<Vec<u32>>::new());
    let toggle = [Key::Char('s'), Key::Char('j'), Key::Char('l'), Key::Esc];
    press(&mut app, &mut term, &toggle, START + 300);
    assert!(app.prefs().notifications);
    app.tick(&mut src, &mut term, START + 1_200).unwrap();
    app.tick(&mut src, &mut term, START + 2_000).unwrap();
    assert_eq!(app.held, Vec::new());
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
    r.session(42, "b");
    r.ev("b", START + 2_100, "PermissionRequest");
    app.tick(&mut src, &mut term, START + 3_000).unwrap();
    assert_eq!(term.fake.focus_asks, [vec![42]]);
    app.handle(&Input::Focused { pids: vec![] }, &mut term, START + 3_100);
    app.tick(&mut src, &mut term, START + 3_200).unwrap();
    let ids: Vec<&str> = term.fake.notes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["ccw-1700000000000-2"]);
}

#[test]
fn turning_notifications_off_drops_the_notices_being_held() {
    let (_r, mut app, mut src, mut term) = asked_with("set-drop", true);
    assert_eq!(app.held.len(), 1);
    let off = [Key::Char('s'), Key::Char('j'), Key::Char('l'), Key::Esc];
    press(&mut app, &mut term, &off, START + 250);
    app.handle(&Input::Focused { pids: vec![] }, &mut term, START + 300);
    app.tick(&mut src, &mut term, START + 400).unwrap();
    assert_eq!(app.held, Vec::new());
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
}

#[test]
fn done_ship_focus_polling_is_the_same_with_notifications_off() {
    let asks = |on: bool| {
        let r = rig("set-done");
        if !on {
            r.dir
                .write("state/settings.json", r#"{"notifications": false}"#);
        }
        r.session(61, "d");
        r.ev("d", START + 100, "Stop");
        let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
        term.answer = true;
        r.run(&mut app, &mut src, &mut term, 300).unwrap();
        term.fake.focus_asks
    };
    let on = asks(true);
    assert_eq!(on, vec![vec![61]; 60]);
    assert_eq!(asks(false), on);
}

#[test]
fn the_five_hour_hint_needs_known_usage_without_that_window() {
    let window = UsageWindow {
        used_pct: 3,
        resets_at_s: 1,
    };
    let view = |usage| FleetView {
        usage,
        ..FleetView::default()
    };
    let five = Prefs {
        sea_ice: SeaIce::FiveHour,
        ..Prefs::default()
    };
    let weekly = Usage {
        five_hour: None,
        seven_day: Some(window.clone()),
    };
    let both = Usage {
        five_hour: Some(window),
        ..weekly.clone()
    };
    let hint = no_five_hour_hint(&view(Some(weekly.clone())), &five);
    assert_eq!(hint.as_deref(), Some("(no 5-hour limit)"));
    assert_eq!(no_five_hour_hint(&view(None), &five), None);
    assert_eq!(no_five_hour_hint(&view(Some(both)), &five), None);
    let auto = Prefs {
        sea_ice: SeaIce::Auto,
        ..five
    };
    assert_eq!(no_five_hour_hint(&view(Some(weekly)), &auto), None);
}

#[test]
fn choosing_the_seven_day_limit_changes_the_next_frames_ice() {
    let r = rig("set-ice");
    r.session(11, "a");
    r.hooks();
    let snap = StatuslineSnapshot {
        session_id: "a".into(),
        ts_ms: START,
        usage: Usage {
            five_hour: Some(UsageWindow {
                used_pct: 23,
                resets_at_s: START / 1000 + 3_600,
            }),
            seven_day: Some(UsageWindow {
                used_pct: 61,
                resets_at_s: START / 1000 + 86_400,
            }),
        },
    };
    r.dir
        .write("state/statusline/a.json", &encode_snapshot(&snap));
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    let ice = |app: &App| app.composer.ice_shown();
    app.tick(&mut src, &mut term, START).unwrap();
    let mut now = START;
    while ice(&app) != 230 && now < START + 10_000 {
        now += 200;
        app.tick(&mut src, &mut term, now).unwrap();
    }
    assert_eq!(ice(&app), 230);
    press(&mut app, &mut term, &[Key::Char('s'), Key::Char('h')], now);
    assert_eq!(app.prefs().sea_ice, SeaIce::SevenDay);
    app.tick(&mut src, &mut term, now + 200).unwrap();
    assert_eq!(ice(&app), 610);
}

#[test]
fn a_window_too_small_for_the_picture_shows_only_the_size_message_with_settings_open() {
    for size in [(50, 20), (100, 30)] {
        let r = rig("set-small");
        r.hooks();
        let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
        press(&mut app, &mut term, &[Key::Char('s')], START);
        assert!(app.settings_open());
        term.fake.size = size;
        app.tick(&mut src, &mut term, START).unwrap();
        let shown = last(&term);
        let want = format!(
            "window too small: need 136 x 40, have {} x {}",
            size.0, size.1
        );
        let line = shown.lines().nth(usize::from(size.1 / 2)).unwrap();
        assert_eq!(line.trim(), want);
        assert!(!shown.contains("settings"), "{shown}");
        assert!(!shown.contains(ROW), "{shown}");
    }
}

#[test]
fn a_hidden_settings_screen_gets_no_keys_and_is_still_open_when_the_window_grows() {
    let r = rig("set-hidden");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    let before = app.prefs();
    press(&mut app, &mut term, &[Key::Char('s')], START);
    term.fake.size = (100, 30);
    // Keys that would change a setting and save it, move the row, or close the screen.
    let keys = [Key::Char('l'), Key::Char('j'), Key::Char(' '), Key::Esc];
    press(&mut app, &mut term, &keys, START);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(app.settings_open());
    assert!(!app.quit_requested());
    assert_eq!(app.prefs(), before);
    assert!(!settings_path(&r).exists());
    term.fake.size = (200, 40);
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert!(last(&term).contains(ROW));
    // The screen is the one that was left: the row is the first and a key now acts.
    press(&mut app, &mut term, &[Key::Char('l')], START + 200);
    assert_ne!(app.prefs(), before);
    assert!(settings_path(&r).exists());
}

#[test]
fn q_and_ctrl_c_quit_from_a_hidden_settings_screen() {
    for key in [Key::Char('q'), Key::CtrlC] {
        let r = rig("set-hidden-quit");
        let (mut app, mut term) = (r.app(), r.term());
        press(&mut app, &mut term, &[Key::Char('s')], START);
        term.fake.size = (100, 30);
        press(&mut app, &mut term, &[key], START);
        assert!(app.quit_requested());
    }
}

#[test]
fn s_in_a_window_too_small_opens_no_screen_and_saves_nothing_when_the_window_grows() {
    let r = rig("set-small-s");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    let before = app.prefs();
    term.fake.size = (100, 30);
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(!app.settings_open());
    assert!(last(&term).contains("window too small"));
    press(&mut app, &mut term, &[Key::Char('x'), Key::Enter], START);
    term.fake.size = (200, 40);
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert!(!last(&term).contains(ROW));
    // Nothing is open, so keys that would change a setting only move the selection.
    press(
        &mut app,
        &mut term,
        &[Key::Char('l'), Key::Enter],
        START + 200,
    );
    assert_eq!(app.prefs(), before);
    assert!(!settings_path(&r).exists());
}

#[test]
fn a_save_keeps_a_keeper_hand_edit_not_yet_picked_up_and_then_shows_it() {
    let r = rig("set-keeper-edit");
    r.hooks();
    r.dir
        .write("state/settings.json", r#"{"keeper": {"safety": false}}"#);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(last(&term).contains("safety off: "));
    r.dir
        .write("state/settings.json", r#"{"keeper": {"safety": true}}"#);
    // The sea ice row changes before the five-second look at the file.
    press(&mut app, &mut term, &[Key::Char('l')], START + 200);
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert!(app.prefs().keeper.safety);
    assert!(PrefsFile::load(settings_path(&r)).prefs().keeper.safety);
    assert!(!last(&term).contains("safety off: "));
}

#[test]
fn a_hand_edit_of_the_keeper_is_picked_up_and_shown() {
    let r = rig("set-keeper-reload");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    press(&mut app, &mut term, &[Key::Char('s')], START);
    app.tick(&mut src, &mut term, START).unwrap();
    r.dir.write(
        "state/settings.json",
        r#"{"keeper": {"model": "opus", "safety": false}}"#,
    );
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    assert_eq!(app.prefs().keeper.model, "opus");
    let shown = last(&term);
    assert!(shown.contains("safety off: "), "{shown}");
    assert!(shown.contains("model           opus"), "{shown}");
}
