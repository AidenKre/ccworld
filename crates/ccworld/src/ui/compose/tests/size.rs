//! Tests that the text layer takes the size it is given: the keeper's answer wraps at the grid's
//! width and the grid holds the hud and panel of its own size.

use super::*;

#[test]
fn the_keepers_answer_wraps_at_the_width_of_the_grid() {
    let answer = "word ".repeat(80);
    let narrow = answer_rows(Some(&answer), 136);
    let wide = answer_rows(Some(&answer), 204);
    let widest = |rows: &[String]| {
        rows.iter()
            .map(|r| crate::text::width(r))
            .max()
            .unwrap_or(0)
    };
    assert!(widest(&narrow) <= 134, "{narrow:?}");
    assert!((135..=202).contains(&widest(&wide)), "{wide:?}");
    assert_eq!(answer_rows(None, 204), Vec::<String>::new());
}

#[test]
fn the_label_grid_has_the_size_it_is_asked_for() {
    let v = view(vec![session("s1", "one", Activity::Working)]);
    let (placed, _) = reference(&mut Harbour::default(), &v, 1);
    let refs: Vec<&Placed> = placed.iter().collect();
    let b = LabelBox {
        x0: 380,
        top: 40,
        x1: 400,
        waterline: 80,
        above: false,
    };
    let (g, _) = label_grid(
        &input(&v, None),
        None,
        &refs,
        &[b],
        (&b, false, &nowhere()),
        None,
        (&View::sized(204, 60), (2, 4), (204, 60)),
    );
    assert_eq!((g.cols(), g.rows()), (204, 60));
    // The panel's top right corner is at the last column, 3 rows above the last one.
    assert_eq!(g.get(203, 57).map(|c| c.0), Some('╮'));
}
