//! Tests for the dories of a composed frame: they are pictures over it, never its cells, and
//! none lies where the frame says something.

use super::*;

const SIZE: (u16, u16) = (136, 40);
const CELL: (u16, u16) = (8, 16);

/// Two ships at work, each with `subagents`.
fn crewed(subagents: u32) -> FleetView {
    let ship = |id: &str| Session {
        subagents,
        ..session(id, id, Activity::Working)
    };
    view(vec![ship("alpha"), ship("bravo")])
}

/// `composer`'s frames of `v` from `from` to `until` milliseconds, a tick apart; the last.
fn run_to(composer: &mut Composer, v: &FleetView, from: u64, until: u64) -> Frame {
    let mut frame = None;
    for t in (from..=until).step_by(200) {
        let at = ComposeInput {
            t_ms: t,
            ..input(v, None)
        };
        frame = Some(composer.compose(&at, SIZE.0, SIZE.1));
    }
    frame.unwrap()
}

/// The cells the box of each sprite touches.
fn cells(composer: &mut Composer) -> Vec<(u16, u16)> {
    let mut cells = Vec::new();
    for s in composer.sprites(CELL) {
        let (x, y) = (s.x / i32::from(CELL.0), s.y / i32::from(CELL.1));
        let right = (s.x + i32::from(s.picture.width) - 1) / i32::from(CELL.0);
        let bottom = (s.y + i32::from(s.picture.height) - 1) / i32::from(CELL.1);
        for row in y..=bottom {
            let cell = |v: i32| u16::try_from(v).unwrap();
            cells.extend((x..=right).map(|col| (cell(col), cell(row))));
        }
    }
    cells
}

#[test]
fn subagents_put_pictures_over_the_frame_and_leave_its_cells_alone() {
    let (mut with, mut without) = (Composer::new(), Composer::new());
    let drawn = run_to(&mut with, &crewed(2), 0, 6_000);
    let bare = run_to(&mut without, &crewed(0), 0, 6_000);
    assert_eq!(without.sprites(CELL), []);
    let dories = with.sprites(CELL);
    assert!(!dories.is_empty(), "no dory is shown");
    let mut keys: Vec<_> = dories.iter().map(|s| s.key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), dories.len(), "each dory has a key of its own");
    // The labels differ by their counts of agents; the picture under every dory does not.
    for (col, row) in cells(&mut with) {
        assert_eq!(drawn.get(col, row), bare.get(col, row), "{col} {row}");
    }
}

#[test]
fn no_picture_lies_on_text_while_the_dories_go_out_and_come_home() {
    let mut composer = Composer::new();
    let text = |f: &Frame, col, row| match f.get(col, row) {
        Some(Cell::Glyph { ch, .. }) => ch.is_ascii_graphic(),
        _ => false,
    };
    let mut seen = 0;
    for t in (0..=12_000).step_by(200) {
        let v = crewed(if t < 8_000 { 6 } else { 0 });
        let frame = run_to(&mut composer, &v, t, t);
        for (col, row) in cells(&mut composer) {
            assert!(
                !text(&frame, col, row),
                "{t}: text under a dory at {col} {row}"
            );
            seen += 1;
        }
    }
    assert!(seen > 0);
    assert_eq!(composer.sprites(CELL), [], "every dory came home");
}

#[test]
fn a_window_too_small_for_the_picture_has_no_pictures() {
    let mut composer = Composer::new();
    run_to(&mut composer, &crewed(2), 0, 4_000);
    assert_ne!(composer.sprites(CELL), []);
    composer.compose(&input(&crewed(2), None), 100, 30);
    assert_eq!(composer.sprites(CELL), []);
}

#[test]
fn a_dory_that_was_covered_comes_out_with_the_next_frame() {
    let mut composer = Composer::new();
    let v = crewed(2);
    run_to(&mut composer, &v, 0, 6_000);
    let out = composer.sprites(CELL);
    composer.cover((0, 0, SIZE.0, SIZE.1));
    assert_eq!(composer.sprites(CELL), []);
    run_to(&mut composer, &v, 6_000, 6_000);
    assert_eq!(composer.sprites(CELL), out);
}
