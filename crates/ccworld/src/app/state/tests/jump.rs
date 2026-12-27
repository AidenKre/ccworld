//! Tests for `n`: to the next one that needs the person, highlighting it and switching to no
//! window.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::channel;

use super::*;

/// An app whose ships `ids` each wait for a permission, in that order, with the default
/// selection a tick would have made.
fn waiting(names: &Path, ids: &[&str]) -> App {
    let mut app = app(names);
    app.fleet = Fleet::new(BTreeMap::new(), START);
    let files = [file("api", 21, 1), file("web", 22, 2), file("db", 23, 3)];
    let asks = ids.iter().zip(1..);
    app.fleet.update(&Snapshot {
        now_ms: START + 9,
        sessions: files.to_vec(),
        events: asks
            .map(|(id, at)| ev(id, START + at, "PermissionRequest"))
            .collect(),
        ..Snapshot::default()
    });
    let view = app.fleet.view(NOW);
    app.selection.ensure(&view);
    app
}

const N: [Key; 1] = [Key::Char('n')];

/// Presses `n` once for each of `ids` and expects that one highlighted after it, with no
/// window switched to and nothing said.
fn walks(app: &mut App, ids: &[&str]) {
    let mut term = term();
    for id in ids {
        press(app, &mut term, &N);
        assert_eq!(app.selection.get(), Some(*id));
    }
    assert_eq!(term.switches, Vec::<u32>::new());
    assert!(app.pending_switch.is_empty());
    assert_eq!(app.flash(NOW), None);
}

#[test]
fn each_press_of_n_highlights_the_next_one_waiting_and_comes_round() {
    let dir = TempDir::new("app-jump");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web", "db"]);
    // The head of the queue is highlighted already, as a tick leaves it.
    assert_eq!(app.selection.get(), Some("api"));
    walks(&mut app, &["web", "db", "api", "web"]);
}

#[test]
fn n_from_a_ship_that_does_not_wait_highlights_the_head_of_the_queue() {
    let dir = TempDir::new("app-jump-head");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web", "db"]);
    // The selected one is answered, so it keeps the highlight and waits no more.
    app.fleet.update(&Snapshot {
        now_ms: START + 50,
        sessions: vec![file("api", 21, 1), file("web", 22, 2), file("db", 23, 3)],
        events: vec![ev("api", START + 20, "UserPromptSubmit")],
        ..Snapshot::default()
    });
    assert_eq!(app.selection.get(), Some("api"));
    walks(&mut app, &["web", "db", "web"]);
}

#[test]
fn n_stays_on_the_only_one_waiting() {
    let dir = TempDir::new("app-jump-one");
    let mut app = waiting(&dir.path().join("names.json"), &["web"]);
    walks(&mut app, &["web", "web"]);
}

#[test]
fn enter_after_n_switches_to_the_highlighted_one() {
    let dir = TempDir::new("app-jump-enter");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web"]);
    let mut term = term();
    press(&mut app, &mut term, &N);
    assert_eq!(term.switches, Vec::<u32>::new());
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(term.switches, [22]);
}

#[test]
fn highlighting_a_finished_session_is_not_a_visit() {
    let dir = TempDir::new("app-jump-visit");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    // c is blocked and b done, so the second press highlights b.
    select(&mut app, "a");
    press(&mut app, &mut term, &[Key::Char('n'), Key::Char('n')]);
    assert_eq!(app.selection.get(), Some("b"));
    let ok = Input::Switched {
        pid: 12,
        result: Ok(()),
    };
    app.handle(&ok, &mut term, NOW + 5);
    let done = Activity::Done {
        since_ms: START + 1,
    };
    assert_eq!(activity(&app, "b"), done);
}

#[test]
fn the_lighthouse_is_highlighted_in_its_turn_and_only_enter_opens_the_keeper() {
    let dir = TempDir::new("app-jump-keeper");
    let calls = Rc::new(Cell::new(0));
    let count = Rc::clone(&calls);
    let mut app = app(&dir.path().join("names.json")).with_keeper(Box::new(move |_, _| {
        count.set(count.get() + 1);
        channel().1
    }));
    app.fleet = Fleet::new(BTreeMap::new(), START);
    app.fleet.update(&Snapshot {
        now_ms: START + 9,
        sessions: vec![file("api", 21, 1), file("db", 23, 3)],
        events: vec![
            ev("db", START + 1, "PermissionRequest"),
            ev("api", START + 2, "PermissionRequest"),
        ],
        keeper: Some(23),
        ..Snapshot::default()
    });
    let view = app.fleet.view(NOW);
    app.selection.ensure(&view);
    let mut term = term();
    for lighthouse in [true, false, true] {
        press(&mut app, &mut term, &N);
        assert_eq!(app.selection.on_lighthouse(), lighthouse);
    }
    assert_eq!((calls.get(), term.switches.len()), (0, 0));
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!((calls.get(), term.switches.len()), (1, 0));
}

#[test]
fn n_with_none_waiting_says_so_and_switches_nothing() {
    let dir = TempDir::new("app-jump-none");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    app.fleet = Fleet::new(BTreeMap::new(), START);
    app.fleet.update(&Snapshot {
        now_ms: START + 3,
        sessions: vec![file("a", 11, 1)],
        ..Snapshot::default()
    });
    press(&mut app, &mut term, &[Key::Char('n')]);
    assert_eq!(app.flash(NOW), Some("no session needs you"));
    assert_eq!(term.switches, Vec::<u32>::new());
}

#[test]
fn n_is_text_in_the_rename_editor_and_does_not_reach_the_map_under_a_box() {
    let dir = TempDir::new("app-jump-boxes");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    select(&mut app, "a");
    press(&mut app, &mut term, &[Key::Char('r'), Key::Char('n')]);
    assert_eq!(app.rename.as_ref().map(|r| r.buffer.as_str()), Some("an"));
    press(&mut app, &mut term, &[Key::Esc]);
    for open in ['s', 'u', 'w'] {
        press(
            &mut app,
            &mut term,
            &[Key::Char(open), Key::Char('n'), Key::Esc],
        );
        assert_eq!(app.selection.get(), Some("a"), "{open}");
    }
    assert_eq!(term.switches, Vec::<u32>::new());
    assert_eq!(app.flash(NOW), None);
}

#[test]
fn the_question_mark_opens_the_legend_which_takes_the_keys_until_closed() {
    let dir = TempDir::new("app-legend");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    press(
        &mut app,
        &mut term,
        &[Key::Char('?'), Key::Char('n'), Key::Char('s')],
    );
    assert!(app.legend.is_some() && !app.settings_open());
    assert_eq!(term.switches, Vec::<u32>::new());
    press(&mut app, &mut term, &[Key::Char('q')]);
    assert!(app.legend.is_none() && !app.quit);
}
