//! The selection frame over every slot of every area: whole, inside the picture, with no
//! text on it, round the ship it marks, at both zoom steps.

use super::*;
use crate::ui::frame::{LEVELS, Ring};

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

/// How the sessions of an area are doing, from the index of each.
type Make = fn(u64) -> Activity;

/// The areas: the sessions in each and what they are doing.
const AREAS: [(usize, Make); 3] = [
    (12, |_| Activity::Working),
    (12, |i| Activity::Anchored { since_ms: i }),
    (8, |i| blocked(1 + i)),
];

/// One area filled: `n` sessions in `activity`, each with a full crew of dories.
fn area(n: usize, activity: Make) -> Vec<Session> {
    (0..n)
        .map(|i| {
            let mut s = session(&format!("a{i}"), &format!("name{i}"), activity(i as u64));
            s.subagents = 12;
            s
        })
        .collect()
}

/// Checks the frame of ship `id` in `frame`, composed at zoom `zoom`: the ring is inside the
/// picture and under the answer, round the ship's berth, and every cell of it is picture and
/// carries the line colour in some terminal cell, at both zooms: each ring cell holds the inner
/// terminal cell of its side, where the line runs.
fn check_ring(composer: &Composer, frame: &Frame, id: &str, zoom: u16, top: i32) {
    let ring = composer.frame_ring().expect("a ring round a ship in view");
    assert!(
        ring.col1 < COLS && i32::from(ring.row0) >= top && ring.row1 <= 36,
        "{id}: {ring:?}"
    );
    let berth = composer.berths().iter().find(|b| b.0 == id).cloned();
    let (bx, by) = berth.map_or((0, 0), |b| (b.1, b.2));
    let (cw, ch) = (2 * i32::from(zoom), 4 * i32::from(zoom));
    assert!(i32::from(ring.col0) * cw < bx && bx < (i32::from(ring.col1) + 1) * cw);
    assert!(i32::from(ring.row0) * ch < by && by < (i32::from(ring.row1) + 1) * ch);
    for (col, row) in ring.cells() {
        let mut line = false;
        for (dc, dr) in (0..zoom).flat_map(|across| (0..zoom).map(move |down| (across, down))) {
            let at = (col * zoom + dc, row * zoom + dr);
            let Some(Cell::Glyph { ch, style }) = frame.get(at.0, at.1) else {
                panic!("{id} k={zoom}: no glyph at {at:?}");
            };
            assert!(
                is_picture(ch),
                "{id} k={zoom}: text {ch:?} on the frame at {at:?}"
            );
            line |= LEVELS.contains(&style.fg) || LEVELS.contains(&style.bg);
        }
        assert!(line, "{id} k={zoom}: no line in {col},{row}");
    }
}

/// Composes every ship of every area selected in turn, at both zooms, with the sea `ice` and
/// the keeper's `answer`, and checks its frame; returns how many ships had one.
fn every_slot(ice: Option<u32>, answer: Option<&str>) -> usize {
    let mut checked = 0;
    for (n, make) in AREAS {
        let mut v = view(area(n, make));
        v.usage = ice.map(|pct| super::ice::usage(Some(pct), None));
        for (cols, rows, caps, k) in [(136, 40, NONE, 1), (272, 80, SCALE, 2)] {
            let mut c = warmed(&v);
            c.say_keeper(answer.map(str::to_owned));
            let top = 1 + i32::try_from(answer_rows(answer).len()).unwrap_or(0);
            for i in 0..n {
                let id = format!("a{i}");
                let f = c.compose(&input(&v, Some(&id)), cols, rows, caps);
                if c.frame_ring().is_some() {
                    check_ring(&c, &f, &id, k, top);
                    checked += 1;
                }
            }
        }
    }
    checked
}

#[test]
fn the_frame_is_whole_clear_of_text_and_round_the_ship_in_every_slot() {
    assert!(every_slot(None, None) >= 12);
}

#[test]
fn the_frame_is_whole_and_clear_of_text_on_the_sea_ice_at_the_plan_limit() {
    assert!(every_slot(Some(100), None) >= 12);
}

#[test]
fn the_frame_keeps_clear_of_the_keepers_answer() {
    let answer = "Three sessions are working and one asks a question; the question is the oldest. "
        .repeat(4);
    let answer = answer.trim();
    assert!(answer_rows(Some(answer)).len() >= 2);
    assert!(every_slot(None, Some(answer)) >= 12);
}

#[test]
fn the_ring_lies_exactly_where_the_ship_is_and_its_label_stays_out_of_it() {
    let v = two();
    let mut c = warmed(&v);
    let f = c.compose(&input(&v, Some("s1")), 136, 40, NONE);
    let ring = c.frame_ring().expect("a ring round api");
    assert_eq!(
        ring,
        Ring {
            col0: 54,
            row0: 18,
            col1: 73,
            row1: 28
        }
    );
    let cells = ring.cells();
    assert_eq!(
        frame_cells(&f)
            .iter()
            .filter(|at| !cells.contains(at))
            .count(),
        0,
        "the line leaves the ring"
    );
    assert!(
        (1..37).any(|row| text(&f, row).contains("api")),
        "api has no label"
    );
    for (col, row) in cells {
        let Some(Cell::Glyph { ch, .. }) = f.get(col, row) else {
            panic!("no glyph at {col},{row}");
        };
        assert!(is_picture(ch), "{ch:?} at {col},{row}");
    }
}
