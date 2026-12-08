//! Tests for the keeper over whole ticks: the lighthouse's panel once it is selected, and the
//! status line once an attempt is answered.

use std::sync::mpsc::channel;

use ccworld_term::{Cell, Outcome};

use super::*;

/// Every row of the last frame as text.
fn screen(term: &Term) -> Vec<String> {
    let frame = term.fake.frames.last().unwrap();
    (0..frame.rows())
        .map(|row| {
            (0..frame.cols())
                .filter_map(|col| match frame.get(col, row) {
                    Some(Cell::Glyph { ch, .. }) => Some(ch),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn shows(term: &Term, words: &str) -> bool {
    screen(term).iter().any(|row| row.contains(words))
}

#[test]
fn a_tick_draws_the_selected_lighthouse_and_then_the_answer() {
    let r = rig("run-keeper");
    r.session(11, "a");
    let mut app = r.app().with_keeper(Box::new(|_, _| {
        let (send, answer) = channel();
        send.send(Ok(Outcome::Focused)).ok();
        answer
    }));
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(shows(&term, "o keeper"));
    app.handle(&Input::Key(Key::Char('L')), &mut term, START);
    app.tick(&mut src, &mut term, START + TICK_MS).unwrap();
    assert!(
        shows(&term, "Enter: open the keeper"),
        "{:?}",
        screen(&term)
    );
    assert!(!shows(&term, "Enter: switch to it"));
    assert!(!shows(&term, "keeper focused"));
    app.handle(&Input::Key(Key::Enter), &mut term, START + TICK_MS);
    app.tick(&mut src, &mut term, START + 2 * TICK_MS).unwrap();
    assert!(row0(term.fake.frames.last().unwrap()).contains("keeper focused"));
}
