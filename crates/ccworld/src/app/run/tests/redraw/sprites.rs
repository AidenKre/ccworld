//! Tests for what the app asks of the terminal's pictures: the ships and a dory for each
//! subagent, none without a cell size, and none in a box's cells.

use super::*;
use crate::world::fleet_draw::HULL;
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

/// The dories among `sprites`: a ship's own pictures have a part in their key.
fn dories(sprites: &[Sprite]) -> Vec<&Sprite> {
    sprites.iter().filter(|s| s.key.1 < HULL).collect()
}

/// The cells `sprite` shows in, as (left, top, right, bottom): its clip, or all its picture
/// touches.
fn shows_in(sprite: &Sprite) -> (i32, i32, i32, i32) {
    if let Some((col, row, cols, rows)) = sprite.clip {
        let (left, top) = (i32::from(col), i32::from(row));
        return (
            left,
            top,
            left + i32::from(cols) - 1,
            top + i32::from(rows) - 1,
        );
    }
    let (w, h) = (
        i32::from(sprite.picture.width),
        i32::from(sprite.picture.height),
    );
    (
        sprite.x.div_euclid(2),
        sprite.y.div_euclid(4),
        (sprite.x + w - 1).div_euclid(2),
        (sprite.y + h - 1).div_euclid(4),
    )
}

#[test]
fn the_pictures_are_given_in_picture_pixels_and_none_shows_in_a_box_over_them() {
    let r = rig("sprites-some");
    let (mut app, mut src) = crewed(&r);
    let mut term = terminal(Some(CELL));
    let open = settle(&mut app, &mut src, &mut term);
    assert_ne!(dories(&open), Vec::<&Sprite>::new(), "no dory");
    assert!(dories(&open).iter().all(|s| s.picture.width == 10));
    // Each ship is there too, its hull over the dories behind it, and shown: in all its
    // cells, or in those its label leaves it.
    let hulls: Vec<&Sprite> = open.iter().filter(|s| s.key.1 == HULL).collect();
    assert_eq!(hulls.len(), 3);
    assert!(
        hulls
            .iter()
            .all(|s| s.z >= 4 && s.clip.is_none_or(|c| c.2 > 0 && c.3 > 0))
    );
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
            (i32::from(col), i32::from(row))
        };
        let ((left, top), (right, bottom)) = (corner('┌'), corner('┘'));
        for s in &shown {
            let (x0, y0, x1, y1) = shows_in(s);
            let apart = x1 < left || x0 > right || y1 < top || y0 > bottom;
            assert!(
                apart,
                "{key}: a picture shows in the box at {} {}",
                s.x, s.y
            );
        }
        assert!(
            dories(&shown).len() < dories(&open).len(),
            "{key}: no dory was under the box"
        );
        app.handle(&Input::Key(Key::Esc), &mut term, at);
        app.tick(&mut src, &mut term, at + TICK_MS).unwrap();
        assert_ne!(*term.sprites.last().unwrap(), []);
    }
}

#[test]
fn the_ships_are_in_the_cells_only_while_the_terminal_lays_no_pictures() {
    let lit = |cell: Option<(u16, u16)>| {
        let r = rig(if cell.is_some() {
            "sprites-on"
        } else {
            "sprites-off"
        });
        let (mut app, mut src) = crewed(&r);
        let mut term = terminal(cell);
        settle(&mut app, &mut src, &mut term);
        term.frames.last().unwrap().clone()
    };
    let (cells, pictures) = (lit(None), lit(Some(CELL)));
    let differ = (0..SIZE.1)
        .flat_map(|row| (0..SIZE.0).map(move |col| (col, row)))
        .filter(|&(col, row)| cells.get(col, row) != pictures.get(col, row))
        .count();
    // Three ships of some forty cells each are in the one frame and not in the other.
    assert!(differ > 60, "{differ}");
}
