//! Images in another window's screen: which cells are one rectangle of one image, and how
//! much of it is above or to the left.

use super::*;

/// The marks for 0 to 3.
const N: [char; 4] = ['\u{305}', '\u{30d}', '\u{30e}', '\u{310}'];

/// A placeholder cell with these marks.
fn cell(marks: &[usize]) -> String {
    std::iter::once(IMAGE_CELL)
        .chain(marks.iter().map(|&m| N[m]))
        .collect()
}

/// Row `row` of an image of `cols` columns as kitty writes it: the first two cells say where
/// they are and the rest leave that to the cell before them.
fn line(row: usize, cols: usize) -> String {
    (0..cols)
        .map(|col| match col {
            0 | 1 => cell(&[row, col]),
            _ => cell(&[]),
        })
        .collect()
}

fn fg(id: u8) -> String {
    format!("\x1b[38:5:{id}m")
}

/// The images as (column, row, columns, rows, cut at the top, cut on the left).
fn found(input: &str) -> Vec<(usize, usize, usize, usize, bool, bool)> {
    parse_screen(input, 0)
        .images
        .iter()
        .map(|i| (i.col, i.row, i.cols, i.rows, i.cut_top, i.cut_left))
        .collect()
}

#[test]
fn what_kitty_writes_for_an_image_is_one_rectangle_of_image_cells() {
    let row = |mark: char| {
        format!(
            "\x1b[m\x1b[38:5:42m\u{10eeee}{mark}\u{305}\u{10eeee}{mark}\u{30d}\u{10eeee}\u{10eeee}"
        )
    };
    let input = [
        row('\u{305}'),
        "\r\n".to_owned(),
        row('\u{30d}'),
        "\r\n".to_owned(),
    ]
    .concat();
    let screen = parse_screen(&input, 0);
    assert_eq!(found(&input), [(0, 0, 4, 2, false, false)]);
    let want = "\u{10eeee}".repeat(4);
    assert_eq!(rows(&input), [want.clone(), want]);
    assert_eq!(screen.rows[0][0].style.fg, PaneColor::Indexed(42));
}

#[test]
fn text_before_and_after_an_image_keeps_its_columns() {
    let input = format!("ab{}{}\x1b[39mcd\r\n", fg(1), line(0, 3));
    assert_eq!(found(&input), [(2, 0, 3, 1, false, false)]);
    assert_eq!(rows(&input), [format!("ab{}cd", "\u{10eeee}".repeat(3))]);
}

#[test]
fn images_side_by_side_and_stacked_are_told_apart() {
    let two = [(0, 0, 3, 1, false, false), (3, 0, 3, 1, false, false)];
    // By their ids, with no marks to tell them by.
    let bare = cell(&[]).repeat(3);
    let ids = format!("{}{bare}{}{bare}", fg(1), fg(2));
    assert_eq!(found(&ids), two);
    // The same image twice, by the columns starting again.
    let twice = format!("{}{}{}", fg(1), line(0, 3), line(0, 3));
    assert_eq!(found(&twice), two);
    // By the placement, which is the underline colour.
    let placed = format!("{}\x1b[58:5:1m{bare}\x1b[58:5:2m{bare}", fg(1));
    assert_eq!(found(&placed), two);
    let reset = format!("{}\x1b[58;5;1m{bare}\x1b[59m{bare}", fg(1));
    assert_eq!(found(&reset), two);
    // By the high byte of the id, the third mark.
    let high = format!(
        "{}{}{}{}",
        fg(1),
        cell(&[0, 0, 1]),
        cell(&[0, 0, 2]),
        cell(&[])
    );
    assert_eq!(
        found(&high),
        [(0, 0, 1, 1, false, false), (1, 0, 2, 1, false, false)]
    );
    // Above one another, by the rows starting again.
    let stacked = [line(0, 2), line(1, 2), line(0, 2), line(1, 2)].join("\r\n");
    assert_eq!(
        found(&format!("{}{stacked}", fg(1))),
        [(0, 0, 2, 2, false, false), (0, 2, 2, 2, false, false)]
    );
}

#[test]
fn a_mark_left_out_is_taken_from_the_cell_to_the_left() {
    let one = |cols| vec![(0, 0, cols, 1, false, false)];
    // Only the row, the same as the cell before.
    let row_only = format!("{}{}{}{}", fg(1), cell(&[0, 0]), cell(&[0]), cell(&[0]));
    assert_eq!(found(&row_only), one(3));
    // Row and column that follow on keep the high byte of the cell before.
    let high = format!(
        "{}{}{}{}",
        fg(1),
        cell(&[0, 0, 2]),
        cell(&[0, 1]),
        cell(&[])
    );
    assert_eq!(found(&high), one(3));
    // Another row than the cell before is another image, from its first column.
    let other_row = format!("{}{}{}", fg(1), cell(&[0, 0]), cell(&[1]));
    assert_eq!(
        found(&other_row),
        [(0, 0, 1, 1, false, false), (1, 0, 1, 1, true, false)]
    );
    // A column that does not follow on takes nothing.
    let jump = format!("{}{}{}", fg(1), cell(&[0, 0, 2]), cell(&[0, 3]));
    assert_eq!(
        found(&jump),
        [(0, 0, 1, 1, false, false), (1, 0, 1, 1, false, true)]
    );
    // Nothing is taken across a gap or from another colour.
    let gap = format!("{}{} {}", fg(1), cell(&[1, 1]), cell(&[]));
    assert_eq!(
        found(&gap),
        [(0, 0, 1, 1, true, true), (2, 0, 1, 1, false, false)]
    );
    let colour = format!("{}{}{}{}", fg(1), cell(&[1, 1]), fg(2), cell(&[]));
    assert_eq!(
        found(&colour),
        [(0, 0, 1, 1, true, true), (1, 0, 1, 1, false, false)]
    );
}

#[test]
fn an_image_that_goes_on_above_or_to_the_left_says_so() {
    let input = format!("{}{}\r\n{}", fg(1), line(2, 3), line(3, 3));
    assert_eq!(found(&input), [(0, 0, 3, 2, true, false)]);
    let input = format!("{}{}{}", fg(1), cell(&[0, 2]), cell(&[]));
    assert_eq!(found(&input), [(0, 0, 2, 1, false, true)]);
    // Rows dropped off the top of the screen are above it too.
    let tall: Vec<String> = (0..3).map(|row| line(row, 2)).collect();
    let filler = "x\r\n".repeat(MAX_ROWS - 2);
    let input = format!("{}{}\r\n\x1b[m{filler}", fg(1), tall.join("\r\n"));
    assert_eq!(found(&input), [(0, 0, 2, 2, true, false)]);
}

#[test]
fn text_over_an_image_leaves_the_rectangles_around_it() {
    let input = format!(
        "{}{}\r\n{}\x1b[39mhi{}{}\r\n{}",
        fg(1),
        line(0, 4),
        cell(&[1, 0]),
        fg(1),
        cell(&[1, 3]),
        line(2, 4),
    );
    assert_eq!(
        found(&input),
        [
            (0, 0, 4, 1, false, false),
            (0, 1, 1, 1, true, false),
            (3, 1, 1, 1, true, true),
            (0, 2, 4, 1, true, false),
        ]
    );
}

#[test]
fn a_rectangle_below_another_joins_only_the_one_it_continues() {
    // The right image begins a row later than the left one, and both go on.
    let input = format!(
        "{}{}\r\n{}{}{}\r\n{}{}{}{}",
        fg(1),
        line(0, 2),
        line(1, 2),
        fg(2),
        line(0, 2),
        fg(1),
        line(2, 2),
        fg(2),
        line(1, 2),
    );
    assert_eq!(
        found(&input),
        [(0, 0, 2, 3, false, false), (2, 1, 2, 2, false, false)]
    );
    // One that ends leaves the one beside it to go on.
    let input = format!(
        "{}{}{}{}\r\n  {}",
        fg(1),
        line(0, 2),
        fg(2),
        line(0, 2),
        line(1, 2)
    );
    assert_eq!(
        found(&input),
        [(0, 0, 2, 1, false, false), (2, 0, 2, 2, false, false)]
    );
}

#[test]
fn every_mark_kitty_uses_is_part_of_its_cell() {
    // The first, one that is no combining mark to ccworld otherwise, and the last.
    for (mark, row) in [('\u{305}', 0), ('\u{816}', 108), ('\u{1d244}', 296)] {
        assert_eq!(image::mark(mark), Some(row), "{mark:?}");
        let input = format!("{IMAGE_CELL}{mark}{mark}{mark}{mark}{mark}x");
        assert_eq!(rows(&input), ["\u{10eeee}x"], "{mark:?}");
    }
    assert_eq!(image::mark('a'), None);
    // An emoji selector does not widen an image's cell.
    let input = format!("{IMAGE_CELL}\u{fe0f}x");
    assert_eq!(rows(&input), ["\u{10eeee}x"]);
}

#[test]
fn a_hostile_screen_of_images_stays_within_the_limits() {
    let wide = cell(&[]).repeat(MAX_COLS + 9);
    let screen = parse_screen(&wide, 0);
    assert_eq!(screen.rows[0].len(), MAX_COLS);
    assert_eq!(found(&wide), [(0, 0, MAX_COLS, 1, false, false)]);
    // Every cell an image of its own.
    let many = format!("{}{}{}{}", fg(1), cell(&[]), fg(2), cell(&[])).repeat(MAX_IMAGES);
    let screen = parse_screen(&many, 0);
    assert_eq!(screen.images.len(), MAX_IMAGES);
    assert_eq!(screen.rows[0].len(), MAX_COLS);
    let rows = format!("{many}\r\n").repeat(3);
    assert_eq!(parse_screen(&rows, 0).images.len(), MAX_IMAGES);
    // Cut anywhere, a screen of images still parses into cells that match its rectangles.
    let input = format!(
        "{}\x1b[58:2:1:2:3ma{}港{}\r\n",
        fg(9),
        line(0, 3),
        line(1, 2)
    );
    for (cut, _) in input.char_indices() {
        let (before, after) = input.split_at(cut);
        for part in [before, after] {
            let screen = parse_screen(part, 0);
            for image in &screen.images {
                for row in screen.rows.iter().skip(image.row).take(image.rows) {
                    let cells = row.iter().skip(image.col).take(image.cols);
                    assert_eq!(cells.len(), image.cols, "{part:?}");
                    assert!(
                        cells.into_iter().all(|c| c.ch == Some(IMAGE_CELL)),
                        "{part:?}"
                    );
                }
            }
        }
    }
}
