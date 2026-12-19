//! Tests that the composer has the next step's sea painted before the frame that shows it.

use super::*;
use crate::world::mark::{Mark, Marks, Part};
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn the_frame_before_a_sea_step_repaints_the_sea_and_the_one_that_turns_it_does_not() {
    let v = two();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let into = Rc::clone(&seen);
    let mut c = Composer::new();
    c.set_marks(Marks::new(move |m| into.borrow_mut().push(m)));
    let ran: Vec<bool> = [3_400, 3_600, 3_800, 4_000, 4_200]
        .into_iter()
        .map(|t_ms| {
            seen.borrow_mut().clear();
            c.compose(
                &ComposeInput {
                    t_ms,
                    ..input(&v, None)
                },
                136,
                40,
            );
            seen.borrow().contains(&Mark::Ran(Part::Sea))
        })
        .collect();
    assert_eq!(ran, [true, false, true, false, false]);
}

#[test]
fn a_picture_of_up_to_86400_cells_gets_the_lead_and_a_larger_one_none() {
    // 540 x 160 is 86,400 cells exactly.
    let lead = |cols, rows| sea_lead_ms(&View::sized(cols, rows));
    assert_eq!(lead(136, 40), SEA_LEAD_MS);
    assert_eq!(lead(408, 120), SEA_LEAD_MS);
    assert_eq!(lead(540, 160), SEA_LEAD_MS);
    assert_eq!(lead(541, 160), 0);
    assert_eq!(lead(680, 200), 0);
    assert_eq!(lead(4000, 1000), 0);
}

#[test]
fn a_large_window_repaints_the_sea_on_the_frame_that_turns_the_step_only() {
    let v = two();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let into = Rc::clone(&seen);
    let mut c = Composer::new();
    c.set_marks(Marks::new(move |m| into.borrow_mut().push(m)));
    let ran: Vec<bool> = [3_400, 3_600, 3_800, 4_000, 4_200]
        .into_iter()
        .map(|t_ms| {
            seen.borrow_mut().clear();
            c.compose(
                &ComposeInput {
                    t_ms,
                    ..input(&v, None)
                },
                680,
                200,
            );
            seen.borrow().contains(&Mark::Ran(Part::Sea))
        })
        .collect();
    // The first frame paints the scene it is made with.
    assert_eq!(ran, [true, false, false, true, false]);
}
