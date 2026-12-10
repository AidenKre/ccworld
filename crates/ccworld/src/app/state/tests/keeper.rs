//! Tests for opening the keeper: `L` selects the lighthouse and Enter there starts one attempt,
//! over a fake that records what it was asked and never opens anything.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use ccworld_term::{Frame, Outcome, Reason};

use super::*;
use crate::keeper_launch::Answer;

/// What the fake was asked, and the senders that answer each attempt.
#[derive(Default)]
struct Asked {
    /// (the profile's directory, the time) of each attempt.
    calls: Vec<(PathBuf, u64)>,
    answers: Vec<Sender<Answer>>,
}

/// The app of `app()` with a keeper that only records.
fn recording(dir: &TempDir) -> (App, Rc<RefCell<Asked>>) {
    let asked = Rc::new(RefCell::new(Asked::default()));
    let log = Rc::clone(&asked);
    let app = app(&dir.path().join("names.json")).with_keeper(Box::new(move |profile, now| {
        let (send, answer) = channel();
        let mut log = log.borrow_mut();
        log.calls.push((profile.directory.clone(), now));
        log.answers.push(send);
        answer
    }));
    (app, asked)
}

#[test]
fn shift_l_selects_the_lighthouse_and_starts_nothing_and_enter_after_it_starts_one_attempt() {
    let dir = TempDir::new("app-keeper-key");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('L')]);
    assert!(app.selection.on_lighthouse());
    assert_eq!(asked.borrow().calls.len(), 0, "L only selects");
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(asked.borrow().calls.len(), 1);
    assert_eq!(asked.borrow().calls[0].1, NOW);
    assert!(app.selection.on_lighthouse());
    assert_eq!(term.switches, Vec::<u32>::new());
    press(&mut app, &mut term, &[Key::Char('L')]);
    assert_eq!(app.selection.get(), Some("b"), "L again goes back");
    assert_eq!(asked.borrow().calls.len(), 1, "and starts nothing");
}

#[test]
fn enter_on_a_ship_starts_no_attempt_and_l_is_not_enter() {
    let dir = TempDir::new("app-keeper-ship-enter");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(term.switches, [12]);
    assert_eq!(asked.borrow().calls.len(), 0);
    assert_eq!(app.selection.get(), Some("b"));
}

#[test]
fn selecting_the_lighthouse_opens_nothing_and_enter_there_starts_one_attempt() {
    let dir = TempDir::new("app-keeper-enter");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('L')]);
    assert!(app.selection.on_lighthouse());
    assert_eq!(asked.borrow().calls.len(), 0);
    press(&mut app, &mut term, &[Key::Char('r')]);
    assert_eq!(app.rename, None, "the lighthouse cannot be renamed");
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(asked.borrow().calls.len(), 1);
    assert_eq!(term.switches, Vec::<u32>::new());
    assert!(app.selection.on_lighthouse());
}

#[test]
fn a_press_while_an_attempt_is_under_way_starts_nothing_until_it_is_answered() {
    let dir = TempDir::new("app-keeper-twice");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    press(
        &mut app,
        &mut term,
        &[Key::Char('L'), Key::Enter, Key::Enter],
    );
    assert_eq!(asked.borrow().calls.len(), 1);
    app.poll_keeper(NOW);
    assert_eq!(app.flash(NOW), None, "nothing is said before the answer");
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(asked.borrow().calls.len(), 1);
    asked.borrow().answers[0].send(Ok(Outcome::Opened)).unwrap();
    app.poll_keeper(NOW);
    assert_eq!(app.flash(NOW), Some("keeper opened"));
    assert_eq!(app.flash(NOW + FLASH_MS), None);
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(asked.borrow().calls.len(), 2);
}

#[test]
fn each_answer_has_its_line() {
    assert_eq!(keeper_line(&Ok(Outcome::Opened)), "keeper opened");
    assert_eq!(keeper_line(&Ok(Outcome::Focused)), "keeper focused");
    let reasons = [
        Reason::Unsupported,
        Reason::RemoteOff("no socket".to_owned()),
        Reason::Elsewhere,
        Reason::Unrecorded,
        Reason::Failed("the launch failed".to_owned()),
        Reason::Refused("claude was not found on PATH".to_owned()),
    ];
    for why in reasons {
        let want = format!("keeper not opened: {why}");
        assert_eq!(keeper_line(&Err(why)), want);
    }
    assert_eq!(
        keeper_line(&Err(Reason::Elsewhere)),
        "keeper not opened: it is already running in a window that cannot be reached from here"
    );
    assert_eq!(
        keeper_line(&Err(Reason::Unrecorded)),
        "keeper not opened: a marked window that is not the one on record is still open: \
         close it first"
    );
    let refused = Reason::Refused("claude was not found on PATH".to_owned());
    assert_eq!(
        keeper_line(&Err(refused)),
        "keeper not opened: claude was not found on PATH"
    );
}

#[test]
fn an_attempt_that_ends_without_an_answer_is_reported_and_can_be_made_again() {
    let dir = TempDir::new("app-keeper-lost");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    press(&mut app, &mut term, &[Key::Char('L'), Key::Enter]);
    asked.borrow_mut().answers.clear();
    app.poll_keeper(NOW);
    assert_eq!(
        app.flash(NOW),
        Some("keeper not opened: the attempt failed")
    );
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(asked.borrow().calls.len(), 2);
}

#[test]
fn an_app_given_no_way_to_open_the_keeper_says_so() {
    let dir = TempDir::new("app-keeper-none");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = term();
    press(&mut app, &mut term, &[Key::Char('L'), Key::Enter]);
    app.poll_keeper(NOW);
    let want = format!("keeper not opened: {}", Reason::Unsupported);
    assert_eq!(app.flash(NOW), Some(want.as_str()));
}

#[test]
fn an_edit_of_the_settings_file_counts_for_the_very_next_attempt() {
    let dir = TempDir::new("app-keeper-edit");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    dir.write("settings.json", r#"{"keeper":{"dir":"/srv/agent"}}"#);
    press(&mut app, &mut term, &[Key::Char('L'), Key::Enter]);
    assert_eq!(asked.borrow().calls[0].0, PathBuf::from("/srv/agent"));
}

#[test]
fn the_other_keys_open_no_keeper_and_neither_does_a_dialog_or_a_small_window() {
    let dir = TempDir::new("app-keeper-others");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    select(&mut app, "b");
    let walking = [
        Key::Char('h'),
        Key::Char('j'),
        Key::Char('k'),
        Key::Char('l'),
        Key::Left,
        Key::Down,
        Key::Up,
        Key::Right,
        Key::Tab,
        Key::BackTab,
        Key::Char(' '),
        Key::Char('o'),
    ];
    press(&mut app, &mut term, &walking);
    assert!(!app.selection.on_lighthouse(), "no other key selects it");
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Enter]);
    assert_eq!(term.switches, [12], "Enter on a ship still switches");
    press(&mut app, &mut term, &[Key::Char('r'), Key::Char('L')]);
    assert_eq!(app.rename.as_ref().map(|r| r.buffer.as_str()), Some("bL"));
    press(
        &mut app,
        &mut term,
        &[Key::Esc, Key::Char('s'), Key::Char('L')],
    );
    assert!(app.settings_open());
    press(&mut app, &mut term, &[Key::Esc]);
    term.size = (135, 39);
    press(&mut app, &mut term, &[Key::Char('L'), Key::Enter]);
    assert_eq!(asked.borrow().calls.len(), 0);
    assert!(
        !app.selection.on_lighthouse(),
        "a small window drops the keys"
    );
    term.size = (136, 40);
    press(&mut app, &mut term, &[Key::Char('q')]);
    assert!(app.quit_requested());
}

/// The frame of `app`'s composer at `t_ms`.
fn frame_at(app: &mut App, t_ms: u64) -> Frame {
    let view = app.fleet.view(NOW);
    let input = ComposeInput {
        view: &view,
        selected: None,
        rename: None,
        notices: &[],
        now_ms: NOW,
        offset_at: &|_| 0,
        t_ms,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
    };
    app.composer.compose(&input, 136, 40)
}

#[test]
fn a_press_rings_the_lamp_from_the_time_on_the_animation_clock() {
    let dir = TempDir::new("app-keeper-ring");
    let (mut app, _asked) = recording(&dir);
    let mut term = term();
    app.anim_ms = 6_000;
    let calm = frame_at(&mut app, 6_200);
    press(&mut app, &mut term, &[Key::Char('L'), Key::Enter]);
    assert_ne!(frame_at(&mut app, 6_200), calm);
}

#[test]
fn finishing_waits_for_the_attempt_under_way() {
    let dir = TempDir::new("app-keeper-finish");
    let done = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&done);
    let mut app = app(&dir.path().join("names.json")).with_keeper(Box::new(move |_, _| {
        let (send, answer) = channel();
        let flag = Arc::clone(&flag);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            flag.store(true, Ordering::SeqCst);
            send.send(Ok(Outcome::Opened)).ok();
        });
        answer
    }));
    app.finish_keeper();
    assert!(!done.load(Ordering::SeqCst), "nothing to wait for");
    press(&mut app, &mut term(), &[Key::Char('L'), Key::Enter]);
    app.finish_keeper();
    assert!(done.load(Ordering::SeqCst));
}

#[test]
fn o_does_nothing_and_a_walk_key_leaves_the_lighthouse_for_the_ship_that_was_selected() {
    let dir = TempDir::new("app-keeper-back");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    select(&mut app, "b");
    press(&mut app, &mut term, &[Key::Char('o'), Key::Char('o')]);
    assert_eq!(app.selection.get(), Some("b"));
    assert!(!app.selection.on_lighthouse());
    assert_eq!(app.flash(NOW), None, "o says nothing");
    assert!(!app.settings_open() && !app.usage_open() && app.rename.is_none());
    press(&mut app, &mut term, &[Key::Char('L'), Key::Char('o')]);
    assert!(app.selection.on_lighthouse(), "o does not leave it either");
    assert_eq!(app.flash(NOW), None, "o on the lighthouse says nothing");
    assert_eq!(
        asked.borrow().calls.len(),
        0,
        "o on the lighthouse opens nothing"
    );
    press(&mut app, &mut term, &[Key::Char('l')]);
    assert!(!app.selection.on_lighthouse());
    assert_eq!(app.selection.get(), Some("b"));
    // `b` lies in the last row, so the row below it is the first, where `c` is nearer `b`'s
    // column than `a`: the first `j` only goes back to `b`.
    press(&mut app, &mut term, &[Key::Char('L'), Key::Char('j')]);
    assert!(!app.selection.on_lighthouse());
    assert_eq!(app.selection.get(), Some("b"));
    press(&mut app, &mut term, &[Key::Char('j')]);
    assert_eq!(app.selection.get(), Some("c"));
    assert_eq!(asked.borrow().calls.len(), 0);
}

#[test]
fn an_attempt_lost_without_an_answer_is_written_at_warn() {
    let dir = TempDir::new("app-keeper-lost-log");
    let (mut app, asked) = recording(&dir);
    let mut term = term();
    press(&mut app, &mut term, &[Key::Char('L'), Key::Enter]);
    asked.borrow_mut().answers.clear();
    let got = crate::debug::capture::capture(crate::debug::Level::Warn, || {
        app.poll_keeper(NOW);
    });
    let lines = got.find("keeper", "answer", r#""outcome":"lost""#);
    assert!(
        lines[0].contains(r#""level":"warn""#)
            && lines[0].ends_with(r#""fields":{"outcome":"lost"}}"#),
        "{lines:?}"
    );
}
