//! Tests for the poll a key makes ahead of its tick while the rename editor is open.

use super::*;

/// Two live sessions, a tick taken, and the editor open on the selected one; returns the pid of
/// the other session.
fn editing(r: &Rig, app: &mut App, src: &mut Sources, term: &mut Term) -> u32 {
    r.session(11, "a");
    r.session(12, "b");
    app.tick(src, term, START).unwrap();
    app.handle(&Input::Key(Key::Char('r')), term, START);
    let id = app.rename.as_ref().expect("the editor opened").id.clone();
    if app.fleet.pid_of(&id) == Some(11) {
        12
    } else {
        11
    }
}

fn end_session(r: &Rig, pid: u32) {
    fs::remove_file(r.paths.sessions_dir().join(format!("{pid}.json"))).unwrap();
}

#[test]
fn a_key_in_the_editor_polls_first_so_an_ended_session_closes_it_and_the_tick_reuses_the_poll() {
    let r = rig("run-polled");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let other = editing(&r, &mut app, &mut src, &mut term);
    let mine = app.rename.as_ref().unwrap().id.clone();
    let mine_pid = app.fleet.pid_of(&mine).unwrap();
    end_session(&r, mine_pid);
    let at = START + 1_000;
    app.handle_polled(&Input::Key(Key::Enter), &mut src, &mut term, at);
    assert!(app.rename.is_none());
    assert!(app.polled.is_some());
    assert_eq!(app.names.get(&mine), None);
    // The tick takes the poll it was handed: it does not poll again, so a second ending is
    // not seen until the files are next read.
    end_session(&r, other);
    app.tick(&mut src, &mut term, at).unwrap();
    assert!(app.polled.is_none());
    assert_eq!(app.sizes().0, 1);
    app.tick(&mut src, &mut term, at + 1_000).unwrap();
    assert_eq!(app.sizes().0, 0);
}

#[test]
fn a_second_key_in_the_same_tick_does_not_poll_again() {
    let r = rig("run-polled-once");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let other = editing(&r, &mut app, &mut src, &mut term);
    let at = START + 1_000;
    app.handle_polled(&Input::Key(Key::Char('x')), &mut src, &mut term, at);
    assert!(app.rename.is_some());
    end_session(&r, other);
    app.handle_polled(&Input::Key(Key::Char('y')), &mut src, &mut term, at + 1_000);
    assert_eq!(app.sizes().0, 2);
}

#[test]
fn only_a_key_for_an_open_editor_polls() {
    let r = rig("run-polled-keys");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let other = editing(&r, &mut app, &mut src, &mut term);
    end_session(&r, other);
    let at = START + 1_000;
    app.handle_polled(&Input::Focused { pids: vec![] }, &mut src, &mut term, at);
    assert!(app.polled.is_none());
    assert_eq!(app.sizes().0, 2);
    app.handle(&Input::Key(Key::Esc), &mut term, at);
    assert!(app.rename.is_none());
    app.handle_polled(&Input::Key(Key::Char('j')), &mut src, &mut term, at);
    assert!(app.polled.is_none());
    assert_eq!(app.sizes().0, 2);
}

/// The notifications sent after one read holding a key for the open editor and the answer that
/// window 11 is focused, in the order `key_first` says, with a notice for window 11 held and
/// its check asked.
fn notes_after(name: &str, key_first: bool) -> Vec<Notification> {
    let r = rig(name);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    editing(&r, &mut app, &mut src, &mut term);
    app.held = vec![held(Some(11), 1, START)];
    app.asked.push_back((vec![11], START));
    let at = START + 200;
    let key = Input::Key(Key::Char('x'));
    let answer = Input::Focused { pids: vec![11] };
    let order = if key_first {
        [key, answer]
    } else {
        [answer, key]
    };
    for input in &order {
        app.handle_polled(input, &mut src, &mut term, at);
    }
    app.tick(&mut src, &mut term, at).unwrap();
    term.fake.notes
}

/// R50: a notice for a focused window is dropped, whichever of the key and the focus answer
/// comes first in the read.
#[test]
fn a_focus_answer_after_a_key_in_the_editor_still_drops_the_held_notice() {
    assert_eq!(notes_after("run-polled-focus-a", true), []);
}

#[test]
fn a_focus_answer_before_a_key_in_the_editor_drops_the_held_notice() {
    assert_eq!(notes_after("run-polled-focus-b", false), []);
}
