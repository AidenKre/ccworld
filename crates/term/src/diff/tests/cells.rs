//! Tests of `diff_cells`: the bytes `diff` writes when only the listed cells changed, and
//! the cases it leaves to the whole diff.

use super::*;

/// A 12 x 4 frame of letters in two styles, from `seed`.
fn letters(seed: u32) -> Frame {
    let mut f = blank(12, 4);
    for row in 0..4 {
        for col in 0..12 {
            let n = (u32::from(col) * 7 + u32::from(row) * 13 + seed) % 5;
            let ch = char::from(b'a' + u8::try_from(n).unwrap());
            f.set(col, row, g(ch, if n.is_multiple_of(2) { A } else { B }));
        }
    }
    f
}

#[test]
fn the_cells_listed_are_written_as_the_whole_diff_writes_them() {
    let prev = letters(0);
    let mut next = prev.clone();
    let changed = [(1, 0), (2, 0), (7, 2), (11, 3)];
    for &(col, row) in &changed {
        next.set(col, row, g('Z', B));
    }
    // Listed cells that did not change are not written.
    let mut listed = changed.to_vec();
    listed.push((5, 1));
    listed.sort_by_key(|&(col, row)| (row, col));
    for caps in [BIG, PLAIN] {
        let (mut whole, mut part) = (Vec::new(), Vec::new());
        let n = diff(Some(&prev), &next, caps, &mut whole);
        assert_eq!(diff_cells(&prev, &next, &listed, caps, &mut part), Some(n));
        assert_eq!(part, whole);
        assert_eq!(n, 4);
    }
}

#[test]
fn nothing_changed_writes_nothing_and_leaves_out_as_it_was() {
    let prev = letters(3);
    let mut out = b"kept".to_vec();
    assert_eq!(
        diff_cells(&prev, &prev, &[(0, 0), (4, 2)], BIG, &mut out),
        Some(0)
    );
    assert_eq!(out, b"kept");
}

#[test]
fn a_frame_of_another_size_or_an_enlarged_or_covered_cell_is_left_to_the_whole_diff() {
    let prev = letters(0);
    let mut out = b"kept".to_vec();
    let wide = Frame::new(13, 4, g(' ', A));
    assert_eq!(diff_cells(&prev, &wide, &[(0, 0)], BIG, &mut out), None);
    let mut cases = Vec::new();
    for cell in [
        Cell::Covered,
        Cell::Scaled {
            ch: 'x',
            scale: 2,
            style: A,
        },
    ] {
        let mut now = prev.clone();
        now.set(3, 1, cell);
        cases.push((prev.clone(), now.clone()));
        cases.push((now, prev.clone()));
    }
    // A glyph before a covered cell is half of a wide char.
    let mut half = prev.clone();
    half.set(5, 2, g('W', A));
    half.set(6, 2, Cell::Covered);
    cases.push((prev.clone(), half));
    for (a, b) in cases {
        assert_eq!(diff_cells(&a, &b, &[(3, 1), (5, 2)], BIG, &mut out), None);
        assert_eq!(out, b"kept");
    }
}
