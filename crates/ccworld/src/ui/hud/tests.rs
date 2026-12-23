//! Tests for the heads-up display.

use super::*;
use crate::model::types::{Activity, BlockReason, Usage, UsageWindow};
use crate::ui::labels::{COVERED, MIN_COLS, MIN_ROWS};
use crate::ui::text::LocalTime;

const NOW_MS: u64 = 1_700_006_400_000;

fn session(name: &str, activity: Activity) -> Session {
    Session {
        id: "s1".into(),
        pid: 1,
        cwd: "x".into(),
        name: name.into(),
        activity,
        model: Some("opus".into()),
        branch: Some("main".into()),
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: Some(12),
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

fn blocked_session() -> Session {
    let mut s = session(
        "api-server",
        Activity::Blocked {
            reason: BlockReason::Permission {
                tool: "Bash".into(),
            },
            since_ms: NOW_MS - 5000,
        },
    );
    s.doing = Some("npm test".into());
    s
}

fn view_of(ships: Vec<Session>) -> FleetView {
    FleetView {
        total: ships.len(),
        ships,
        usage: Some(Usage {
            five_hour: Some(UsageWindow {
                used_pct: 61,
                resets_at_s: 1_700_013_600,
            }),
            seven_day: None,
        }),
        ..FleetView::default()
    }
}

fn draw(
    view: &FleetView,
    selected: Option<&Session>,
    rename: Option<&RenameState>,
    notices: &[String],
) -> TextGrid {
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    draw_on(&mut grid, view, selected, rename, notices);
    grid
}

fn draw_on(
    grid: &mut TextGrid,
    view: &FleetView,
    selected: Option<&Session>,
    rename: Option<&RenameState>,
    notices: &[String],
) {
    let hud = Hud {
        view,
        selected,
        rename,
        notices,
        now_ms: NOW_MS,
        local: LocalTime::utc(),
    };
    draw_hud(grid, &hud);
}

/// The row as text, an empty cell as `.` and the cell under a wide char skipped.
fn row_text(grid: &TextGrid, row: u16) -> String {
    (0..grid.cols())
        .filter_map(|c| match grid.get(c, row) {
            Some((COVERED, _)) => None,
            Some((ch, _)) => Some(ch),
            None => Some('.'),
        })
        .collect()
}

fn ch_at(grid: &TextGrid, col: u16, row: u16) -> Option<char> {
    grid.get(col, row).map(|(c, _)| c)
}

fn tone_at(grid: &TextGrid, col: u16, row: u16) -> Option<Tone> {
    grid.get(col, row).map(|(_, t)| t)
}

fn blocked_grid() -> TextGrid {
    let s = blocked_session();
    draw(&view_of(vec![s.clone()]), Some(&s), None, &[])
}

#[test]
fn a_blocked_selection_fills_the_panel() {
    let grid = blocked_grid();
    let r37 = row_text(&grid, 37);
    assert!(r37.starts_with("╭─ api-server ── wants "), "{r37}");
    assert_eq!(ch_at(&grid, 135, 37), Some('╮'));
    let r38 = row_text(&grid, 38);
    assert!(r38.starts_with("│ "), "{r38}");
    assert!(r38.contains("main · opus · 12% of usage"), "{r38}");
    assert!(r38.ends_with("Enter: switch to it │"), "{r38}");
    assert_eq!(ch_at(&grid, 135, 38), Some('│'));
    assert_eq!(ch_at(&grid, 0, 38), Some('│'));
    assert_eq!(ch_at(&grid, 135, 39), Some('╯'));
    assert_eq!(ch_at(&grid, 0, 39), Some('╰'));
}

#[test]
fn panel_rows_have_every_cell_filled() {
    let grid = blocked_grid();
    for row in 37..40 {
        for col in 0..MIN_COLS {
            assert!(grid.get(col, row).is_some(), "({col},{row}) empty");
        }
    }
}

#[test]
fn the_key_hint_is_centred_on_the_bottom_border() {
    let grid = blocked_grid();
    let r39 = row_text(&grid, 39);
    assert!(r39.contains(KEYS_HINT));
    let left = r39.chars().take_while(|&c| c == '╰' || c == '─').count();
    let right = r39
        .chars()
        .rev()
        .take_while(|&c| c == '╯' || c == '─')
        .count();
    assert_eq!(left + KEYS_HINT.chars().count() + 2 + right, 136);
    // One space and the corner on each side are part of the surround.
    assert!(left.abs_diff(right) <= 1, "{left} vs {right}: {r39}");
    assert!(left > 10 && right > 10);
    assert!(r39.starts_with("╰─"));
    assert!(r39.ends_with("─╯"));
}

#[test]
fn rename_shows_the_buffer_and_the_hint() {
    let s = blocked_session();
    let mut r = RenameState::new("s1", "");
    r.buffer = "deploy".into();
    let grid = draw(&view_of(vec![s.clone()]), Some(&s), Some(&r), &[]);
    let r38 = row_text(&grid, 38);
    assert!(
        r38.starts_with("│ rename api-server: deploy\u{258F}"),
        "{r38}"
    );
    assert!(r38.ends_with("Enter save · Esc cancel │"), "{r38}");
    assert!(!r38.contains("switch to it"));
    assert_eq!(ch_at(&grid, 135, 38), Some('│'));
}

#[test]
fn rename_without_a_selection_names_the_id() {
    let r = RenameState::new("ghost", "x");
    let grid = draw(&FleetView::default(), None, Some(&r), &[]);
    assert!(row_text(&grid, 38).starts_with("│ rename ghost: x\u{258F}"));
}

#[test]
fn no_selection_shows_the_empty_fleet_text() {
    let grid = draw(&FleetView::default(), None, None, &[]);
    assert!(row_text(&grid, 37).starts_with("╭─ ccworld ──"));
    assert!(row_text(&grid, 38).starts_with("│ no Claude Code sessions running"));
    assert!(!row_text(&grid, 38).contains("Enter"));
    assert_eq!(ch_at(&grid, 135, 37), Some('╮'));
    assert_eq!(ch_at(&grid, 135, 38), Some('│'));
    assert_eq!(tone_at(&grid, 3, 37), Some(Tone::Bright));
}

#[test]
fn the_top_bar_starts_at_column_one() {
    let grid = draw(&FleetView::default(), None, None, &[]);
    assert_eq!(grid.get(0, 0), None);
    assert!(row_text(&grid, 0).starts_with(".usage unknown"));
}

#[test]
fn a_notice_ends_at_column_134() {
    let notices = ["no hooks: run ccworld setup".to_string()];
    let grid = draw(&FleetView::default(), None, None, &notices);
    let r0 = row_text(&grid, 0);
    let text = "no hooks: run ccworld setup";
    assert!(r0.ends_with(&format!("{text}.")), "{r0}");
    assert_eq!(ch_at(&grid, 134, 0), Some('p'));
    assert_eq!(grid.get(135, 0), None);
    let start = 135 - u16::try_from(text.len()).unwrap();
    assert_eq!(tone_at(&grid, start, 0), Some(Tone::Alert));
    assert_eq!(tone_at(&grid, 134, 0), Some(Tone::Alert));
}

#[test]
fn several_notices_are_joined_and_blank_ones_skipped() {
    let notices = ["a".to_string(), "\u{7}".to_string(), "b".to_string()];
    let grid = draw(&FleetView::default(), None, None, &notices);
    assert!(row_text(&grid, 0).ends_with("a · b."));
}

#[test]
fn a_notice_too_long_is_cut_with_an_ellipsis() {
    let notices = ["x".repeat(300)];
    let grid = draw(&FleetView::default(), None, None, &notices);
    let r0 = row_text(&grid, 0);
    assert!(r0.ends_with("…."), "{r0}");
    assert_eq!(ch_at(&grid, 134, 0), Some('…'));
    let bar_end = row_text(&draw(&FleetView::default(), None, None, &[]), 0)
        .trim_end_matches('.')
        .chars()
        .count();
    let first_x = (0..MIN_COLS)
        .find(|&c| ch_at(&grid, c, 0) == Some('x'))
        .unwrap();
    assert!(usize::from(first_x) >= bar_end + 3);
}

#[test]
fn the_notice_is_dropped_below_twelve_columns() {
    assert_eq!(place_notice(121, 135, "hello"), None);
    assert_eq!(place_notice(120, 135, "hello"), Some((130, "hello".into())));
    let (start, text) = place_notice(120, 135, "0123456789abcdef").unwrap();
    assert_eq!(text, "0123456789a…");
    assert_eq!(start, 123);
    assert_eq!(place_notice(130, 135, "x"), None);
    assert_eq!(place_notice(200, 135, "x"), None);
}

#[test]
fn rows_between_the_bar_and_the_panel_are_untouched() {
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    for row in 1..37 {
        grid.put(0, row, &[(format!("row{row}"), Tone::Quiet)]);
    }
    let before = grid.clone();
    let s = blocked_session();
    draw_on(&mut grid, &view_of(vec![s.clone()]), Some(&s), None, &[]);
    for row in 1..37 {
        for col in 0..MIN_COLS {
            assert_eq!(grid.get(col, row), before.get(col, row));
        }
    }
}

#[test]
fn the_panel_replaces_what_was_under_it() {
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    for row in 37..40 {
        grid.put(0, row, &[("Z".repeat(136), Tone::Alert)]);
    }
    draw_on(&mut grid, &FleetView::default(), None, None, &[]);
    for row in 37..40 {
        assert!(!row_text(&grid, row).contains('Z'));
    }
}

#[test]
fn tones_follow_the_roles() {
    let grid = blocked_grid();
    assert_eq!(tone_at(&grid, 0, 37), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 1, 37), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 3, 37), Some(Tone::Bright));
    assert_eq!(tone_at(&grid, 12, 37), Some(Tone::Bright));
    assert_eq!(tone_at(&grid, 13, 37), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 17, 37), Some(Tone::Alert));
    assert_eq!(tone_at(&grid, 135, 37), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 0, 38), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 135, 38), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 116, 38), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 0, 39), Some(Tone::Dim));
    assert_eq!(tone_at(&grid, 70, 39), Some(Tone::Dim));
}

#[test]
fn long_text_is_truncated_and_every_row_stays_136_cells() {
    let mut s = blocked_session();
    s.name = "n".repeat(100);
    s.doing = Some("d".repeat(300));
    s.branch = Some("b".repeat(300));
    s.model = Some("m".repeat(300));
    let grid = draw(&view_of(vec![s.clone()]), Some(&s), None, &[]);
    let r37 = row_text(&grid, 37);
    assert!(r37.contains('…'));
    assert_eq!(ch_at(&grid, 135, 37), Some('╮'));
    let r38 = row_text(&grid, 38);
    assert!(r38.contains('…'));
    assert!(r38.ends_with("Enter: switch to it │"));
    for row in 37..40 {
        assert_eq!(row_text(&grid, row).chars().count(), 136);
    }
}

/// True when every wide char is followed by its cover cell and no cover cell stands alone.
fn pairs_are_whole(grid: &TextGrid, row: u16) -> bool {
    let wide = |c: char| crate::text::width(&c.to_string()) == 2;
    (0..grid.cols()).all(|col| match grid.get(col, row) {
        Some((c, _)) if c != COVERED && wide(c) => {
            col + 1 < grid.cols() && matches!(grid.get(col + 1, row), Some((COVERED, _)))
        }
        Some((COVERED, _)) => col > 0 && ch_at(grid, col - 1, row).is_some_and(wide),
        _ => true,
    })
}

#[test]
fn wide_chars_at_the_clip_edges_are_never_split() {
    let mut s = blocked_session();
    for len in [58, 59, 60, 61, 62, 63, 64] {
        s.name = "漢".repeat(len);
        s.doing = Some("字".repeat(200));
        s.branch = Some("支".repeat(200));
        let notices = ["語".repeat(100)];
        let grid = draw(&view_of(vec![s.clone()]), Some(&s), None, &notices);
        for row in [0, 37, 38, 39] {
            assert!(pairs_are_whole(&grid, row), "len {len} row {row}");
        }
        assert_eq!(ch_at(&grid, 135, 37), Some('╮'));
        assert_eq!(ch_at(&grid, 135, 38), Some('│'));
    }
}

#[test]
fn wide_chars_in_the_rename_buffer_keep_their_pairs() {
    let s = blocked_session();
    let mut r = RenameState::new("s1", "");
    r.buffer = "名前名前名前".into();
    let grid = draw(&view_of(vec![s.clone()]), Some(&s), Some(&r), &[]);
    assert!(pairs_are_whole(&grid, 38));
    assert!(row_text(&grid, 38).contains("名前名前名前"));
}

#[test]
fn a_grid_too_small_for_the_panel_is_left_alone() {
    let mut grid = TextGrid::new(30, 40);
    draw_on(&mut grid, &FleetView::default(), None, None, &[]);
    assert_eq!(grid.cells().len(), 0);
    let mut grid = TextGrid::new(136, 4);
    draw_on(&mut grid, &FleetView::default(), None, None, &[]);
    assert_eq!(grid.cells().len(), 0);
}

#[test]
fn the_panel_sits_on_the_last_three_rows_of_any_grid() {
    let mut grid = TextGrid::new(100, 10);
    draw_on(&mut grid, &FleetView::default(), None, None, &[]);
    assert!(row_text(&grid, 7).starts_with("╭─ ccworld"));
    assert_eq!(ch_at(&grid, 99, 7), Some('╮'));
    assert_eq!(ch_at(&grid, 99, 9), Some('╯'));
    assert_eq!(grid.get(0, 6), None);
}

#[test]
fn fit_cuts_across_segments_and_stops() {
    let segs = vec![
        ("abc".to_string(), Tone::Text),
        ("defg".to_string(), Tone::Alert),
    ];
    assert_eq!(fit(&segs, 10), segs);
    assert_eq!(
        fit(&segs, 5),
        vec![
            ("abc".to_string(), Tone::Text),
            ("d…".to_string(), Tone::Alert)
        ]
    );
    assert_eq!(fit(&segs, 3), segs[..1].to_vec());
    assert_eq!(fit(&segs, 0), Vec::<Seg>::new());
}

#[test]
fn a_rename_buffer_longer_than_the_row_shows_its_tail_and_cursor() {
    let s = blocked_session();
    let mut r = RenameState::new("s1", "");
    r.buffer = format!("{}END", "x".repeat(200));
    let grid = draw(&view_of(vec![s.clone()]), Some(&s), Some(&r), &[]);
    let r38 = row_text(&grid, 38);
    // Prompt, ellipsis, the tail, the cursor, one space, the hint, the border.
    assert!(r38.starts_with("│ rename api-server: …xxx"), "{r38}");
    assert!(r38.contains("xxxEND\u{258F} "), "{r38}");
    assert!(r38.ends_with("Enter save · Esc cancel │"), "{r38}");
    assert_eq!(ch_at(&grid, 134 - 23 - 1, 38), Some(' '));
    assert_eq!(ch_at(&grid, 134 - 23 - 2, 38), Some('\u{258F}'));
    assert_eq!(ch_at(&grid, 135, 38), Some('│'));
}

#[test]
fn a_wide_rename_tail_keeps_its_pairs() {
    let s = blocked_session();
    let mut r = RenameState::new("s1", "");
    r.buffer = "名".repeat(100);
    let grid = draw(&view_of(vec![s.clone()]), Some(&s), Some(&r), &[]);
    assert!(pairs_are_whole(&grid, 38));
    // A wide char may leave one spare cell, which goes into the gap before the hint.
    let r38 = row_text(&grid, 38);
    assert!(r38.contains("名\u{258F}") && r38.contains("…名"), "{r38}");
    assert!(r38.ends_with("Enter save · Esc cancel │"), "{r38}");
}

#[test]
fn the_smallest_grid_draws_the_panel_and_cuts_the_bar_at_its_edge() {
    let mut grid = TextGrid::new(40, 5);
    draw_on(&mut grid, &FleetView::default(), None, None, &[]);
    assert!(row_text(&grid, 2).starts_with("╭─ ccworld ─"));
    assert_eq!(ch_at(&grid, 39, 2), Some('╮'));
    assert_eq!(ch_at(&grid, 39, 3), Some('│'));
    assert_eq!(ch_at(&grid, 39, 4), Some('╯'));
    // The bar has 38 cells at most, from column 1.
    assert_eq!(ch_at(&grid, 38, 0), Some('…'));
    assert_eq!(grid.get(39, 0), None);
    assert_eq!(ch_at(&grid, 1, 0), Some('u'));
}

#[test]
fn a_cut_line_one_ends_with_an_ellipsis_a_space_and_the_corner() {
    let mut s = blocked_session();
    s.doing = Some("d".repeat(200));
    let grid = draw(&view_of(vec![s.clone()]), Some(&s), None, &[]);
    assert_eq!(ch_at(&grid, 133, 37), Some('…'));
    assert_eq!(ch_at(&grid, 134, 37), Some(' '));
    assert_eq!(ch_at(&grid, 135, 37), Some('╮'));
    assert_eq!(ch_at(&grid, 132, 37), Some('d'));
}

#[test]
fn a_cut_line_two_leaves_one_space_before_the_hint() {
    let mut s = blocked_session();
    s.branch = Some("b".repeat(200));
    let grid = draw(&view_of(vec![s.clone()]), Some(&s), None, &[]);
    assert_eq!(ch_at(&grid, 113, 38), Some('…'));
    assert_eq!(ch_at(&grid, 114, 38), Some(' '));
    assert_eq!(ch_at(&grid, 115, 38), Some('E'));
    assert_eq!(ch_at(&grid, 134, 38), Some(' '));
    assert_eq!(ch_at(&grid, 135, 38), Some('│'));
}

#[test]
fn the_empty_fleet_row_is_filled_to_the_border() {
    let grid = draw(&FleetView::default(), None, None, &[]);
    for col in 33..135 {
        assert_eq!(ch_at(&grid, col, 38), Some(' '), "col {col}");
    }
    assert_eq!(ch_at(&grid, 135, 38), Some('│'));
}

#[test]
fn the_help_line_names_the_lighthouse_key_and_no_other() {
    let named = KEYS_HINT.contains(" · r rename · L lighthouse · s settings · ");
    assert!(named && !KEYS_HINT.contains("o lighthouse"), "{KEYS_HINT}");
    assert!(row_text(&blocked_grid(), 39).contains("L lighthouse"));
}

#[test]
fn the_lighthouse_panel_replaces_the_two_rows_of_an_empty_panel() {
    let v = view_of(vec![blocked_session()]);
    let mut grid = draw(&v, None, None, &[]);
    let bottom = row_text(&grid, 39);
    draw_lighthouse_panel(&mut grid, None);
    let r37 = row_text(&grid, 37);
    assert!(r37.starts_with("╭─ lighthouse ─"), "{r37}");
    assert!(r37.ends_with("─╮"), "{r37}");
    let r38 = row_text(&grid, 38);
    assert!(
        r38.starts_with("│ the keeper: a Claude Code session of its own  "),
        "{r38}"
    );
    assert!(r38.ends_with("  Enter: open the keeper │"), "{r38}");
    assert!(!r38.contains("no Claude Code sessions"), "{r38}");
    assert_eq!(r38.chars().count(), 136);
    assert_eq!(row_text(&grid, 39), bottom);
}

#[test]
fn the_lighthouse_panel_needs_the_room_the_hud_needs() {
    for (cols, rows, drawn) in [(40, 5, true), (39, 5, false), (40, 4, false)] {
        let mut grid = TextGrid::new(cols, rows);
        draw_lighthouse_panel(&mut grid, None);
        let any = (0..cols).any(|c| (0..rows).any(|r| grid.get(c, r).is_some()));
        assert_eq!(any, drawn, "{cols} x {rows}");
    }
}
