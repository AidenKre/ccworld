//! Tests for the output budget of a fleet with one ship selected: the blinking marker must
//! cost a few cells and bytes a frame, not a redraw.

use super::*;

#[test]
fn a_selected_ship_with_its_blinking_marker_stays_inside_the_budgets() {
    let mean = |v: &[u64]| v.iter().sum::<u64>() / v.len() as u64;
    for (cols, rows, text_scale) in [(272, 80, true), (136, 40, false)] {
        let caps = Caps { text_scale };
        let (bare_cells, bare_bytes, cells) = settled(cols, rows, caps);
        // A ship with twelve dories out, one at the pier and one at the anchorage.
        for pick in [0, 5, 11] {
            let (changed, bytes, _) =
                settled_view(&full_fleet(NOW_MS, true), cols, rows, caps, Some(pick));
            let (more_cells, more_bytes) = (mean(&changed), mean(&bytes));
            assert!(
                more_cells <= cells * 15 / 100,
                "{cols}x{rows} #{pick}: {more_cells} cells"
            );
            assert!(
                more_bytes < 40_000,
                "{cols}x{rows} #{pick}: {more_bytes} bytes"
            );
            // The marker recolours its bars twice in five ticks; the bounds leave room for the
            // dories, whose sway the marker does not follow.
            assert!(
                more_cells > mean(&bare_cells),
                "{cols}x{rows} #{pick}: no marker"
            );
            assert!(
                more_cells - mean(&bare_cells) <= 100,
                "{cols}x{rows} #{pick}"
            );
            assert!(
                more_bytes.saturating_sub(mean(&bare_bytes)) <= 1_500,
                "{cols}x{rows} #{pick}"
            );
        }
    }
}
