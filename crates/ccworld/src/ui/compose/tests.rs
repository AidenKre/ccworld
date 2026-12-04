//! Tests for the text composer.

use super::*;
use crate::model::types::{Activity, BlockReason, Session};
use crate::text::width;
use crate::ui::text::{detail_lines, ship_label, top_bar};
use std::path::PathBuf;

const NOW_MS: u64 = 1_700_006_400_000;

fn utc(_: u64) -> i32 {
    0
}

fn session(id: &str, name: &str, activity: Activity) -> Session {
    Session {
        id: id.into(),
        pid: 1,
        cwd: PathBuf::from("x"),
        name: name.into(),
        activity,
        model: Some("opus".into()),
        branch: None,
        context: None,
        tokens_per_sec: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
    }
}

fn view(ships: Vec<Session>) -> FleetView {
    FleetView {
        total: ships.len(),
        ships,
        ..FleetView::default()
    }
}

fn two() -> FleetView {
    let blocked = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms: NOW_MS - 40_000,
    };
    let mut web = session("s2", "web", Activity::Working);
    web.tokens_per_sec = 41;
    view(vec![session("s1", "api", blocked), web])
}

fn input<'a>(
    v: &'a FleetView,
    selected: Option<&'a str>,
    rename: Option<&'a RenameState>,
    notices: &'a [String],
) -> ComposeInput<'a> {
    ComposeInput {
        view: v,
        selected,
        rename,
        notices,
        now_ms: NOW_MS,
        offset_at: &utc,
        t_ms: 0,
    }
}

fn draw(
    v: &FleetView,
    selected: Option<&str>,
    rename: Option<&RenameState>,
    notices: &[String],
    size: (u16, u16),
) -> Frame {
    let i = input(v, selected, rename, notices);
    Composer::new().compose(&i, size.0, size.1, Caps::default())
}

/// The characters of a row, wide chars once.
fn text(f: &Frame, row: u16) -> String {
    (0..f.cols())
        .filter_map(|c| match f.get(c, row) {
            Some(Cell::Glyph { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect()
}

fn plain(segs: &[Seg]) -> String {
    segs.iter().map(|(t, _)| t.as_str()).collect()
}

fn style_at(f: &Frame, col: u16, row: u16) -> Style {
    match f.get(col, row) {
        Some(Cell::Glyph { style, .. }) => style,
        other => panic!("no glyph at {col},{row}: {other:?}"),
    }
}

#[test]
fn top_bar_and_session_rows_in_view_order() {
    let v = two();
    let f = draw(&v, Some("s1"), None, &[], (80, 24));
    let bar = plain(&top_bar(&v, NOW_MS, &utc));
    assert_eq!(text(&f, 0).trim_end(), format!(" {bar}"));
    let row = |i: usize| plain(&ship_label(&v.ships[i], NOW_MS, &utc));
    assert_eq!(text(&f, 2).trim_end(), format!("> {}", row(0)));
    assert_eq!(text(&f, 3).trim_end(), format!("  {}", row(1)));
    assert_eq!(text(&f, 4).trim(), "");
    assert_eq!(text(&f, 1).trim(), "");
}

#[test]
fn panel_shows_the_selected_session_or_the_idle_words() {
    let v = two();
    let f = draw(&v, Some("s2"), None, &[], (80, 24));
    let (one, second) = detail_lines(&v.ships[1], &v, NOW_MS, &utc);
    assert_eq!(text(&f, 22).trim_end(), format!(" web · {}", plain(&one)));
    assert_eq!(text(&f, 23).trim_end(), format!(" {}", plain(&second)));

    let none = draw(&v, None, None, &[], (80, 24));
    assert_eq!(text(&none, 22).trim_end(), " ccworld");
    assert_eq!(
        text(&none, 23).trim_end(),
        " no Claude Code sessions running"
    );
    let gone = draw(&v, Some("zz"), None, &[], (80, 24));
    assert_eq!(text(&gone, 22).trim_end(), " ccworld");
}

#[test]
fn rename_replaces_the_last_row() {
    let v = two();
    let mut r = RenameState::new("s2", "web");
    r.buffer.push('x');
    let f = draw(&v, Some("s2"), Some(&r), &[], (80, 24));
    assert_eq!(text(&f, 23).trim_end(), " rename web: webx\u{258F}");
    assert!(text(&f, 22).starts_with(" web · "));
    let unknown = RenameState::new("s9", "q");
    let f = draw(&v, None, Some(&unknown), &[], (80, 24));
    assert_eq!(text(&f, 23).trim_end(), " rename s9: q\u{258F}");
}

#[test]
fn only_the_rows_that_fit_are_drawn() {
    let ships: Vec<Session> = (0..10)
        .map(|i| session(&format!("id{i}"), &format!("n{i}"), Activity::Working))
        .collect();
    let v = view(ships);
    let i = input(&v, Some("id9"), None, &[]);
    let mut c = Composer::new();
    let f = c.compose(&i, 80, 8, Caps::default());
    let want: Vec<(String, i32, i32)> = (0..4).map(|k| (format!("id{k}"), 0, 2 + k)).collect();
    assert_eq!(c.positions(), want.as_slice());
    assert_eq!(text(&f, 5).trim_end(), "  n3");
    assert_eq!(text(&f, 6).trim_end(), " n9 · working");
    assert_eq!(text(&f, 7).trim_end(), " opus");
    c.compose(&i, 80, 4, Caps::default());
    assert!(c.positions().is_empty(), "no list rows in 80x4");
}

#[test]
fn colours_follow_tones_and_bold_follows_the_tone() {
    let expect = [
        (Tone::Text, (214, 222, 232)),
        (Tone::Bright, (240, 244, 250)),
        (Tone::Quiet, (176, 184, 198)),
        (Tone::Dim, (140, 150, 164)),
        (Tone::Alert, (255, 196, 92)),
        (Tone::Danger, (255, 96, 80)),
        (Tone::Good, (140, 220, 160)),
    ];
    for (t, (r, g, b)) in expect {
        assert_eq!(tone_rgb(t), Rgb::new(r, g, b));
    }
    let v = two();
    let f = draw(&v, None, None, &[], (80, 24));
    let mut col = 2;
    for (t, tone) in ship_label(&v.ships[0], NOW_MS, &utc) {
        let s = style_at(&f, col, 2);
        assert_eq!(s.fg, tone_rgb(tone));
        assert_eq!(s.bold, tone.is_bold());
        assert_eq!(s.bg, Rgb::new(0, 0, 0));
        col += u16::try_from(width(&t)).unwrap_or(0);
    }
    assert_eq!(style_at(&f, 79, 10).bg, Rgb::new(0, 0, 0));
}

#[test]
fn a_wide_name_is_never_split_or_put_in_the_last_column() {
    let v = view(vec![session(
        "s1",
        "日本語日本語日本語日本語",
        Activity::Working,
    )]);
    for cols in 20..=32 {
        let f = draw(&v, None, None, &[], (cols, 6));
        for row in 0..6 {
            for c in 0..cols {
                if let Some(Cell::Glyph { ch, .. }) = f.get(c, row)
                    && width(&ch.to_string()) == 2
                {
                    assert!(c + 1 < cols, "wide char in the last column");
                    assert_eq!(f.get(c + 1, row), Some(Cell::Covered));
                }
            }
        }
    }
    let f = draw(&v, None, None, &[], (20, 6));
    assert!(text(&f, 2).trim_end().ends_with('…'));
    assert!(text(&f, 2).contains("日本語"));
}

#[test]
fn notices_sit_right_in_alert_and_drop_below_twelve_cells() {
    let v = two();
    let bar = width(&plain(&top_bar(&v, NOW_MS, &utc)));
    let notes = vec!["hello".to_string(), "x".to_string()];
    let cols12 = u16::try_from(1 + bar + 12).unwrap_or(0);
    let f = draw(&v, None, None, &notes, (cols12, 6));
    assert!(text(&f, 0).ends_with("hello · x"));
    let s = style_at(&f, cols12 - 1, 0);
    assert_eq!(s.fg, tone_rgb(Tone::Alert));
    assert!(s.bold);
    let f = draw(&v, None, None, &notes, (cols12 - 1, 6));
    assert!(!text(&f, 0).contains("hello"));
    let long = vec!["a".repeat(40)];
    let f = draw(&v, None, None, &long, (cols12, 6));
    assert!(text(&f, 0).ends_with(" aaaaaaaaaa…"));
    assert_eq!(width(&text(&f, 0)), usize::from(cols12));
    let gap = u16::try_from(1 + bar).unwrap_or(0);
    assert!(matches!(f.get(gap, 0), Some(Cell::Glyph { ch: ' ', .. })));
    assert!(matches!(
        f.get(gap + 1, 0),
        Some(Cell::Glyph { ch: 'a', .. })
    ));
}

#[test]
fn tiny_windows_are_blank_and_composing_is_repeatable() {
    let v = two();
    let black = |f: &Frame| {
        (0..f.rows()).all(|r| {
            (0..f.cols()).all(|c| match f.get(c, r) {
                Some(Cell::Glyph { ch, style }) => ch == ' ' && style.bg == Rgb::new(0, 0, 0),
                _ => false,
            })
        })
    };
    assert!(black(&draw(&v, Some("s1"), None, &[], (19, 4))));
    assert!(black(&draw(&v, Some("s1"), None, &[], (20, 3))));
    let a = draw(&v, Some("s1"), None, &[], (20, 4));
    assert!(!black(&a));
    assert_eq!(a, draw(&v, Some("s1"), None, &[], (20, 4)));
}

#[test]
fn put_cuts_with_an_ellipsis_and_reports_the_end() {
    let mut c = Canvas::new(20, 4);
    let end = c.put(1, 2, &[("a".repeat(30), Tone::Text)]);
    assert_eq!(end, 20);
    assert_eq!(
        text(&c.frame, 1).trim_end(),
        format!("  {}…", "a".repeat(17))
    );
    let end = c.put(2, 0, &[("abc".to_string(), Tone::Text)]);
    assert_eq!(end, 3);
    assert_eq!(c.put(3, 20, &[("x".to_string(), Tone::Text)]), 20);
    assert_eq!(c.put(3, 0, &[("日本".to_string(), Tone::Text)]), 4);
}
