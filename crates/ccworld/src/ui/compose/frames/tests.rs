//! Tests of what a snow frame collects: the cells its flakes reach and the text on them.

use super::*;

#[test]
fn reached_cells_come_out_once_in_rising_order_and_are_cleared() {
    let mut bits = vec![0u64; 3];
    for cell in [130, 5, 64, 63, 5, 191, 0] {
        reach(&mut bits, cell);
    }
    assert_eq!(drain(&mut bits), [0, 5, 63, 64, 130, 191]);
    assert_eq!(bits, [0, 0, 0]);
    assert_eq!(drain(&mut bits), Vec::<usize>::new());
}

#[test]
fn a_cell_past_the_bits_is_left_out() {
    let mut bits = vec![0u64; 1];
    reach(&mut bits, 64);
    reach(&mut bits, 63);
    assert_eq!(drain(&mut bits), [63]);
}

#[test]
fn text_is_found_on_the_reached_cells_only_each_once() {
    let at = |col: u16, row: u16, ch: char| TextCell {
        col,
        row,
        ch,
        fg: Rgb::new(1, 2, 3),
        bold: false,
    };
    // Cell 3 holds two chars and a wide one covers cells 7 and 8; a control char writes none.
    let cells = [
        at(3, 0, 'a'),
        at(3, 0, 'b'),
        at(7, 0, '雪'),
        at(5, 0, '\n'),
        at(0, 1, 'z'),
    ];
    let index = Index::build(&[], &cells, 10, 2);
    assert_eq!(index.texts_in(&[3]), [0, 1]);
    assert_eq!(index.texts_in(&[8]), [2]);
    assert_eq!(index.texts_in(&[2, 7, 8, 9]), [2]);
    assert_eq!(index.texts_in(&[5, 6]), Vec::<usize>::new());
    assert_eq!(index.texts_in(&[3, 10, 11]), [0, 1, 4]);
    assert_eq!(index.texts_in(&[]), Vec::<usize>::new());
}

#[test]
fn the_bar_shades_change_only_the_rows_that_need_to_be_encoded_again() {
    let size = (9, 8);
    let mut canvas = Canvas::new(18, 32);
    canvas.track();
    let mut snowing = Snowing::default();
    let mut seen = canvas.take_changes();
    for (answer, deferred, shaded_rows) in [
        (0, true, &[0, 5, 6, 7][..]),
        (0, true, &[][..]),
        (2, true, &[1, 2][..]),
        (1, true, &[2][..]),
        (0, false, &[0, 1, 5, 6, 7][..]),
    ] {
        let bars = Bars::for_answer(answer, size.1);
        let shades = snowing.bar_shades(&mut canvas, bars, size, deferred);
        assert_eq!(shades.is_some(), deferred);
        let changes = canvas.changes(seen).unwrap();
        for row in 0..usize::from(size.1) {
            let blocks: Vec<_> = changes.blocks(row, 3).collect();
            let want = if shaded_rows.contains(&row) {
                &[0, 1, 2][..]
            } else {
                &[][..]
            };
            assert_eq!(
                blocks, want,
                "row {row}, answer {answer}, deferred {deferred}"
            );
        }
        seen = canvas.take_changes();
    }
}
