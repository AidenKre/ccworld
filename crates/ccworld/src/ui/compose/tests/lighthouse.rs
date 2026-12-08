//! Tests for the lighthouse in the composed frame: where its lamp is, the marks round it when
//! it is selected and the ring when it is pressed.

use super::*;

fn glyph(f: &Frame, col: u16, row: u16) -> Option<char> {
    match f.get(col, row) {
        Some(Cell::Glyph { ch, .. }) => Some(ch),
        _ => None,
    }
}

#[test]
fn the_lamp_is_known_only_after_a_frame_with_a_picture() {
    let v = two();
    let mut c = Composer::new();
    assert_eq!(c.lighthouse(), None);
    c.compose(&input(&v, None), 136, 40, NONE);
    assert_eq!(c.lighthouse(), Some((137, 60)));
    c.compose(&input(&v, None), 135, 40, NONE);
    assert_eq!(c.lighthouse(), None);
}

#[test]
fn a_selected_lighthouse_has_corners_round_it_and_a_panel_of_its_own() {
    let v = two();
    let mut c = warmed(&v);
    let corners = [(65, 13, '┌'), (71, 13, '┐'), (65, 20, '└'), (71, 20, '┘')];
    let plain = c.compose(&input(&v, None), 136, 40, NONE);
    for (col, row, mark) in corners {
        assert_ne!(glyph(&plain, col, row), Some(mark), "{col},{row}");
    }
    c.select_lighthouse(true);
    let f = c.compose(&input(&v, None), 136, 40, NONE);
    for (col, row, mark) in corners {
        assert_eq!(glyph(&f, col, row), Some(mark), "{col},{row}");
    }
    assert!(text(&f, 37).contains("lighthouse"), "{}", text(&f, 37));
    assert!(text(&f, 38).contains("Enter: open the keeper"));
    c.select_lighthouse(false);
    assert_eq!(c.compose(&input(&v, None), 136, 40, NONE), plain);
}

#[test]
fn a_press_rings_the_lamp_for_a_while_and_no_longer() {
    let v = two();
    let mut c = warmed(&v);
    let later = |t_ms| ComposeInput {
        t_ms,
        ..input(&v, None)
    };
    let before = c.compose(&later(T0), 136, 40, NONE);
    let after = c.compose(&later(T0 + 1_200), 136, 40, NONE);
    c.press_lighthouse(T0);
    assert_ne!(c.compose(&later(T0), 136, 40, NONE), before);
    assert_eq!(c.compose(&later(T0 + 1_200), 136, 40, NONE), after);
}
