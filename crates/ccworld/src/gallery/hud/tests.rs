//! Tests for the heads-up display's gallery entries.

use super::*;
use crate::ui::text::Tone;
use ccworld_term::Cell;

fn at(f: &RgbFrame, x: u16, y: u16) -> Rgb {
    f.px[usize::from(y) * usize::from(f.width) + usize::from(x)]
}

/// True when any pixel of the top cell row has the colour of `tone`.
fn top_row_has(f: &RgbFrame, tone: Tone) -> bool {
    let want = tone_rgb(tone);
    (0..CELL.1).any(|y| (0..f.width).any(|x| at(f, x, y) == want))
}

#[test]
fn no_nul_reaches_the_frame() {
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    grid.put(3, 5, &[("名前x".to_string(), Tone::Bright)]);
    assert_eq!(grid.get(4, 5).map(|c| c.0), Some(COVERED));
    let frame = to_frame(&grid);
    assert_eq!(frame.get(4, 5), Some(Cell::Covered));
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            if let Some(Cell::Glyph { ch, .. }) = frame.get(col, row) {
                assert_ne!(ch, COVERED, "NUL glyph at ({col},{row})");
            }
        }
    }
    assert!(matches!(
        frame.get(3, 5),
        Some(Cell::Glyph { ch: '名', style }) if style.bold && style.fg == tone_rgb(Tone::Bright)
    ));
    assert!(matches!(
        frame.get(5, 5),
        Some(Cell::Glyph { ch: '前', .. })
    ));
}

#[test]
fn the_hud_frames_are_whole_distinct_pictures() {
    for (frames, count) in [(event_frames(), 8), (rename_frames(), 8)] {
        assert_eq!(frames.len(), count);
        for f in &frames {
            assert_eq!((f.width, f.height), (MIN_COLS * CELL.0, MIN_ROWS * CELL.1));
        }
        for pair in frames.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }
}

#[test]
fn the_top_bar_events_show_in_their_colours() {
    let f = event_frames();
    let alert: Vec<bool> = f.iter().map(|f| top_row_has(f, Tone::Alert)).collect();
    // Blocked counts and the notice are alert; the calm frames are not.
    assert_eq!(alert, [false, true, true, true, true, true, false, false]);
    assert!(top_row_has(&f[7], Tone::Danger));
    assert!(!top_row_has(&f[6], Tone::Danger));
}

#[test]
fn the_rename_frames_end_with_the_new_name() {
    let f = rename_frames();
    // The title row (cell row 37) differs only after the save, where the name changes.
    let row_px = |f: &RgbFrame| -> Vec<Rgb> {
        let y0 = 37 * CELL.1;
        (0..CELL.1 * 3)
            .flat_map(|dy| (0..f.width).map(move |x| (x, y0 + dy)))
            .map(|(x, y)| at(f, x, y))
            .collect()
    };
    assert_eq!(
        row_px(&f[2])[..usize::from(f[2].width) * 9],
        row_px(&f[3])[..usize::from(f[2].width) * 9]
    );
    assert_ne!(row_px(&f[5]), row_px(&f[6]));
}

#[test]
fn the_entries_are_registered() {
    let names: Vec<&str> = entries().iter().map(|e| e.name).collect();
    assert_eq!(names, ["hud-events", "panel-rename"]);
    let all = crate::gallery::registry();
    assert!(all.iter().any(|e| e.name == "hud-events"));
    assert!(all.iter().any(|e| e.name == "panel-rename"));
}

#[test]
fn the_sessions_and_the_view_carry_their_numbers() {
    let b = blocked(0, "api", "npm test");
    assert_eq!(
        b.activity,
        Activity::Blocked {
            reason: BlockReason::Permission {
                tool: "Bash".to_string()
            },
            since_ms: 1_700_006_395_000,
        }
    );
    assert_eq!(b.turn_started_ms, Some(1_700_006_210_000));
    assert_eq!(b.doing.as_deref(), Some("npm test"));
    let w = working(1, "web", 41);
    assert_eq!(w.tokens_per_sec, 41);
    assert_eq!(w.turn_started_ms, Some(1_700_006_210_000));
    let v = view_of(vec![b, w], false);
    assert_eq!(v.total, 2);
    let five = v.usage.unwrap().five_hour.unwrap();
    assert_eq!((five.used_pct, five.resets_at_s), (61, 1_700_013_600));
    assert_eq!(view_of(Vec::new(), true).plan_limit.unwrap().window, "5h");
}
