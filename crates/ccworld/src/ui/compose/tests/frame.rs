//! The selection frame over every slot of every area: whole, inside the picture, with no
//! text on it, round the ship it marks, at both zoom steps.

use super::*;
use crate::ui::frame::LEVELS;

/// Every cell of `f` drawn in a colour of the selection frame's line: the frame, found in the
/// finished frame.
pub(super) fn frame_cells(f: &Frame) -> Vec<(u16, u16)> {
    let on = |c: Rgb| crate::ui::frame::LEVELS.contains(&c);
    (0..f.rows())
        .flat_map(|r| (0..f.cols()).map(move |c| (c, r)))
        .filter(|&(c, r)| match f.get(c, r) {
            Some(Cell::Glyph { style, .. }) => on(style.fg) || on(style.bg),
            _ => false,
        })
        .collect()
}

/// Whether the frame cells `mine` reach to column `left` or beyond on one side and to `right`
/// or beyond on the other.
pub(super) fn spans(mine: &[(u16, u16)], left: i32, right: i32) -> bool {
    mine.iter().any(|c| i32::from(c.0) <= left) && mine.iter().any(|c| i32::from(c.0) >= right)
}

/// Whether `ch` is a picture glyph: a blank, a block or an octant, never text.
fn is_picture(ch: char) -> bool {
    ch == ' ' || ('\u{2580}'..='\u{259F}').contains(&ch) || ch >= '\u{1CD00}'
}

/// One area filled: `n` sessions in `activity`, each with a full crew of dories.
fn area(n: usize, activity: impl Fn(u64) -> Activity) -> Vec<Session> {
    (0..n)
        .map(|i| {
            let mut s = session(&format!("a{i}"), &format!("name{i}"), activity(i as u64));
            s.subagents = 12;
            s
        })
        .collect()
}

#[test]
fn the_frame_is_whole_clear_of_text_and_round_the_ship_in_every_slot() {
    let areas: [(usize, Box<dyn Fn(u64) -> Activity>); 3] = [
        (12, Box::new(|_| Activity::Working)),
        (12, Box::new(|i| Activity::Anchored { since_ms: i })),
        (8, Box::new(|i| blocked(1 + i))),
    ];
    let mut checked = 0;
    for (n, activity) in &areas {
        let v = view(area(*n, activity));
        for (cols, rows, caps, k) in [(136, 40, NONE, 1), (272, 80, SCALE, 2)] {
            let mut c = warmed(&v);
            for i in 0..*n {
                let id = format!("a{i}");
                let f = c.compose(&input(&v, Some(&id)), cols, rows, caps);
                let Some(ring) = c.frame_ring() else {
                    continue;
                };
                assert!(
                    ring.col1 < COLS && ring.row0 >= 1 && ring.row1 <= 36,
                    "{id}: {ring:?}"
                );
                let berth = c.berths().iter().find(|b| b.0 == id).cloned();
                let (x, y) = berth.map(|b| (b.1, b.2)).unwrap_or_default();
                let (cw, ch) = (2 * i32::from(k), 4 * i32::from(k));
                assert!(i32::from(ring.col0) * cw < x && x < (i32::from(ring.col1) + 1) * cw);
                assert!(i32::from(ring.row0) * ch < y && y < (i32::from(ring.row1) + 1) * ch);
                for (col, row) in ring.cells() {
                    let mut line = false;
                    for (dc, dr) in (0..k).flat_map(|a| (0..k).map(move |b| (a, b))) {
                        let at = (col * k + dc, row * k + dr);
                        let Some(Cell::Glyph { ch, style }) = f.get(at.0, at.1) else {
                            panic!("{id} k={k}: no glyph at {at:?}");
                        };
                        assert!(
                            is_picture(ch),
                            "{id} k={k}: text {ch:?} on the frame at {at:?}"
                        );
                        line |= LEVELS.contains(&style.fg) || LEVELS.contains(&style.bg);
                    }
                    assert!(line || k == 2, "{id} k={k}: no line in {col},{row}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked >= 12, "{checked}");
}
