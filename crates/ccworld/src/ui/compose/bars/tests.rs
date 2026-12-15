//! Tests when the bar shades can move past later drawing.
//! Must not know how the encoder samples a shaded pixel.

use super::*;
use crate::world::extent::Rect;

#[test]
fn a_later_blend_in_either_bar_requires_painting_in_order() {
    let bars = Bars::for_answer(2, 40);
    for (row, disjoint) in [(0, false), (2, false), (3, true), (36, true), (37, false)] {
        assert_eq!(
            bars.can_defer((Some((1, row, 3)), false), None),
            disjoint,
            "row {row}"
        );
    }
    assert!(bars.can_defer((None, false), None));
    assert!(!bars.can_defer((None, true), None));
}

#[test]
fn a_marker_clipped_past_itself_keeps_the_bar_paint_order() {
    let bars = Bars::for_answer(2, 40);
    let (first, _) = bars.interior();
    for (top, disjoint) in [(first - 30, false), (first - 3, true)] {
        let marker = Marker::round(
            Rect {
                x0: 5,
                x1: 10,
                y0: top,
                y1: top + 4,
            },
            1,
            bars.interior(),
        );
        assert_eq!(bars.can_defer((None, false), Some(marker)), disjoint);
    }
}
