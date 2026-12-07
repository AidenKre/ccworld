use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ccworld_term::{Caps, Input, Key};

use super::*;
use crate::app::fake::FakeTerminal;
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::events::EventLine;
use crate::model::types::{Activity, Snapshot};
use crate::prefs::PrefsFile;
use crate::prefs::SeaIce;
use crate::testutil::TempDir;
use crate::ui::compose::ComposeInput;

const START: u64 = 100_000_000;
const NOW: u64 = START + 10;

fn file(id: &str, pid: u32, started: u64) -> SessionFile {
    SessionFile {
        pid,
        session_id: id.to_owned(),
        cwd: PathBuf::from(format!("/srv/{id}")),
        name: None,
        name_source: None,
        status: Some(SessionStatus::Busy),
        started_at_ms: Some(started),
        status_updated_at_ms: None,
    }
}

fn ev(id: &str, ts_ms: u64, event: &str) -> EventLine {
    EventLine {
        ts_ms,
        event: event.to_owned(),
        session_id: id.to_owned(),
        tool: Some("Bash".to_owned()),
        detail: Some("ls".to_owned()),
        ..EventLine::default()
    }
}

/// Three ships drawn top to bottom: "a" working (pid 11), "b" done (pid 12) and "c" blocked
/// (pid 13), with renames kept in `names`. The notifier holds a click target for "c".
fn app(names: &Path) -> App {
    let files = [file("a", 11, 1), file("b", 12, 2), file("c", 13, 3)];
    let snap = Snapshot {
        now_ms: START + 3,
        sessions: files.to_vec(),
        events: vec![
            ev("b", START + 1, "Stop"),
            ev("c", START + 2, "PermissionRequest"),
        ],
        alive: files.iter().map(|f| f.pid).collect(),
        ..Snapshot::default()
    };
    let mut fleet = Fleet::new(BTreeMap::new(), START);
    let transitions = fleet.update(&snap);
    let mut notifier = Notifier::new(START);
    let notices = notifier.decide(&transitions, &fleet.view(START + 3));
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].id, "ccw-100000000-1");
    let mut app = App::new(AppParts {
        fleet,
        names: NamesFile::load(names.to_path_buf()),
        notifier,
        started_ms: START,
        date: Box::new(|_| None),
        prefs: PrefsFile::load(names.with_file_name("settings.json")),
        uid: 0,
        home: String::new(),
    });
    let view = app.fleet.view(NOW);
    // The ships sail in from the edges and have positions only once half in the picture:
    // three routes a frame, then 6 s to arrive.
    for t_ms in [0, 200, 6_000] {
        let input = ComposeInput {
            view: &view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW,
            offset_at: &|_| 0,
            t_ms,
            sea_ice: SeaIce::Auto,
        };
        app.composer.compose(&input, 136, 40, Caps::default());
    }
    assert_eq!(app.composer.positions().len(), 3);
    app
}

fn press(app: &mut App, term: &mut FakeTerminal, keys: &[Key]) {
    for key in keys {
        app.handle(&Input::Key(*key), term, NOW);
    }
}

fn select(app: &mut App, id: &str) {
    let view = app.fleet.view(NOW);
    let mut term = FakeTerminal::default();
    for _ in 0..view.ships.len() {
        if app.selection.get() == Some(id) {
            return;
        }
        press(app, &mut term, &[Key::Char('j')]);
    }
    assert_eq!(app.selection.get(), Some(id));
}

fn activity(app: &App, id: &str) -> Activity {
    let view = app.fleet.view(NOW + 1);
    view.ships
        .into_iter()
        .find(|s| s.id == id)
        .unwrap()
        .activity
}

fn ship_name(app: &App, id: &str) -> String {
    let view = app.fleet.view(NOW);
    view.ships.into_iter().find(|s| s.id == id).unwrap().name
}

#[test]
fn map_keys_and_arrows_name_the_four_directions() {
    let cases = [
        (Key::Char('h'), Dir::Left),
        (Key::Left, Dir::Left),
        (Key::Char('j'), Dir::Down),
        (Key::Down, Dir::Down),
        (Key::Char('k'), Dir::Up),
        (Key::Up, Dir::Up),
        (Key::Char('l'), Dir::Right),
        (Key::Right, Dir::Right),
    ];
    for (key, dir) in cases {
        assert_eq!(dir_of(key), Some(dir), "{key:?}");
    }
    for key in [Key::Char('x'), Key::Tab, Key::Enter, Key::Char('q')] {
        assert_eq!(dir_of(key), None, "{key:?}");
    }
}

#[test]
fn j_k_and_arrows_move_by_drawn_position() {
    let dir = TempDir::new("app-move");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    press(&mut app, &mut term, &[Key::Char('j')]);
    assert_eq!(app.selection.get(), Some("a"));
    let steps = [
        // The ships lie at a (58, 61), b (127, 53) and c (193, 90); a press with nothing
        // further that way wraps to the far side.
        (Key::Char('j'), "c"),
        (Key::Down, "b"),
        (Key::Char('j'), "a"),
        (Key::Char('k'), "b"),
        (Key::Up, "c"),
    ];
    for (key, want) in steps {
        let mut expected = app.selection.clone();
        expected.step_dir(
            dir_of(key).unwrap(),
            app.composer.positions(),
            app.composer.unberthed(),
        );
        press(&mut app, &mut term, &[key]);
        assert_eq!(app.selection.get(), Some(want), "{key:?}");
        assert_eq!(app.selection, expected, "{key:?}");
    }
    assert_eq!(term.switches, Vec::<u32>::new());
    assert!(!app.quit_requested());
}

#[test]
fn tab_and_back_tab_walk_the_attention_queue() {
    let dir = TempDir::new("app-tab");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    select(&mut app, "a");
    press(&mut app, &mut term, &[Key::Tab]);
    assert_eq!(app.selection.get(), Some("c"));
    press(&mut app, &mut term, &[Key::Tab]);
    assert_eq!(app.selection.get(), Some("b"));
    press(&mut app, &mut term, &[Key::Tab]);
    assert_eq!(app.selection.get(), Some("c"));
    press(&mut app, &mut term, &[Key::BackTab]);
    assert_eq!(app.selection.get(), Some("b"));
    select(&mut app, "a");
    press(&mut app, &mut term, &[Key::BackTab]);
    assert_eq!(app.selection.get(), Some("b"));
}

#[test]
fn enter_asks_for_a_switch_and_visits_only_when_it_succeeds() {
    let dir = TempDir::new("app-enter");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(term.switches, [12]);
    let done = Activity::Done {
        since_ms: START + 1,
    };
    assert_eq!(activity(&app, "b"), done);
    let ok = Input::Switched {
        pid: 12,
        result: Ok(()),
    };
    app.handle(&ok, &mut term, NOW + 5);
    let anchored = Activity::Anchored { since_ms: NOW + 5 };
    assert_eq!(activity(&app, "b"), anchored);
    assert!(app.pending_switch.is_empty());
    assert_eq!(app.flash(NOW + 5), None);
    assert!(!app.quit_requested());
}

#[test]
fn a_failed_switch_flashes_for_five_seconds_and_visits_nothing() {
    let dir = TempDir::new("app-fail");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal {
        remote: Some("no remote control".to_owned()),
        ..FakeTerminal::default()
    };
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Enter]);
    let at = NOW + 100;
    let err = Input::Switched {
        pid: 12,
        result: Err("x".to_owned()),
    };
    app.handle(&err, &mut term, at);
    let done = Activity::Done {
        since_ms: START + 1,
    };
    assert_eq!(activity(&app, "b"), done);
    assert!(app.pending_switch.is_empty());
    assert_eq!(app.flash(at), Some("could not switch: x"));
    assert_eq!(app.flash(at + FLASH_MS - 1), Some("could not switch: x"));
    assert_eq!(app.flash(at + FLASH_MS), None);
    assert!(!app.quit_requested());
}

#[test]
fn a_late_answer_for_an_unasked_pid_visits_nothing() {
    let dir = TempDir::new("app-late");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    let ok = Input::Switched {
        pid: 12,
        result: Ok(()),
    };
    app.handle(&ok, &mut term, NOW);
    let done = Activity::Done {
        since_ms: START + 1,
    };
    assert_eq!(activity(&app, "b"), done);
    assert_eq!(app.flash(NOW), None);
}

#[test]
fn enter_with_nothing_selected_switches_nothing() {
    let dir = TempDir::new("app-none");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    press(&mut app, &mut term, &[Key::Enter, Key::Char('r'), Key::Esc]);
    press(&mut app, &mut term, &[Key::Char('x'), Key::Backspace]);
    assert_eq!(app.selection.get(), None);
    assert!(!app.quit_requested());
    assert_eq!(term.switches, Vec::<u32>::new());
    assert!(app.pending_switch.is_empty());
    assert_eq!(app.rename, None);
}

#[test]
fn a_click_switches_to_the_window_of_the_notice_target() {
    let dir = TempDir::new("app-click");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    let click = |id: &str| Input::NotificationClicked { id: id.to_owned() };
    app.handle(&click("ccw-9"), &mut term, NOW);
    assert_eq!(term.switches, Vec::<u32>::new());
    app.handle(&click("ccw-100000000-1"), &mut term, NOW);
    assert_eq!(term.switches, [13]);
    assert_eq!(app.pending_switch.get(&13).map(String::as_str), Some("c"));
}

#[test]
fn rename_saves_to_disk_then_shows_the_name() {
    let dir = TempDir::new("app-rename");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = FakeTerminal::default();
    select(&mut app, "b");
    assert_eq!(ship_name(&app, "b"), "b");
    press(&mut app, &mut term, &[Key::Char('r')]);
    let editor = app.rename.as_ref().unwrap();
    assert_eq!((editor.id.as_str(), editor.buffer.as_str()), ("b", "b"));
    press(&mut app, &mut term, &[Key::Backspace, Key::Char('x')]);
    assert!(!path.exists());
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(app.rename, None);
    assert_eq!(NamesFile::load(path).get("b"), Some("x"));
    assert_eq!(ship_name(&app, "b"), "x");
    assert_eq!(term.switches, Vec::<u32>::new());
    assert_eq!(app.flash(NOW), None);
}

#[test]
fn clearing_a_rename_removes_it_from_disk_and_screen() {
    let dir = TempDir::new("app-clear");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = FakeTerminal::default();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('y'), Key::Enter],
    );
    assert_eq!(ship_name(&app, "b"), "by");
    press(&mut app, &mut term, &[Key::Char('r')]);
    press(&mut app, &mut term, &[Key::Backspace, Key::Backspace]);
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(NamesFile::load(path).get("b"), None);
    assert_eq!(ship_name(&app, "b"), "b");
}

#[test]
fn escape_closes_the_editor_and_writes_nothing() {
    let dir = TempDir::new("app-esc");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = FakeTerminal::default();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('z'), Key::Esc],
    );
    assert_eq!(app.rename, None);
    assert!(!path.exists());
    assert_eq!(ship_name(&app, "b"), "b");
    press(&mut app, &mut term, &[Key::Char('j')]);
    assert_eq!(app.selection.get(), Some("a"));
}

#[test]
fn a_failed_save_flashes_and_keeps_the_old_name() {
    let dir = TempDir::new("app-nosave");
    let blocker = dir.write("blocker", "a regular file");
    let mut app = app(&blocker.join("names.json"));
    let mut term = FakeTerminal::default();
    select(&mut app, "b");
    press(
        &mut app,
        &mut term,
        &[Key::Char('r'), Key::Char('x'), Key::Enter],
    );
    assert_eq!(app.rename, None);
    assert_eq!(ship_name(&app, "b"), "b");
    let flash = app.flash(NOW).unwrap_or_default();
    assert!(flash.starts_with("could not save the name: "), "{flash}");
    assert!(!app.quit_requested());
}

#[test]
fn q_and_ctrl_c_quit_outside_the_editor() {
    let dir = TempDir::new("app-quit");
    for key in [Key::Char('q'), Key::CtrlC] {
        let mut app = app(&dir.path().join("names.json"));
        let mut term = FakeTerminal::default();
        assert!(!app.quit_requested());
        press(&mut app, &mut term, &[key]);
        assert!(app.quit_requested(), "{key:?}");
    }
}

#[test]
fn q_is_typed_and_ctrl_c_cancels_while_renaming() {
    let dir = TempDir::new("app-qtype");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('r'), Key::Char('q')]);
    assert_eq!(app.rename.as_ref().map(|r| r.buffer.as_str()), Some("bq"));
    assert!(!app.quit_requested());
    press(&mut app, &mut term, &[Key::CtrlC]);
    assert_eq!(app.rename, None);
    assert!(!app.quit_requested());
}

#[test]
fn focus_answers_are_kept_until_the_next_tick_takes_them() {
    let dir = TempDir::new("app-focus");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    app.handle(&Input::Focused { pids: vec![11, 12] }, &mut term, NOW);
    app.handle(&Input::Focused { pids: vec![13] }, &mut term, NOW);
    app.handle(&Input::FocusLost, &mut term, NOW);
    assert_eq!(app.take_focused(), BTreeSet::from([11, 12, 13]));
    assert_eq!(app.take_focused(), BTreeSet::new());
}

#[test]
fn a_new_app_starts_with_nothing_pending() {
    let dir = TempDir::new("app-new");
    let app = app(&dir.path().join("names.json"));
    assert_eq!(app.started_ms, START);
    assert_eq!(app.selection.get(), None);
    assert_eq!(app.rename, None);
    assert_eq!(app.flash(NOW), None);
    assert_eq!(app.held, Vec::new());
    assert_eq!(app.last_focus_ask_ms, None);
    assert!(app.pending_switch.is_empty());
    assert!(app.focused.is_empty());
    assert_eq!((app.date)(&["+%z"]), None);
}

#[test]
fn a_click_for_a_session_that_ended_flashes_and_switches_nothing() {
    let dir = TempDir::new("app-gone");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    let snap = Snapshot {
        now_ms: NOW,
        sessions: vec![file("a", 11, 1), file("b", 12, 2)],
        alive: BTreeSet::from([11, 12]),
        ..Snapshot::default()
    };
    app.fleet.update(&snap);
    let click = Input::NotificationClicked {
        id: "ccw-100000000-1".to_owned(),
    };
    app.handle(&click, &mut term, NOW);
    assert_eq!(term.switches, Vec::<u32>::new());
    assert!(app.pending_switch.is_empty());
    assert_eq!(app.flash(NOW), Some("session ended"));
}

#[test]
fn a_click_for_a_session_now_in_another_pid_switches_nothing() {
    let dir = TempDir::new("app-reused");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    let snap = Snapshot {
        now_ms: NOW,
        sessions: vec![file("a", 11, 1), file("b", 12, 2), file("c", 14, 3)],
        alive: BTreeSet::from([11, 12, 14]),
        ..Snapshot::default()
    };
    app.fleet.update(&snap);
    let click = Input::NotificationClicked {
        id: "ccw-100000000-1".to_owned(),
    };
    app.handle(&click, &mut term, NOW);
    assert_eq!(term.switches, Vec::<u32>::new());
    assert_eq!(app.flash(NOW), Some("session ended"));
}

#[test]
fn a_focus_answer_marks_the_pids_of_the_check_in_flight_answered() {
    let dir = TempDir::new("app-answer");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = FakeTerminal::default();
    app.asked = VecDeque::from([(vec![11, 13], NOW)]);
    app.handle(&Input::Focused { pids: vec![13] }, &mut term, NOW);
    assert_eq!(app.asked, VecDeque::new());
    assert_eq!(app.answered, BTreeSet::from([11, 13]));
    app.handle(&Input::Focused { pids: vec![12] }, &mut term, NOW);
    assert_eq!(app.answered, BTreeSet::from([11, 13]));
    assert_eq!(app.take_focused(), BTreeSet::from([12, 13]));
}

#[test]
fn enter_on_an_unchanged_rename_cancels_and_pins_nothing() {
    let dir = TempDir::new("app-same");
    let path = dir.path().join("names.json");
    let mut app = app(&path);
    let mut term = FakeTerminal::default();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('r'), Key::Enter]);
    assert_eq!(app.rename, None);
    assert!(!path.exists());
    assert_eq!(app.names.get("b"), None);
    let retyped = [Key::Char('r'), Key::Char('x'), Key::Backspace, Key::Enter];
    press(&mut app, &mut term, &retyped);
    assert_eq!(app.rename, None);
    assert!(!path.exists());
    assert_eq!(app.flash(NOW), None);
}
