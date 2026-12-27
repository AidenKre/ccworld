//! Tests that nothing is drawn while the picture is out of sight, that the rest of a tick goes
//! on, and that the picture is back at once.

use super::*;
use crate::profile::Counters;
use std::sync::Arc;

mod stalled;

const ID: &str = "hdnw4q7x-0000-4000-8000-000000000001";

#[test]
fn a_hidden_tab_draws_nothing_until_focus_returns_and_then_at_once() {
    let r = rig("run-hidden");
    r.hooks();
    r.session(61, ID);
    let counters = Arc::new(Counters::new());
    let mut app = r.app().with_profile(Arc::clone(&counters));
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    app.handle(&Input::FocusLost, &mut term, START);
    // Unfocused but not known to be hidden: still drawing, and asking.
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert_eq!((term.fake.frames.len(), term.fake.visibility_asks), (2, 1));
    assert_eq!(app.composer.underway(), 1, "the ship is sailing in");

    app.handle(&Input::Visibility { hidden: true }, &mut term, START + 250);
    r.ev(ID, START + 300, "PermissionRequest");
    counters.take();
    for k in 2..16 {
        app.tick(&mut src, &mut term, START + k * 200).unwrap();
    }
    assert_eq!(term.fake.frames.len(), 2, "paused");
    assert_eq!(term.fake.notes.len(), 1, "notices still go out");
    let titles = &term.fake.titles;
    assert_eq!(
        titles.len(),
        2,
        "the title follows while hidden: {titles:?}"
    );
    assert_eq!(titles[0], "ccworld");
    assert!(titles[1].starts_with("1 needs you: "), "{titles:?}");
    let got = counters.take();
    assert_eq!((got.frames, got.bytes), (0, 0));
    assert_eq!(got.hidden_ticks, 14, "every paused tick, and no other");
    assert_eq!((got.context.ships, got.context.waiting), (1, 1));

    app.handle(&Input::FocusGained, &mut term, START + 3_100);
    app.tick(&mut src, &mut term, START + 3_100).unwrap();
    assert_eq!(term.fake.frames.len(), 3);
    assert_eq!(app.composer.underway(), 0, "placed, not sailing");
    let drawn = counters.take();
    assert_eq!((drawn.frames, drawn.hidden_ticks), (1, 0));
}

#[test]
fn a_hidden_tab_neither_draws_nor_steps_the_keepers_owls() {
    let r = rig("run-hidden-owls");
    r.hooks();
    r.session(63, ID);
    r.ev(ID, START, "UserPromptSubmit");
    for agent in ["one", "two", "three"] {
        r.event(&EventLine {
            ts_ms: START,
            event: "SubagentStart".into(),
            session_id: ID.to_owned(),
            agent_id: Some(agent.to_owned()),
            ..EventLine::default()
        });
    }
    let named = r.dir.write("keeper-id", ID);
    let (mut app, mut src) = (r.app(), r.sources());
    app.prefs.keeper.session_file = Some(named);
    let mut term = FakeTerminal {
        size: (136, 40),
        cell: Some((8, 16)),
        ..FakeTerminal::default()
    };
    // An owl's placements have the key no ship or dory has; pieces of one are six apart.
    let owls = |term: &FakeTerminal| {
        let sprites = term.sprites.last().unwrap().iter();
        let slots: BTreeSet<u32> = sprites
            .filter(|s| s.key.0 == u64::MAX)
            .map(|s| s.key.1 % 6)
            .collect();
        slots.len()
    };
    for k in 0..150 {
        app.tick(&mut src, &mut term, START + k * 200).unwrap();
    }
    assert_eq!(owls(&term), 3);

    app.handle(&Input::FocusLost, &mut term, START + 30_000);
    let hidden = Input::Visibility { hidden: true };
    app.handle(&hidden, &mut term, START + 30_000);
    let (given, stepped) = (term.sprites.len(), app.composer.owls_tick());
    for k in 150..300 {
        // A "hidden" holds for five seconds unless the terminal says it again.
        app.handle(&hidden, &mut term, START + k * 200);
        app.tick(&mut src, &mut term, START + k * 200).unwrap();
    }
    assert_eq!(term.sprites.len(), given, "no pictures while hidden");
    assert_eq!(app.composer.owls_tick(), stepped, "and no step");

    app.handle(&Input::FocusGained, &mut term, START + 60_000);
    app.tick(&mut src, &mut term, START + 60_000).unwrap();
    assert_eq!(owls(&term), 3);
    assert_eq!(app.composer.owls_tick(), stepped.map(|t| t + 151));
}

#[test]
fn the_loop_draws_in_the_same_turn_as_the_answer_that_ends_a_pause() {
    for back in [Input::FocusGained, Input::Visibility { hidden: false }] {
        let r = rig("run-hidden-loop");
        r.session(62, ID);
        let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
        // The first poll returns at once; each later batch arrives half way through its wait.
        term.fake.inputs.extend([
            vec![],
            vec![Input::FocusLost],
            vec![Input::Visibility { hidden: true }],
            vec![],
            vec![back.clone()],
        ]);
        r.run(&mut app, &mut src, &mut term, 3).unwrap();
        // The second tick, at 200, is paused. The answer arrives at 300 and is drawn then,
        // not at the tick due at 400.
        let at: Vec<u64> = term.presented_at.iter().map(|t| t - START).collect();
        assert_eq!(at, [0, 300], "{back:?}");
        // Well inside the shortest voyage, so only placing it can have ended the sail in.
        assert_eq!(app.composer.underway(), 0, "{back:?}");
    }
}
