//! Tests of leaving text alone where the picture under it did not change: a frame that holds the
//! text and a frame that writes it in full must come out the same, and the first must write
//! nothing it need not.

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::super::{Encoder, Over, TextCell, overlay_sampled_text, overlay_text};
use crate::world::canvas::Canvas;

const COLS: u16 = 8;
const ROWS: u16 = 3;
const DARK: Rgb = Rgb::new(0, 0, 0);
const GREY: Rgb = Rgb::new(50, 50, 50);
const DIMMER: Rgb = Rgb::new(49, 49, 49);
const LIGHT: Rgb = Rgb::new(200, 200, 200);

/// A cell no encoding or overlay gives, put where the frame is to show it was not written.
const SENTINEL: Cell = Cell::Glyph {
    ch: '#',
    style: Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(3, 2, 1),
        bold: false,
    },
};

/// Dark upper halves over grey lower ones, with one grey pixel of cell (1, 0) a shade dimmer: its
/// grey group adds up to 199, which a pixel more brings over a step of the backing without the
/// cell drawing any differently.
fn picture(width: i32, height: i32) -> Canvas {
    let mut canvas = Canvas::new(width, height);
    canvas.track();
    for y in 0..height {
        for x in 0..width {
            canvas.set(x, y, if y % 4 < 2 { DARK } else { GREY });
        }
    }
    canvas.set(2, 3, DIMMER);
    canvas
}

fn text_at(col: u16, row: u16, ch: char) -> TextCell {
    TextCell {
        col,
        row,
        ch,
        fg: LIGHT,
        bold: false,
    }
}

/// Two encoders with one history, one holding the text and one writing it in full, each with its
/// own frame and canvas.
struct Pair {
    canvas: [Canvas; 2],
    encoder: [Encoder; 2],
    frame: [Frame; 2],
}

impl Pair {
    /// Both encode the canvas `make` gives into a frame of `cols` x `rows` and lay `text` over it.
    fn start(make: impl Fn() -> Canvas, (cols, rows): (u16, u16), text: &[TextCell]) -> Pair {
        let mut pair = Pair {
            canvas: [make(), make()],
            encoder: [Encoder::default(), Encoder::default()],
            frame: [
                Frame::new(cols, rows, Cell::Covered),
                Frame::new(cols, rows, Cell::Covered),
            ],
        };
        for i in 0..2 {
            let (canvas, frame) = (&mut pair.canvas[i], &mut pair.frame[i]);
            pair.encoder[i].encode_tracked(canvas, frame, 0, 0);
            overlay_text(frame, canvas, text);
        }
        pair
    }

    /// Paints with `edit` and shows `text`, which is the last frame's, in both frames: the
    /// second writes all of it.
    fn step(&mut self, edit: impl Fn(&mut Canvas), text: &[TextCell]) {
        for canvas in &mut self.canvas {
            edit(canvas);
        }
        let [held, full] = &mut self.encoder;
        let [held_canvas, full_canvas] = &mut self.canvas;
        let [held_frame, full_frame] = &mut self.frame;
        held.encode_sampled(held_canvas, held_frame, Some(Over::new(text, true)), None);
        held.overlay_held(held_frame, held_canvas, text, None);
        full.encode_sampled(full_canvas, full_frame, Some(Over::new(text, false)), None);
        overlay_sampled_text(full_frame, full_canvas, text, None);
    }

    /// Puts the sentinel in both frames at each of `cells`.
    fn mark(&mut self, cells: &[(u16, u16)]) {
        for &(col, row) in cells {
            for frame in &mut self.frame {
                frame.set(col, row, SENTINEL);
            }
        }
    }

    /// The cell of the held frame and of the one written in full.
    fn cell(&self, col: u16, row: u16) -> (Option<Cell>, Option<Cell>) {
        (self.frame[0].get(col, row), self.frame[1].get(col, row))
    }

    /// Asserts that the held frame still has the sentinel at each of `left`, and that the frame
    /// written in full has none there, and that every other cell is the same in both.
    fn assert_left(&self, left: &[(u16, u16)]) {
        for row in 0..self.frame[0].rows() {
            for col in 0..self.frame[0].cols() {
                let (held, full) = self.cell(col, row);
                if left.contains(&(col, row)) {
                    assert_eq!(held, Some(SENTINEL), "{col},{row} was written");
                    assert_ne!(full, Some(SENTINEL), "{col},{row} is not written in full");
                } else {
                    assert_eq!(held, full, "{col},{row}");
                }
            }
        }
    }
}

fn pair(text: &[TextCell]) -> Pair {
    Pair::start(|| picture(16, 12), (COLS, ROWS), text)
}

#[test]
fn text_over_pixels_that_did_not_change_is_not_written() {
    let text = [text_at(1, 0, 'a'), text_at(5, 1, 'b')];
    let mut pair = pair(&text);
    // A glyph, a cell of its block, and a glyph of another block.
    pair.mark(&[(1, 0), (0, 0), (5, 1)]);
    pair.step(|_| {}, &text);
    assert_eq!(pair.encoder[0].written, Vec::new());
    pair.assert_left(&[(1, 0), (0, 0), (5, 1)]);
}

#[test]
fn a_change_of_pixels_that_keeps_the_glyph_writes_the_text_over_it_again() {
    let text = [text_at(1, 0, 'a'), text_at(5, 1, 'b')];
    let mut pair = pair(&text);
    let before = pair.frame[0].get(1, 0);
    // The one dimmer pixel of cell (1, 0) joins the rest of its group.
    pair.mark(&[(5, 1)]);
    pair.step(|canvas| canvas.set(2, 3, GREY), &text);
    assert_ne!(pair.frame[0].get(1, 0), before, "the backing moved");
    assert_eq!(pair.encoder[0].written, [(0, 0)]);
    pair.assert_left(&[(5, 1)]);
}

#[test]
fn a_block_without_text_that_redraws_is_written_and_the_text_left_be() {
    let text = [text_at(1, 0, 'a'), text_at(5, 1, 'b')];
    let mut pair = pair(&text);
    pair.mark(&[(1, 0), (5, 1)]);
    // Cells (4, 2) and (5, 2), under no text.
    pair.step(|canvas| canvas.rect((8, 8), (11, 11), LIGHT, 256), &text);
    assert_eq!(pair.encoder[0].written, Vec::new());
    assert_ne!(
        pair.frame[0].get(4, 2),
        pair.frame[0].get(0, 2),
        "it redrew"
    );
    pair.assert_left(&[(1, 0), (5, 1)]);
}

#[test]
fn only_the_text_in_blocks_that_changed_is_written_among_many() {
    let text =
        [(1, 0), (5, 0), (1, 1), (5, 1), (1, 2), (5, 2)].map(|(col, row)| text_at(col, row, 'a'));
    let mut pair = pair(&text);
    pair.mark(&[(1, 0), (5, 0), (1, 1), (5, 1), (1, 2), (5, 2)]);
    pair.step(
        |canvas| {
            canvas.rect((10, 0), (11, 3), LIGHT, 256);
            canvas.rect((2, 8), (3, 11), LIGHT, 256);
        },
        &text,
    );
    assert_eq!(pair.encoder[0].written, [(0, 1), (2, 0)]);
    pair.assert_left(&[(1, 0), (1, 1), (5, 1), (5, 2)]);
}

#[test]
fn a_wide_glyph_is_written_again_when_the_block_of_its_second_cell_is() {
    // A wide char in the last cell of a block, and the cell it covers in the next.
    let text = [text_at(3, 0, '港'), text_at(4, 0, '\0')];
    let mut pair = pair(&text);
    let sentinel_at = [(3, 0), (6, 0)];
    pair.mark(&sentinel_at);
    // Cell (4, 0) draws differently; cell (3, 0) does not.
    pair.step(|canvas| canvas.rect((8, 0), (9, 3), LIGHT, 256), &text);
    assert_eq!(pair.encoder[0].written, [(0, 1)]);
    assert_eq!(pair.frame[0].get(4, 0), Some(Cell::Covered));
    // Cell (6, 0) is in the written block and not under text.
    pair.assert_left(&[]);
}

#[test]
fn a_wide_glyph_whose_blocks_did_not_change_is_left_be() {
    let text = [text_at(3, 0, '港'), text_at(4, 0, '\0')];
    let mut pair = pair(&text);
    pair.mark(&[(3, 0), (4, 0)]);
    pair.step(|_| {}, &text);
    assert_eq!(pair.encoder[0].written, Vec::new());
    pair.assert_left(&[(3, 0), (4, 0)]);
}

#[test]
fn text_beyond_the_cells_the_encoder_walks_is_always_written() {
    // A canvas with a partial cell row at the bottom and a frame wider than it.
    let text = [text_at(0, 2, 'a'), text_at(9, 1, 'b'), text_at(1, 0, 'c')];
    let mut pair = Pair::start(|| picture(16, 10), (COLS + 2, ROWS), &text);
    pair.mark(&[(0, 2), (9, 1), (1, 0)]);
    // A pixel of the last two rows of pixels, which no cell the encoder walks has.
    pair.step(|canvas| canvas.set(0, 9, LIGHT), &text);
    assert_eq!(pair.encoder[0].written, Vec::new());
    pair.assert_left(&[(1, 0)]);
    assert_ne!(pair.frame[0].get(0, 2), pair.frame[0].get(0, 1));
}

#[test]
fn text_that_is_not_the_last_frames_is_all_written() {
    let text = [text_at(1, 0, 'a'), text_at(5, 1, 'b')];
    let mut pair = pair(&text);
    pair.mark(&[(1, 0), (5, 1)]);
    let [held, _] = &mut pair.encoder;
    let [canvas, _] = &mut pair.canvas;
    let [frame, _] = &mut pair.frame;
    held.encode_sampled(canvas, frame, Some(Over::new(&text, false)), None);
    held.overlay_held(frame, canvas, &text, None);
    assert_eq!(held.written, Vec::new());
    for t in &text {
        assert!(matches!(frame.get(t.col, t.row), Some(Cell::Glyph { ch, .. }) if ch == t.ch));
    }
}

#[test]
fn a_canvas_of_another_size_writes_all_its_text() {
    let text = [text_at(1, 0, 'a'), text_at(5, 1, 'b')];
    let mut pair = pair(&text);
    for i in 0..2 {
        pair.canvas[i] = picture(18, 12);
        pair.frame[i] = Frame::new(COLS + 1, ROWS, SENTINEL);
    }
    pair.step(|_| {}, &text);
    pair.assert_left(&[]);
    assert!(
        matches!(pair.frame[0].get(5, 1), Some(Cell::Glyph { ch: 'b', .. })),
        "{:?}",
        pair.frame[0].get(5, 1)
    );
}
