//! The porthole on the keeper: `p` on the lighthouse looks into its session, launched by
//! ccworld or adopted, and does no more than say so while none runs.

use super::*;

/// The keeper's pid, that of no ship.
const KEEPER: u32 = 23;

/// A snapshot in which session `id` of pid [`KEEPER`] is the keeper's.
fn snapshot(id: &str, adopted: bool, at_ms: u64) -> Snapshot {
    Snapshot {
        now_ms: at_ms,
        sessions: vec![file("a", 11, 1), file(id, KEEPER, 4)],
        keeper: Some(KEEPER),
        adopted,
        ..Snapshot::default()
    }
}

/// An app with the lighthouse selected over a live keeper `id`.
fn at_the_lighthouse(adopted: bool) -> (App, FakeTerminal, TempDir) {
    let dir = TempDir::new("porthole-keeper");
    let mut app = app(&dir.path().join("names.json"));
    app.fleet.update(&snapshot("k", adopted, START + 4));
    let mut term = reaching();
    press(&mut app, &mut term, &[Key::Char('L')]);
    assert!(app.selection.on_lighthouse());
    (app, term, dir)
}

#[test]
fn p_on_the_lighthouse_looks_into_the_keeper_launched_or_adopted() {
    for adopted in [false, true] {
        let (mut app, mut term, _dir) = at_the_lighthouse(adopted);
        press(&mut app, &mut term, &[Key::Char('p')]);
        assert!(app.porthole_open(), "adopted {adopted}");
        assert_eq!(term.screen_asks, [KEEPER]);
        let result = Ok(screen_of("Run it? [y/n]\r\n", 7));
        app.handle(
            &Input::Screen {
                pid: KEEPER,
                result,
            },
            &mut term,
            NOW,
        );
        let shown = drawn(&mut app);
        assert!(shown.contains(" keeper · "), "{shown}");
        assert!(shown.contains("Run it? [y/n]"), "{shown}");
        press(&mut app, &mut term, &[Key::Char('i'), Key::Char('y')]);
        assert!(app.porthole_typing());
        assert_eq!(term.typed, [(KEEPER, 7, Typed::Key(Key::Char('y')))]);
    }
}

#[test]
fn p_on_the_lighthouse_with_no_keeper_only_says_so() {
    let dir = TempDir::new("porthole-no-keeper");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = reaching();
    select(&mut app, "c");
    press(&mut app, &mut term, &[Key::Char('L'), Key::Char('p')]);
    assert!(!app.porthole_open());
    assert_eq!(term.screen_asks, Vec::<u32>::new());
    assert_eq!(term.switches, Vec::<u32>::new());
    assert_eq!(
        app.flash(NOW),
        Some("the keeper is not running · Enter starts it")
    );
}

#[test]
fn the_keepers_porthole_follows_a_new_session_id_and_tells_of_its_end() {
    for adopted in [false, true] {
        let (mut app, mut term, _dir) = at_the_lighthouse(adopted);
        press(&mut app, &mut term, &[Key::Char('p')]);
        app.fleet
            .update(&snapshot("after-clear", adopted, START + 5));
        for (from, to) in app.fleet.take_restarted() {
            app.porthole_follow(&from, &to);
        }
        app.poll_porthole(&mut term, NOW);
        assert!(!drawn(&mut app).contains("this session has ended"));
        app.fleet.update(&Snapshot {
            now_ms: START + 6,
            sessions: vec![file("a", 11, 1)],
            ..Snapshot::default()
        });
        app.poll_porthole(&mut term, NOW);
        assert!(drawn(&mut app).contains("this session has ended"));
    }
}

#[test]
fn enter_in_the_keepers_porthole_opens_the_keeper_as_on_the_lighthouse() {
    for adopted in [false, true] {
        let (mut app, mut term, _dir) = at_the_lighthouse(adopted);
        press(&mut app, &mut term, &[Key::Char('p'), Key::Enter]);
        assert!(!app.porthole_open(), "adopted {adopted}");
        assert!(app.keeper_wait.is_some());
        // The keeper is not switched to as a ship is.
        assert_eq!(term.switches, Vec::<u32>::new());
    }
}

#[test]
fn enter_on_a_keeper_that_has_gone_starts_none() {
    let (mut app, mut term, _dir) = at_the_lighthouse(false);
    press(&mut app, &mut term, &[Key::Char('p')]);
    app.fleet.update(&Snapshot {
        now_ms: START + 6,
        sessions: vec![file("a", 11, 1)],
        ..Snapshot::default()
    });
    press(&mut app, &mut term, &[Key::Enter]);
    assert!(app.porthole_open() && app.keeper_wait.is_none());
}
