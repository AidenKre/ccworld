use super::*;

/// Three pixels across and two down, each its own colour.
fn six() -> Picture {
    Picture {
        width: 3,
        height: 2,
        rgba: (1..=6).flat_map(|n| [n, n, n, 255]).collect(),
    }
}

/// The first byte of each device pixel of `picture`, row by row.
fn shades(picture: &Picture, cell: (u16, u16)) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    picture.rows(cell, &mut |row, times| {
        assert_eq!(row.len() % 4, 0);
        for _ in 0..times {
            all.push(row.iter().step_by(4).copied().collect());
        }
    });
    all
}

#[test]
fn a_cell_of_two_by_four_is_the_picture_itself() {
    let picture = six();
    assert_eq!(picture.device((2, 4)), (3, 2));
    assert_eq!(shades(&picture, (2, 4)), [[1, 2, 3], [4, 5, 6]]);
}

#[test]
fn each_picture_pixel_is_half_a_cell_across_and_a_quarter_down() {
    let picture = six();
    assert_eq!(picture.device((8, 16)), (12, 8));
    let rows = shades(&picture, (8, 16));
    assert_eq!(rows.len(), 8);
    for (y, row) in rows.iter().enumerate() {
        let first = if y < 4 { 1 } else { 4 };
        let want: Vec<u8> = (0..3).flat_map(|n| [first + n; 4]).collect();
        assert_eq!(*row, want, "row {y}");
    }
}

#[test]
fn a_cell_that_does_not_divide_gives_some_pixels_one_more() {
    // 11 across is 5.5 for a picture pixel and 21 down 5.25: a device pixel belongs to the
    // picture pixel it would have at that scale, rounded down.
    let picture = six();
    assert_eq!(picture.device((11, 21)), (17, 11));
    let rows = shades(&picture, (11, 21));
    assert_eq!(rows.len(), 11);
    // Picture pixels start at device pixels 0, 6 and 11: six, five and six wide.
    let top: Vec<u8> = [vec![1; 6], vec![2; 5], vec![3; 6]].concat();
    assert_eq!(rows[0], top);
    assert_eq!(rows[5], top, "rows 0 to 5 are the first picture row");
    assert_eq!(rows[6][0], 4);
    for (x, &shade) in rows[0].iter().enumerate() {
        assert_eq!(usize::from(shade) - 1, x * 2 / 11, "{x}");
    }
    for (y, row) in rows.iter().enumerate() {
        assert_eq!(usize::from(row[0]), 1 + 3 * (y * 4 / 21), "{y}");
    }
}

#[test]
fn rows_that_are_the_same_come_once_with_their_count() {
    let mut calls = Vec::new();
    six().rows((10, 20), &mut |row, times| calls.push((row.len(), times)));
    assert_eq!(calls, [(60, 5), (60, 5)]);
    // A cell too low for four rows leaves some picture rows no device row.
    let mut low = Vec::new();
    six().rows((2, 2), &mut |row, times| low.push((row[0], times)));
    assert_eq!(low, [(1, 1), (4, 0)]);
    assert_eq!(six().device((2, 2)), (3, 1));
}

#[test]
fn a_picture_of_nothing_has_no_rows() {
    let none = Picture {
        width: 0,
        height: 0,
        rgba: Vec::new(),
    };
    assert_eq!(none.device((10, 20)), (0, 0));
    none.rows((10, 20), &mut |_, _| panic!("a row of nothing"));
}
