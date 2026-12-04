//! The diff tests' view of `testutil::Screen`, kitty's screen as ccworld's output leaves it: a
//! screen is its cells, and each play starts with the cursor at the top left and no style set.
//! Also the checks this model once made with assertions of its own, now the strict model's
//! errors: one char per enlarged write, no raw control char, only the SGR shapes the diff
//! writes, no write outside the screen and no wide char split at the right edge.

use super::{A, sgr_of};
use crate::testutil::{self, Shown};

pub(super) type Screen = Vec<Shown>;

/// Plays `out` onto `screen`, `cols` wide, the way kitty would.
pub(super) fn play(screen: &mut Screen, cols: usize, out: &str) {
    let mut model = testutil::Screen::from_cells(cols, std::mem::take(screen));
    model.play(out.as_bytes());
    *screen = model.cells().to_vec();
}

/// How many cells `ch` takes in the model.
pub(super) fn cells(ch: char) -> usize {
    testutil::width(ch)
}

/// What the model says about `out` on a fresh 6 x 2 screen.
fn error(out: &str) -> String {
    testutil::Screen::new(6, 2)
        .try_play(out.as_bytes())
        .unwrap_err()
}

#[test]
fn an_enlarged_write_carries_exactly_one_char() {
    assert_eq!(error("\x1b]66;s=2;XY\x07"), "unknown OSC 66 text \"XY\"");
    assert_eq!(error("\x1b]66;s=2;\x07"), "unknown OSC 66 text \"\"");
}

#[test]
fn a_raw_control_char_is_an_error() {
    assert_eq!(error("\r"), "raw control char '\\r'");
    assert_eq!(error("\u{9b}"), "raw control char '\\u{9b}'");
}

#[test]
fn an_sgr_needs_24_bit_colours_and_a_partial_one_a_style_to_change() {
    assert_eq!(
        error("\x1b[22;38;2;1;2;3m"),
        "partial SGR \"22;38;2;1;2;3\" before any style"
    );
    let cases = [
        "22;38;5;1;2;3;48;2;4;5;6",
        "22;37;2;1;2;3;48;2;4;5;6",
        "3;38;2;1;2;3;48;2;4;5;6",
        "22;38;2;256;2;3;48;2;4;5;6",
    ];
    for params in cases {
        let want = format!("unknown SGR \"{params}\"");
        assert_eq!(error(&format!("\x1b[{params}m")), want);
    }
}

#[test]
fn an_sgr_needs_a_24_bit_background() {
    for params in ["22;38;2;1;2;3;48;5;4;5;6", "22;38;2;1;2;3;47;2;4;5;6"] {
        let want = format!("unknown SGR \"{params}\"");
        assert_eq!(error(&format!("\x1b[{params}m")), want);
    }
}

#[test]
fn a_write_outside_the_screen_is_an_error() {
    let s = sgr_of(A);
    let past = "write outside the screen at row 1 col 7";
    assert_eq!(error(&format!("\x1b[1;6H{s}ab")), past);
    assert_eq!(error(&format!("\x1b[1;6H{s}\x1b]66;s=1;X\x07y")), past);
}

#[test]
fn a_wide_char_may_not_split_at_the_edge_but_a_big_one_may_hang_off_it() {
    let s = sgr_of(A);
    assert_eq!(error(&format!("\x1b[1;6H{s}雪")), "'雪' split at the edge");
    let mut screen = testutil::Screen::new(3, 2);
    screen.play(format!("\x1b[1;2H{s}\x1b]66;s=3;X\x07").as_bytes());
    assert_eq!(screen.cells().iter().filter(|c| c.is_some()).count(), 4);
    assert_eq!(screen.cells()[5], Some(('X', A, 1)));
}
