//! Tests of composing into the frame composed last: it must give, cell for cell, what a new
//! frame gives, whatever lies between the two composes (docs/decisions/0155).

use ccworld_term::Style;

use super::*;
use crate::world::snowfall::Snow;

/// A window below the size from which a scene notes what it writes, and one above it.
const SIZES: [(u16, u16); 2] = [(136, 40), (300, 100)];

/// A cell no compose gives, with a char that lives in its word or not.
fn mark(ch: char) -> Cell {
    let style = Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(3, 2, 1),
        bold: false,
    };
    Cell::Glyph { ch, style }
}

/// Two composers with one history: one composes into the frame it composed last, the other
/// into a new one every time.
struct Twins {
    held: Composer,
    new: Composer,
    size: (u16, u16),
    t_ms: u64,
    shown: Option<Frame>,
}

impl Twins {
    fn at(size: (u16, u16)) -> Twins {
        Twins {
            held: Composer::new(),
            new: Composer::new(),
            size,
            t_ms: T0,
            shown: None,
        }
    }

    fn both(&mut self, what: impl Fn(&mut Composer)) {
        what(&mut self.held);
        what(&mut self.new);
    }

    /// Two ticks of `v`, each a whole compose and the snow frame after it.
    fn run(&mut self, v: &FleetView) {
        for _ in 0..2 {
            self.t_ms += 200;
            let input = ComposeInput {
                t_ms: self.t_ms,
                now_ms: NOW_MS + self.t_ms,
                ..input(v, None)
            };
            let (cols, rows) = self.size;
            let held = self.shown.take();
            let mut a = self
                .held
                .compose_snowed_into(&input, self.t_ms, cols, rows, held);
            let mut b = self.new.compose(&input, cols, rows);
            let at = (self.size, self.t_ms);
            assert!(a == b, "{at:?}: the whole frame differs");
            let cells = self.held.snow_frame(self.t_ms + 100, &mut a);
            assert_eq!(cells, self.new.snow_frame(self.t_ms + 100, &mut b));
            assert!(a == b, "{at:?}: the snow frame differs");
            self.shown = Some(a);
        }
    }
}

#[test]
fn a_frame_composed_into_again_is_what_a_new_one_would_be() {
    // Wide chars that fit their word, so that the frame is still composed into.
    let wide = view(vec![
        session("s1", "あいうえおかき", blocked(40)),
        session("s2", "web", Activity::Working),
    ]);
    let far = view(vec![session("s3", "港の船", Activity::Working)]);
    for size in SIZES {
        let mut twins = Twins::at(size);
        twins.run(&two());
        twins.run(&wide);
        // Labels move and go as a ship sails off.
        twins.run(&view(vec![session("s1", "a", blocked(40))]));
        twins.run(&view(vec![]));
        twins.both(|c| c.say_keeper(Some("pick a ship with the arrow keys".to_owned())));
        twins.run(&two());
        twins.both(|c| c.say_keeper(None));
        twins.both(|c| c.select_lighthouse(true));
        twins.run(&two());
        twins.both(|c| c.select_lighthouse(false));
        let t_ms = twins.t_ms;
        twins.both(|c| c.press_lighthouse(t_ms));
        twins.run(&two());
        for snow in [Snow::Off, Snow::Heavy] {
            twins.both(|c| c.set_snow(snow));
            twins.run(&two());
        }
        // Chars kept out of their words, then plain ones again.
        twins.run(&far);
        twins.run(&two());
        for other in [(100, 30), (150, 45), size] {
            twins.size = other;
            twins.run(&two());
        }
    }
}

#[test]
fn a_cell_that_draws_as_before_is_not_written_again() {
    let v = view(vec![]);
    for (cols, rows) in SIZES {
        let mut composer = Composer::new();
        composer.set_snow(Snow::Off);
        let mut frame = composer.compose(&input(&v, None), cols, rows);
        // Open sea: no label comes near it.
        let mut text = composer.snowing.text().iter();
        assert!(!text.any(|t| t.row == 10 && t.col < 4), "{cols} x {rows}");
        frame.set(0, 10, mark('#'));
        let again = composer.compose_snowed_into(&input(&v, None), T0, cols, rows, Some(frame));
        assert_eq!(again.get(0, 10), Some(mark('#')), "{cols} x {rows}");
    }
}

#[test]
fn a_frame_of_another_size_or_with_a_char_out_of_its_word_is_not_composed_into() {
    let v = two();
    let (cols, rows) = SIZES[0];
    let mut composer = Composer::new();
    composer.set_snow(Snow::Off);
    let want = composer.compose(&input(&v, None), cols, rows);
    for other in [
        Frame::new(cols + 1, rows, mark('#')),
        Frame::new(cols, rows + 1, mark('#')),
        Frame::new(cols, rows, mark('港')),
    ] {
        let got = composer.compose_snowed_into(&input(&v, None), T0, cols, rows, Some(other));
        assert!(got == want, "not what a blank frame gives");
    }
}
