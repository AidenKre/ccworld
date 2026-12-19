//! Tests of encoding into a frame that still holds the last drawings: only the blocks that
//! draw differently, or that text lies on, are written (docs/decisions/0155).

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::super::{Encoder, Held, Key, MOVED, REDRAWN, TextCell, settle};
use crate::world::canvas::Canvas;

const COLS: u16 = 16;
const ROWS: u16 = 3;
const DARK: Rgb = Rgb::new(0, 0, 0);
const LIGHT: Rgb = Rgb::new(200, 200, 200);

/// A cell no encoding of these pictures gives.
const MARK: Cell = Cell::Glyph {
    ch: '#',
    style: Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(3, 2, 1),
        bold: false,
    },
};

/// Dark upper halves over light lower ones, so that every cell draws two colours.
fn picture(tracked: bool) -> Canvas {
    let mut c = Canvas::new(2 * i32::from(COLS), 4 * i32::from(ROWS));
    if tracked {
        c.track();
    }
    for y in 0..c.height() {
        let colour = if y % 4 < 2 { DARK } else { LIGHT };
        for x in 0..c.width() {
            c.set(x, y, colour);
        }
    }
    c
}

/// Two cells of one block that draw differently, one whose pixels change too little to show,
/// and one painted over with what it held.
fn change(c: &mut Canvas) {
    c.set(18, 4, LIGHT);
    c.set(20, 4, LIGHT);
    c.set(4, 10, Rgb::new(200, 200, 201));
    c.set(10, 0, DARK);
}

fn text_at(col: u16, row: u16) -> TextCell {
    TextCell {
        col,
        row,
        ch: 'a',
        fg: LIGHT,
        bold: false,
    }
}

fn blank() -> Frame {
    Frame::new(COLS, ROWS, Cell::Covered)
}

fn marked(cols: u16, rows: u16) -> Frame {
    Frame::new(cols, rows, MARK)
}

#[test]
fn only_blocks_that_draw_differently_or_lie_under_text_are_written() {
    // First and last columns of a block, and two chars in one block.
    let text = [text_at(0, 0), text_at(1, 0), text_at(12, 0), text_at(7, 2)];
    // As (row, block): the three under text and the one that draws differently.
    let written = [(0, 0), (0, 3), (1, 2), (2, 1)];
    for tracked in [false, true] {
        let (mut canvas, mut twin) = (picture(tracked), picture(tracked));
        let (mut over, mut all) = (Encoder::default(), Encoder::default());
        over.encode_tracked(&mut canvas, &mut blank(), 0, 0);
        all.encode_tracked(&mut twin, &mut blank(), 0, 0);
        change(&mut canvas);
        change(&mut twin);
        let (mut held, mut full) = (marked(COLS, ROWS), blank());
        over.encode_over(&mut canvas, &mut held, &text);
        all.encode_tracked(&mut twin, &mut full, 0, 0);
        for row in 0..ROWS {
            for col in 0..COLS {
                let want = if written.contains(&(row, col / 4)) {
                    full.get(col, row)
                } else {
                    Some(MARK)
                };
                assert_eq!(held.get(col, row), want, "{col},{row} tracked {tracked}");
            }
        }
    }
}

#[test]
fn a_frame_the_memory_does_not_answer_for_is_written_whole() {
    for tracked in [false, true] {
        let mut canvas = picture(tracked);
        let mut encoder = Encoder::default();
        encoder.encode_tracked(&mut canvas, &mut blank(), 0, 0);
        // A frame that cuts the canvas off.
        let mut narrow = marked(COLS - 1, ROWS);
        encoder.encode_over(&mut canvas, &mut narrow, &[]);
        assert!(narrow.cells().all(|c| c != MARK), "tracked {tracked}");
        // Another size, black as the new memory is: no cell of it draws differently.
        let mut black = Canvas::new(16, 8);
        let mut held = marked(8, 2);
        encoder.encode_over(&mut black, &mut held, &[]);
        assert!(held.cells().all(|c| c != MARK), "tracked {tracked}");
    }
}

#[test]
fn sparse_changes_and_old_text_across_words_match_a_full_encode() {
    for cols in [520, 521] {
        let mut canvas = Canvas::new(2 * i32::from(cols) + 1, 13);
        canvas.track();
        let (mut over, mut all) = (Encoder::default(), Encoder::default());
        let (mut held, mut full) = (marked(cols, 3), marked(cols, 3));
        over.encode_over(&mut canvas, &mut held, &[]);
        all.encode(&canvas, &mut full, 0, 0);
        assert_eq!(held, full);

        let text = [
            text_at(0, 0),
            text_at(256, 0),
            text_at(257, 0),
            text_at(240, 1),
            text_at(255, 2),
            text_at(cols - 1, 2),
        ];
        for t in text {
            held.set(t.col, t.row, MARK);
        }
        for (col, row) in [(0, 0), (239, 1), (240, 1), (244, 1), (cols - 1, 1)] {
            canvas.set(2 * i32::from(col), 4 * row, LIGHT);
        }
        // This space takes the foreground of the changed cell in the first block.
        canvas.rect((1036, 0), (1037, 3), Rgb::new(10, 20, 30), 256);
        canvas.set(2 * i32::from(cols), 3, LIGHT);
        canvas.set(0, 12, LIGHT);
        over.encode_over(&mut canvas, &mut held, &text);
        all.encode(&canvas, &mut full, 0, 0);
        assert_eq!(held, full);
    }
}

#[test]
fn each_byte_of_the_cell_key_can_change_the_drawing() {
    let channels = [
        Rgb::new(255, 0, 0),
        Rgb::new(0, 255, 0),
        Rgb::new(0, 0, 255),
    ];
    for byte in 0..24 {
        let mut rows = [[DARK; 2]; 4];
        rows[byte / 6][byte / 3 % 2] = channels[byte % 3];
        let [a, b, c, d] = &rows;
        let (mut key, mut drawing, mut pen) = (Key::default(), Held::default(), None);
        assert_eq!(
            settle(&mut key, &mut drawing, &mut pen, [a, b, c, d]),
            MOVED | REDRAWN
        );
        let mut want = Key::default();
        want[byte / 6][byte % 6] = 255;
        assert_eq!(key, want);
        assert_eq!(pen, Some((drawing.fg, drawing.bg)));
        assert_eq!(settle(&mut key, &mut drawing, &mut None, [a, b, c, d]), 0);
    }
}
