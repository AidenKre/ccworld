//! Tests that the text layer a composer keeps between frames gives the cells a fresh one would.

use super::*;
use crate::ui::compose::parts::text_cells;

/// The cells of a grid the way a scan of all of them lists them, as the picture draws them.
fn scanned(g: &TextGrid) -> Vec<TextCell> {
    let mut out = Vec::new();
    for row in 0..g.rows() {
        for col in 0..g.cols() {
            if let Some((ch, tone)) = g.get(col, row) {
                out.push(TextCell {
                    col,
                    row,
                    ch,
                    fg: tone_rgb(tone),
                    bold: tone.is_bold(),
                });
            }
        }
    }
    out
}

#[test]
fn text_cells_replace_what_the_buffer_held_and_keep_its_memory() {
    let mut g = TextGrid::new(MIN_COLS, MIN_ROWS);
    g.put(4, 2, &[("ab".to_string(), Tone::Alert)]);
    g.put(0, 9, &[("船".to_string(), Tone::Dim)]);
    g.reserve(100, 30);
    let mut out = Vec::with_capacity(64);
    out.extend(scanned(&g).into_iter().rev().chain(scanned(&g)));
    let at = out.as_ptr();
    text_cells(&g, &mut out);
    assert_eq!(out, scanned(&g));
    assert_eq!(
        out.len(),
        5,
        "two letters, a wide char and its cover, one reserved"
    );
    assert_eq!(out.as_ptr(), at, "the buffer is not allocated again");
    assert!(out[0].bold == Tone::Alert.is_bold() && out[0].fg == tone_rgb(Tone::Alert));
    g.reset(MIN_COLS, MIN_ROWS);
    text_cells(&g, &mut out);
    assert_eq!(out, Vec::new());
}

#[test]
fn the_text_a_composer_keeps_is_the_text_a_fresh_composer_draws_at_every_step() {
    let v = two();
    let mut kept = warmed(&v);
    let steps: [(Option<&str>, (u16, u16)); 7] = [
        (None, (136, 40)),
        (Some("s1"), (136, 40)),
        (Some("s2"), (204, 60)),
        (None, (204, 60)),
        (Some("s1"), (136, 40)),
        (Some("s2"), (170, 50)),
        (None, (136, 40)),
    ];
    for (n, (selected, (cols, rows))) in steps.into_iter().enumerate() {
        kept.compose(&input(&v, selected), cols, rows);
        let mut fresh = warmed(&v);
        fresh.compose(&input(&v, selected), cols, rows);
        assert_eq!(kept.text_grid.cols(), cols, "step {n}");
        assert_eq!(kept.snowing.text(), scanned(&kept.text_grid), "step {n}");
        assert_eq!(kept.snowing.text(), fresh.snowing.text(), "step {n}");
        assert!(kept.snowing.text().len() > 20, "step {n} shows its labels");
    }
}
