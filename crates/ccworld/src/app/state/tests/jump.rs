//! Tests for `n`: to the next one that needs the person and into its window at once.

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

/// `ev` for session `id` in a later poll.
fn then(app: &mut App, ids_events: &[(&str, u64, &str)]) {
    let files = [file("api", 21, 1), file("web", 22, 2), file("db", 23, 3)];
    app.fleet.update(&Snapshot {
        now_ms: START + 50,
        sessions: files.to_vec(),
        events: ids_events
            .iter()
            .map(|(id, at, event)| ev(id, START + at, event))
            .collect(),
        ..Snapshot::default()
    });
}

const N: [Key; 1] = [Key::Char('n')];

#[test]
fn n_goes_to_the_head_of_the_queue_first_and_then_round_it() {
    let dir = TempDir::new("app-jump");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web"]);
    let mut term = term();
    for (pid, id) in [(21, "api"), (22, "web"), (21, "api")] {
        press(&mut app, &mut term, &N);
        assert_eq!(app.selection.get(), Some(id));
        assert_eq!(term.switches.last(), Some(&pid));
    }
    assert_eq!(term.switches.len(), 3);
    assert_eq!(app.flash(NOW), None);
}

#[test]
fn every_press_goes_to_the_only_one_waiting() {
    let dir = TempDir::new("app-jump-one");
    let mut app = waiting(&dir.path().join("names.json"), &["web"]);
    let mut term = term();
    press(&mut app, &mut term, &[Key::Char('n'), Key::Char('n')]);
    assert_eq!(term.switches, [22, 22]);
}

#[test]
fn a_session_that_waits_anew_counts_as_not_gone_to() {
    let dir = TempDir::new("app-jump-anew");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web"]);
    let mut term = term();
    press(&mut app, &mut term, &N);
    then(
        &mut app,
        &[
            ("api", 20, "UserPromptSubmit"),
            ("api", 30, "PermissionRequest"),
        ],
    );
    // It is still selected, and though web has now waited longer, this wait is new.
    press(&mut app, &mut term, &N);
    assert_eq!(term.switches, [21, 21]);
}

#[test]
fn n_goes_to_a_waiting_ship_selected_by_hand_and_enter_counts_as_gone() {
    let dir = TempDir::new("app-jump-hand");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web", "db"]);
    let mut term = term();
    press(&mut app, &mut term, &[Key::Tab, Key::Char('n')]);
    assert_eq!(term.switches, [22], "not the head");
    press(&mut app, &mut term, &[Key::BackTab, Key::Enter]);
    assert_eq!(term.switches, [22, 21]);
    // Enter went to api, so `n` goes on.
    press(&mut app, &mut term, &N);
    assert_eq!(term.switches, [22, 21, 22]);
}

#[test]
fn a_ship_gone_to_before_the_last_one_still_counts_as_gone_to() {
    let dir = TempDir::new("app-jump-earlier");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web"]);
    let mut term = term();
    // To api, to web, and back to api by hand: `n` goes on to web.
    press(
        &mut app,
        &mut term,
        &[Key::Char('n'), Key::Char('n'), Key::Tab, Key::Char('n')],
    );
    assert_eq!(term.switches, [21, 22, 22]);
}

#[test]
fn n_and_enter_drop_the_waits_that_have_ended() {
    let dir = TempDir::new("app-jump-bounded");
    let mut app = waiting(&dir.path().join("names.json"), &["api", "web", "db"]);
    let mut term = term();
    let kept = |app: &App| app.gone_to.keys().cloned().collect::<Vec<_>>();
    press(&mut app, &mut term, &[Key::Char('n'), Key::Char('n')]);
    assert_eq!(kept(&app), ["api", "web"]);
    // api is answered: the next `n` forgets it as it goes on to db.
    then(&mut app, &[("api", 20, "UserPromptSubmit")]);
    press(&mut app, &mut term, &N);
    assert_eq!(kept(&app), ["db", "web"]);
    // web waits anew and db not at all: Enter on the working db forgets both.
    then(
        &mut app,
        &[
            ("web", 30, "UserPromptSubmit"),
            ("web", 40, "PermissionRequest"),
            ("db", 41, "UserPromptSubmit"),
        ],
    );
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(kept(&app), Vec::<String>::new());
}

#[test]
fn the_lighthouse_is_gone_to_by_the_same_rule() {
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
    // The lighthouse, selected by hand, is gone to first.
    press(&mut app, &mut term, &[Key::Char('L'), Key::Char('n')]);
    assert!(app.selection.on_lighthouse());
    assert_eq!((calls.get(), term.switches.len()), (1, 0));
    // Then it counts as gone to, so `n` goes on to the ship, and from there back round.
    press(&mut app, &mut term, &N);
    assert_eq!(term.switches, [21]);
    app.poll_keeper(NOW);
    press(&mut app, &mut term, &N);
    assert!(app.selection.on_lighthouse());
    assert_eq!((calls.get(), term.switches.len()), (2, 1));
}

#[test]
fn a_switch_n_asked_for_counts_as_a_visit() {
    let dir = TempDir::new("app-jump-visit");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &N);
    let ok = Input::Switched {
        pid: 12,
        result: Ok(()),
    };
    app.handle(&ok, &mut term, NOW + 5);
    assert_eq!(
        activity(&app, "b"),
        Activity::Anchored { since_ms: NOW + 5 }
    );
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
