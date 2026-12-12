//! Tests of the snow in the composed frame: it lies under the text.

use crate::ui::text::LocalTime;
use ccworld_term::{Cell, Frame};

use super::{ComposeInput, Composer};
use crate::bench::synthetic_fleet;
use crate::prefs::SeaIce;
use crate::world::snowfall::Snow;

/// Six frames of a small harbour from a composer told `snow`, or told nothing.
fn frames(snow: Option<Snow>) -> Vec<Frame> {
    let view = synthetic_fleet(1_700_000_000_000);
    let mut composer = Composer::new();
    if let Some(snow) = snow {
        composer.set_snow(snow);
    }
    (0..6)
        .map(|i| {
            let t_ms = 8_000 + i * 200;
            let input = ComposeInput {
                view: &view,
                selected: None,
                rename: None,
                notices: &[],
                now_ms: 1_700_000_000_000 + t_ms,
                local: LocalTime::utc(),
                t_ms,
                sea_ice: SeaIce::Auto,
                ice_start: 0,
            };
            composer.compose(&input, 136, 40)
        })
        .collect()
}

#[test]
fn normal_snow_is_what_a_composer_has_untold() {
    assert_eq!(frames(Some(Snow::Normal)), frames(None));
    assert_ne!(frames(Some(Snow::Off)), frames(None));
}

#[test]
fn a_flake_under_a_letter_changes_only_the_cells_background() {
    let (off, normal) = (frames(Some(Snow::Off)), frames(Some(Snow::Normal)));
    let (mut letters, mut behind) = (0, 0);
    for (a, b) in off.iter().zip(&normal) {
        for row in 0..40 {
            for col in 0..136 {
                let Some(Cell::Glyph { ch, style }) = a.get(col, row) else {
                    continue;
                };
                if !ch.is_ascii_alphanumeric() {
                    continue;
                }
                let Some(Cell::Glyph {
                    ch: over,
                    style: under,
                }) = b.get(col, row)
                else {
                    panic!("no letter at {col},{row} with snow");
                };
                assert_eq!((over, under.fg, under.bold), (ch, style.fg, style.bold));
                letters += 1;
                behind += u32::from(under.bg != style.bg);
            }
        }
    }
    assert!(letters > 100, "{letters}");
    assert!(behind > 0, "no flake fell behind any letter");
}
