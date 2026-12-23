//! Tests for what the app asks of the terminal's pictures: dories for subagents, none without a
//! cell size, and none under a box.

use super::*;
use ccworld_term::Sprite;

const SIZE: (u16, u16) = (136, 40);
const CELL: (u16, u16) = (8, 16);

/// Three sessions at work, each with two subagents out.
fn crewed(r: &Rig) -> (App, Sources) {
    for (pid, id) in [(11, "a"), (12, "b"), (13, "c")] {
        r.session(pid, id);
        r.ev(id, START, "UserPromptSubmit");
        for agent in ["one", "two"] {
            r.event(&EventLine {
                ts_ms: START,
                event: "SubagentStart".to_owned(),
                session_id: id.to_owned(),
                agent_id: Some(agent.to_owned()),
                ..EventLine::default()
            });
        }
    }
    r.hooks();
    (r.app(), r.sources())
}

/// Ticks `app` for 15 seconds, long enough for the ships to arrive and the dories to row out.
fn settle(app: &mut App, src: &mut Sources, term: &mut FakeTerminal) -> Vec<Sprite> {
    for tick in 0..75 {
        app.tick(src, term, START + tick * TICK_MS).unwrap();
    }
    term.sprites.last().unwrap().clone()
}

fn terminal(cell: Option<(u16, u16)>) -> FakeTerminal {
    FakeTerminal {
        size: SIZE,
        cell,
        ..FakeTerminal::default()
    }
}

#[test]
fn a_terminal_without_a_cell_size_is_given_no_pictures() {
    let r = rig("sprites-none");
    let (mut app, mut src) = crewed(&r);
    let mut term = terminal(None);
    assert_eq!(settle(&mut app, &mut src, &mut term), []);
    assert!(term.sprites.iter().all(Vec::is_empty));
}

#[test]
fn the_dories_are_given_at_the_cells_size_and_hidden_by_a_box_over_them() {
    let r = rig("sprites-some");
    let (mut app, mut src) = crewed(&r);
    let mut term = terminal(Some(CELL));
    let open = settle(&mut app, &mut src, &mut term);
    assert_ne!(open, [], "no dory");
    assert!(open.iter().all(|s| s.picture.width == 40));
    // The token table covers nearly the whole window, the settings screen its middle.
    for key in ['u', 's'] {
        let at = START + 76 * TICK_MS;
        app.handle(&Input::Key(Key::Char(key)), &mut term, at);
        app.tick(&mut src, &mut term, at).unwrap();
        let shown = term.sprites.last().unwrap().clone();
        let frame = term.frames.last().unwrap();
        let corner = |want: char| {
            let found = (0..frame.rows())
                .flat_map(|row| (0..frame.cols()).map(move |col| (col, row)))
                .find(|&(col, row)| {
                    matches!(frame.get(col, row), Some(ccworld_term::Cell::Glyph { ch, .. }) if ch == want)
                });
            let (col, row) = found.expect("no box");
            (
                i32::from(col) * i32::from(CELL.0),
                i32::from(row) * i32::from(CELL.1),
            )
        };
        let ((left, top), (right, bottom)) = (corner('┌'), corner('┘'));
        for s in &shown {
            let (w, h) = (i32::from(s.picture.width), i32::from(s.picture.height));
            let apart = s.x + w <= left
                || s.x >= right + i32::from(CELL.0)
                || s.y + h <= top
                || s.y >= bottom + i32::from(CELL.1);
            assert!(apart, "{key}: a dory lies on the box at {} {}", s.x, s.y);
        }
        assert!(shown.len() < open.len(), "{key}: no dory was under the box");
        app.handle(&Input::Key(Key::Esc), &mut term, at);
        app.tick(&mut src, &mut term, at + TICK_MS).unwrap();
        assert_ne!(*term.sprites.last().unwrap(), []);
    }
}
