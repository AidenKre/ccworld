//! Tests for the lighthouse in the composed frame: where its lamp is, the marker round it when
//! it is selected, the ring when it is pressed and the rows of the keeper's answer.

use super::*;
use crate::model::types::Context;
use crate::ui::hud::answer_lines;
use crate::world::geo::View;
use crate::world::pulse::lighthouse_body;

/// The cells where `now` and `then` differ in what they show.
fn unlike_cells(now: &Frame, then: &Frame) -> Vec<(u16, u16)> {
    (0..40)
        .flat_map(|row| (0..136).map(move |col| (col, row)))
        .filter(|&(col, row)| {
            let (got, want) = (now.get(col, row), then.get(col, row));
            got != want && (shown(got).is_none() || shown(got) != shown(want))
        })
        .collect()
}

#[test]
fn the_lamp_is_known_only_after_a_frame_with_a_picture() {
    let v = two();
    let mut c = Composer::new();
    assert_eq!(c.lighthouse(), None);
    c.compose(&input(&v, None), 136, 40);
    assert_eq!(c.lighthouse(), Some((137, 75)));
    c.compose(&input(&v, None), 135, 40);
    assert_eq!(c.lighthouse(), None);
}

#[test]
fn in_a_big_window_the_marker_keeps_between_that_windows_bar_and_panel() {
    let v = two();
    let mut c = warmed(&v);
    c.select_lighthouse(true);
    c.compose(&input(&v, None), 272, 80);
    let pic = View::sized(272, 80);
    let lamp = Scene::for_view(pic).lamp();
    // Under the one row of the top bar, above the three of the panel, at the window's height.
    let rows = (4, 4 * (80 - 3) - 1);
    assert_ne!(rows, marker_rows(1));
    let want = Marker::round(lighthouse_body(&pic, lamp), 1, rows);
    assert_eq!(c.marker(), Some(want));
    assert_eq!(want.outer.x0 + want.outer.x1, 2 * lamp.0);
}

#[test]
fn a_selected_lighthouse_has_a_marker_round_it_and_a_panel_of_its_own() {
    let v = two();
    let mut c = warmed(&v);
    let plain = c.compose(&input(&v, None), 136, 40);
    assert_eq!(c.marker(), None);
    c.select_lighthouse(true);
    let f = c.compose(&input(&v, None), 136, 40);
    let marker = c.marker().expect("a marker round the lighthouse");
    // The tower and lantern either side of the lamp are inside it, and it is centred on the
    // tower.
    let lamp = c.lighthouse().expect("the lamp");
    assert!(marker.outer.x0 < lamp.0 - 3 && marker.outer.x1 > lamp.0 + 3);
    assert_eq!(marker.outer.x0 + marker.outer.x1, 2 * lamp.0);
    // It is round the tower itself, from the mast tip to the foot, not round the wider box the
    // keeper's label stands over.
    let lamp_px = crate::world::scene::Scene::new(1).lamp();
    let body = lighthouse_body(&View::new(1), lamp_px);
    assert_eq!(marker, Marker::round(body, 1, marker_rows(1)));
    assert_eq!(
        marker.outer.x1 - marker.outer.x0 + 1,
        body.x1 - body.x0 + 1 + 8
    );
    assert!(marker.outer.x1 - marker.outer.x0 < 15);
    let (col, row) = marker.cells((2, 4), (136, 40))[0];
    assert_ne!(f.get(col, row), plain.get(col, row));
    assert!(text(&f, 37).contains("lighthouse"), "{}", text(&f, 37));
    assert!(text(&f, 38).contains("Enter: open the keeper"));
    c.select_lighthouse(false);
    let back = c.compose(&input(&v, None), 136, 40);
    // The same picture, though an encoder that drew other frames in between may show a cell as
    // its glyph's complement.
    assert_eq!(unlike_cells(&back, &plain), Vec::new());
}

#[test]
fn a_press_rings_the_lamp_for_a_while_and_no_longer() {
    let v = two();
    let mut c = warmed(&v);
    let later = |t_ms| ComposeInput {
        t_ms,
        ..input(&v, None)
    };
    let before = c.compose(&later(T0), 136, 40);
    let after = c.compose(&later(T0 + 1_200), 136, 40);
    c.press_lighthouse(T0);
    assert_ne!(c.compose(&later(T0), 136, 40), before);
    assert_eq!(c.compose(&later(T0 + 1_200), 136, 40), after);
}

#[test]
fn an_answer_takes_one_row_or_two_and_keeps_its_start_and_end() {
    // A grid 12 wide leaves 10 cells a row.
    let lines = |answer: &str| answer_lines(answer, 12);
    assert_eq!(lines("abcdefghij"), ["abcdefghij"]);
    assert_eq!(lines("abcdefghijk"), ["abcdefghij", "k"]);
    assert_eq!(lines("abcdefg hijk"), ["abcdefg", "hijk"]);
    // A space no further than half way along is passed over.
    assert_eq!(lines("abcde fghijk"), ["abcde fghi", "jk"]);
    assert_eq!(lines("abcdef ghijk"), ["abcdef", "ghijk"]);
    assert_eq!(
        lines("abcdefghijklmnopqrstuvwxyz"),
        ["abcdefghij", "…rstuvwxyz"]
    );
    // A wide char that would straddle the edge goes down whole.
    assert_eq!(lines("abcdefghi漢k"), ["abcdefghi", "漢k"]);
    assert_eq!(lines("ab\ncd"), ["ab cd"]);
}

#[test]
fn the_answer_is_drawn_on_shaded_rows_under_the_top_bar() {
    let v = two();
    let mut c = warmed(&v);
    let plain = c.compose(&input(&v, None), 136, 40);
    let changed = |f: &Frame| -> Vec<u16> {
        (0..40)
            .filter(|&row| (0..136).any(|col| f.get(col, row) != plain.get(col, row)))
            .collect()
    };
    // The far right of a row holds no words, so only the shade can change it.
    let shaded = |f: &Frame, row| (120..136).any(|col| f.get(col, row) != plain.get(col, row));
    c.say_keeper(Some("keeper opened".to_owned()));
    let one = c.compose(&input(&v, None), 136, 40);
    assert_eq!(changed(&one), [1]);
    assert!(shaded(&one, 1));
    assert!(text(&one, 1).contains("keeper opened"), "{}", text(&one, 1));
    c.say_keeper(Some(format!("{} the end", "word ".repeat(30))));
    let two_rows = c.compose(&input(&v, None), 136, 40);
    assert_eq!(changed(&two_rows), [1, 2]);
    assert!(shaded(&two_rows, 2));
    assert!(text(&two_rows, 2).contains("the end"));
    c.say_keeper(None);
    let gone = c.compose(&input(&v, None), 136, 40);
    assert!(!text(&gone, 1).contains("word"), "{}", text(&gone, 1));
    assert!(!text(&gone, 2).contains("the end"), "{}", text(&gone, 2));
    // No shade stays. The encoder remembers which of a cell's two colours was the foreground,
    // so a cell may come back as the inverse glyph with the colours swapped.
    let colours = |f: &Frame, col, row| match f.get(col, row) {
        Some(Cell::Glyph { style, .. }) => {
            let mut two = [style.fg, style.bg].map(|c| (c.r, c.g, c.b));
            two.sort_unstable();
            Some(two)
        }
        _ => None,
    };
    for (col, row) in (0..40).flat_map(|row| (0..136).map(move |col| (col, row))) {
        assert_eq!(
            colours(&gone, col, row),
            colours(&plain, col, row),
            "{col},{row}"
        );
    }
}

#[test]
fn a_selected_running_keeper_has_the_two_panel_lines_of_a_selected_ship() {
    let keeper = Session {
        tokens_per_min: 4_200,
        subagents: 2,
        turn_started_ms: Some(NOW_MS - 180_000),
        doing: Some("Agent: review the build logs".into()),
        context: Some(Context {
            used_tokens: 90_000,
            point_tokens: Some(200_000),
        }),
        branch: Some("main".into()),
        model: Some("claude-sonnet-5-5".into()),
        usage_share_pct: Some(18),
        ..session("k", "keeper", Activity::Working)
    };
    let v = FleetView {
        keeper: Some(keeper),
        ..two()
    };
    let mut c = warmed(&v);
    c.select_lighthouse(true);
    let f = c.compose(&input(&v, None), 136, 40);
    let title = text(&f, 37);
    let begins = "╭─ keeper ── working: Agent: review the build logs ─";
    assert!(title.starts_with(begins), "{title}");
    // Every fact fits at the smallest window, the share of usage last.
    let body = text(&f, 38);
    let facts = "│ context 90k/200k tokens (45%) · 4.2k/min · 2 subagents · turn 3m · main · claude-sonnet-5-5 \
                 · 18% of usage ";
    assert!(body.starts_with(facts), "{body}");
    assert!(body.ends_with("  Enter: open the keeper │"), "{body}");
}

#[test]
fn a_running_keeper_is_labelled_on_the_island_and_its_panel_says_what_it_does() {
    let plain = two();
    let asks = Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "SendMessage".into(),
        },
        since_ms: NOW_MS - 120_000,
    };
    let v = FleetView {
        keeper: Some(session("k", "keeper", asks)),
        ..two()
    };
    let mut c = warmed(&v);
    let f = c.compose(&input(&v, None), 136, 40);
    let rows: Vec<String> = (1..36).map(|row| text(&f, row)).collect();
    // Row 22: one under the middle of the island, clear of the lighthouse's bottom brackets.
    let by = rows.iter().position(|r| r.contains("keeper permission 2m"));
    assert_eq!(by.map(|i| i + 1), Some(22), "{rows:#?}");
    let none = warmed(&plain).compose(&input(&plain, None), 136, 40);
    assert!(!(1..36).any(|row| text(&none, row).contains("keeper")));
    c.select_lighthouse(true);
    let f = c.compose(&input(&v, None), 136, 40);
    let title = text(&f, 37);
    assert!(title.contains("SendMessage"), "{title}");
    let panel = text(&f, 38);
    assert!(
        !panel.contains("a Claude Code session of its own"),
        "{panel}"
    );
    assert!(panel.contains("Enter: open the keeper"), "{panel}");
}

#[test]
fn a_selected_launched_keeper_is_not_told_to_restart_for_hooks() {
    let keeper = Session {
        hooks_seen: false,
        ..session("k", "keeper", Activity::Working)
    };
    let v = FleetView {
        keeper: Some(keeper),
        hooks_installed: true,
        clashes: std::collections::BTreeMap::new(),
        ..two()
    };
    let mut c = warmed(&v);
    c.select_lighthouse(true);
    let f = c.compose(&input(&v, None), 136, 40);
    let body = text(&f, 38);
    assert!(body.starts_with("│ 0/min · opus "), "{body}");
    assert!(!body.contains("no hooks"), "{body}");
}
