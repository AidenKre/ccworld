//! Tests of the box a ship's frame has to hold.

use super::*;

#[test]
fn the_union_of_two_boxes_holds_both() {
    let a = Rect {
        x0: 0,
        y0: 5,
        x1: 10,
        y1: 20,
    };
    let b = Rect {
        x0: -3,
        y0: 8,
        x1: 7,
        y1: 30,
    };
    assert_eq!(
        a.union(b),
        Rect {
            x0: -3,
            y0: 5,
            x1: 10,
            y1: 30
        }
    );
    assert_eq!(a.union(a), a);
}
