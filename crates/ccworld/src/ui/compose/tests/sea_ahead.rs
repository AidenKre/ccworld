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
