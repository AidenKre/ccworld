//! Tests for the settings screen.

use super::*;

mod clock;
mod ice_start;
mod keeper;
mod snow;

fn opened() -> SettingsScreen {
    SettingsScreen::open(&Prefs::default())
}

fn info<'a>(
    path: &'a str,
    problem: Option<&'a str>,
    hints: &'a [Option<String>],
) -> ScreenInfo<'a> {
    ScreenInfo {
        path,
        home: "/srv/h",
        problem,
        hints,
    }
}

fn blank(cols: u16, rows: u16) -> Frame {
    let style = Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(4, 5, 6),
        bold: false,
    };
    Frame::new(cols, rows, Cell::Glyph { ch: '.', style })
}

fn line(f: &Frame, x: u16, y: u16, n: u16) -> String {
    (x..x + n)
        .filter_map(|c| match f.get(c, y) {
            Some(Cell::Glyph { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect()
}

fn style_at(f: &Frame, x: u16, y: u16) -> Style {
    match f.get(x, y) {
        Some(Cell::Glyph { style, .. }) => style,
        other => panic!("no glyph at ({x},{y}): {other:?}"),
    }
}

fn drawn(s: &SettingsScreen, i: &ScreenInfo) -> Frame {
    let mut f = blank(136, 40);
    s.draw(&mut f, i);
    f
}

const X: u16 = 40;
const Y: u16 = 10;

fn changed(a: ScreenAction) -> Prefs {
    match a {
        ScreenAction::Changed(p) => p,
        other => panic!("expected a change, got {other:?}"),
    }
}

#[test]
fn k_from_the_first_row_wraps_to_the_last_and_j_wraps_back() {
    let mut s = opened();
    assert_eq!(s.key(Key::Char('k')), ScreenAction::None);
    assert_eq!(s.row, 5);
    assert_eq!(s.key(Key::Char('j')), ScreenAction::None);
    assert_eq!(s.row, 0);
    s.key(Key::Up);
    assert_eq!(s.row, 5);
    s.key(Key::Down);
    assert_eq!(s.row, 0);
}

#[test]
fn l_cycles_sea_ice_forward_and_h_backward() {
    let mut s = opened();
    for want in [SeaIce::FiveHour, SeaIce::SevenDay, SeaIce::Auto] {
        let p = changed(s.key(Key::Char('l')));
        assert_eq!(p.sea_ice, want);
        assert_eq!(s.prefs().sea_ice, want);
    }
    for want in [SeaIce::SevenDay, SeaIce::FiveHour, SeaIce::Auto] {
        assert_eq!(changed(s.key(Key::Char('h'))).sea_ice, want);
    }
}

#[test]
fn enter_space_right_and_left_act_like_l_and_h() {
    for k in [Key::Enter, Key::Char(' '), Key::Right] {
        assert_eq!(changed(opened().key(k)).sea_ice, SeaIce::FiveHour);
    }
    assert_eq!(changed(opened().key(Key::Left)).sea_ice, SeaIce::SevenDay);
}

#[test]
fn notifications_toggle_and_leave_sea_ice_alone() {
    let mut s = opened();
    s.key(Key::Down);
    s.key(Key::Down);
    let p = changed(s.key(Key::Char('l')));
    assert!(!p.notifications);
    assert_eq!(p.sea_ice, SeaIce::Auto);
    assert!(changed(s.key(Key::Char('h'))).notifications);
}

#[test]
fn esc_s_and_q_close_and_other_keys_do_nothing() {
    for k in [Key::Esc, Key::Char('s'), Key::Char('q')] {
        assert_eq!(opened().key(k), ScreenAction::Close);
    }
    let mut s = opened();
    for k in [Key::Char('x'), Key::Tab, Key::CtrlC, Key::Backspace] {
        assert_eq!(s.key(k), ScreenAction::None);
    }
    assert_eq!(s.prefs(), &Prefs::default());
    assert_eq!(s.row, 0);
}

#[test]
fn set_prefs_replaces_the_values_and_keeps_the_row() {
    let mut s = opened();
    s.key(Key::Down);
    let p = Prefs {
        sea_ice: SeaIce::SevenDay,
        notifications: false,
        ..Prefs::default()
    };
    s.set_prefs(&p);
    assert_eq!(s.prefs(), &p);
    assert_eq!(s.row, 1);
}

#[test]
fn the_box_is_centred_with_its_rows_readable() {
    let f = drawn(&opened(), &info("/srv/h/a.json", None, &[]));
    let h = 20;
    assert_eq!((X, Y), ((136 - 56) / 2, (40 - h) / 2));
    assert_eq!(line(&f, X, Y, 56), format!("┌{}┐", "─".repeat(54)));
    assert_eq!(line(&f, X, Y + h - 1, 56), format!("└{}┘", "─".repeat(54)));
    assert_eq!(
        line(&f, X + 2, Y + 2, 52).trim_end(),
        "› sea ice follows auto (5-hour if your plan has one)"
    );
    assert_eq!(
        line(&f, X + 2, Y + 3, 52).trim_end(),
        "  ice starts at   75% of the limit"
    );
    assert_eq!(
        line(&f, X + 2, Y + 4, 52).trim_end(),
        "  notifications   on"
    );
    assert_eq!(
        line(&f, X + 2, Y + 5, 52).trim_end(),
        "  clock           24-hour (13:05)"
    );
    assert_eq!(line(&f, X + 2, Y + 16, 52).trim_end(), "file: ~/a.json");
    assert_eq!(line(&f, X + 2, Y + 18, 52).trim_end(), KEYS);
    assert_eq!(line(&f, X, Y + 4, 1), "│");
    assert_eq!(line(&f, X + 55, Y + 4, 1), "│");
}

#[test]
fn the_selected_row_is_marked_bold_and_values_are_alert() {
    let mut s = opened();
    let f = drawn(&s, &info("p", None, &[]));
    assert!(style_at(&f, X + 2, Y + 2).bold);
    assert_eq!(style_at(&f, X + 4, Y + 2).fg, tone_rgb(Tone::Bright));
    assert_eq!(style_at(&f, X + 4, Y + 3).fg, tone_rgb(Tone::Text));
    assert!(!style_at(&f, X + 4, Y + 3).bold);
    assert_eq!(style_at(&f, X + 20, Y + 2).fg, tone_rgb(Tone::Alert));
    assert_eq!(style_at(&f, X + 20, Y + 3).fg, tone_rgb(Tone::Alert));
    assert_eq!(style_at(&f, X + 20, Y + 3).bg, BG);
    s.key(Key::Down);
    let f = drawn(&s, &info("p", None, &[]));
    assert_eq!(line(&f, X + 2, Y + 3, 1), "›");
    assert_eq!(line(&f, X + 2, Y + 2, 1), " ");
}

#[test]
fn a_hint_sits_beside_its_value_in_quiet() {
    let mut s = opened();
    s.key(Key::Char('l'));
    let hints = [Some("(no 5-hour limit)".to_string()), None];
    let f = drawn(&s, &info("p", None, &hints));
    assert_eq!(
        line(&f, X + 2, Y + 2, 52).trim_end(),
        "› sea ice follows 5-hour limit (no 5-hour limit)"
    );
    assert_eq!(style_at(&f, X + 35, Y + 2).fg, tone_rgb(Tone::Quiet));
    assert_eq!(
        line(&f, X + 2, Y + 3, 52).trim_end(),
        "  ice starts at   75% of the limit"
    );
}

#[test]
fn a_hint_too_long_for_the_box_is_cut_inside_it() {
    let mut s = opened();
    s.key(Key::Char('l'));
    let hints = [Some("x".repeat(100)), None];
    let f = drawn(&s, &info("p", None, &hints));
    let text = line(&f, X + 2, Y + 2, 52);
    assert!(text.trim_end().ends_with('…'), "{text}");
    assert_eq!(line(&f, X + 54, Y + 2, 2), " │");
}

#[test]
fn a_problem_shows_in_danger_under_the_file_line_and_none_leaves_it_blank() {
    let s = opened();
    let f = drawn(&s, &info("p", Some("settings file is not valid JSON"), &[]));
    assert_eq!(
        line(&f, X + 2, Y + 17, 52).trim_end(),
        "settings file is not valid JSON"
    );
    assert_eq!(style_at(&f, X + 2, Y + 17).fg, tone_rgb(Tone::Danger));
    let f = drawn(&s, &info("p", None, &[]));
    assert_eq!(line(&f, X + 2, Y + 17, 52).trim(), "");
}

#[test]
fn a_path_under_home_shows_a_tilde_and_other_paths_are_kept() {
    assert_eq!(
        shown_path("/srv/h/.config/x.json", "/srv/h"),
        "~/.config/x.json"
    );
    assert_eq!(shown_path("/srv/h", "/srv/h"), "~");
    assert_eq!(shown_path("/srv/hx/a", "/srv/h"), "/srv/hx/a");
    assert_eq!(shown_path("/etc/a", "/srv/h"), "/etc/a");
    assert_eq!(shown_path("/etc/a", ""), "/etc/a");
}

#[test]
fn a_long_path_is_cut_from_the_left() {
    let long = format!("/srv/h/{}/settings.json", "d".repeat(80));
    let f = drawn(&opened(), &info(&long, None, &[]));
    let text = line(&f, X + 2, Y + 16, 52);
    assert!(text.starts_with("file: …"), "{text}");
    assert!(text.ends_with("/settings.json"));
    assert_eq!(width(&text), 52);
}

#[test]
fn left_truncation_never_splits_a_wide_char() {
    assert_eq!(left_truncate("abc", 3), "abc");
    assert_eq!(left_truncate("abcdef", 4), "…def");
    assert_eq!(left_truncate("名名名", 4), "…名");
    assert_eq!(left_truncate("名名名a", 4), "…名a");
    assert_eq!(left_truncate("名名名", 5), "…名名");
}

#[test]
fn a_wide_char_in_the_path_covers_the_next_cell() {
    let f = drawn(&opened(), &info("/x/名前", None, &[]));
    assert_eq!(
        f.get(X + 2 + 6 + 3, Y + 16)
            .map(|c| matches!(c, Cell::Glyph { ch: '名', .. })),
        Some(true)
    );
    assert_eq!(f.get(X + 2 + 6 + 4, Y + 16), Some(Cell::Covered));
}

/// What the screen leaves of a blank frame of the size.
fn drawn_in(cols: u16, rows: u16) -> Frame {
    let mut f = blank(cols, rows);
    opened().draw(&mut f, &info("p", None, &[]));
    f
}

#[test]
fn a_frame_too_small_for_the_box_is_left_untouched() {
    assert_eq!(drawn_in(50, 10), blank(50, 10));
    assert_eq!(drawn_in(55, 40), blank(55, 40));
    assert_eq!(drawn_in(136, 18), blank(136, 18));
    assert_eq!(drawn_in(10, 3), blank(10, 3));
    // One column or one row short of the box.
    assert_eq!(drawn_in(55, 19), blank(55, 19));
    assert_eq!(drawn_in(56, 19), blank(56, 19));
}

#[test]
fn a_frame_just_big_enough_for_the_box_gets_all_four_corners() {
    let f = drawn_in(56, 20);
    assert_eq!(line(&f, 0, 0, 1), "┌");
    assert_eq!(line(&f, 55, 0, 1), "┐");
    assert_eq!(line(&f, 0, 19, 1), "└");
    assert_eq!(line(&f, 55, 19, 1), "┘");
}

#[test]
fn cells_outside_the_box_are_untouched() {
    let f = drawn(&opened(), &info("p", None, &[]));
    let untouched = blank(136, 40);
    for (c, r) in [
        (0, 0),
        (X - 1, Y),
        (X + 56, Y),
        (X, Y - 1),
        (X, Y + 20),
        (135, 39),
    ] {
        assert_eq!(f.get(c, r), untouched.get(c, r), "({c},{r})");
    }
    assert_ne!(f.get(X, Y), untouched.get(X, Y));
}

/// A wide char of the picture cut by the box's left edge or right edge leaves no half of itself
/// behind: its glyph without the cell after it would make the frame diff lose the cursor.
#[test]
fn a_wide_char_cut_by_the_box_edge_leaves_no_half_behind() {
    let (left, right) = (X - 1, X + BOX_W);
    let style = style_at(&blank(1, 1), 0, 0);
    let mut f = blank(136, 40);
    let row = Y + 1;
    f.set(left, row, Cell::Glyph { ch: '世', style });
    f.set(left + 1, row, Cell::Covered);
    f.set(right - 1, row, Cell::Glyph { ch: '界', style });
    f.set(right, row, Cell::Covered);
    opened().draw(&mut f, &info("/p", None, &[]));
    let glyph = |c| match f.get(c, row) {
        Some(Cell::Glyph { ch, .. }) => ch,
        other => panic!("not a glyph at {c}: {other:?}"),
    };
    assert_eq!(glyph(left), ' ');
    assert_eq!(glyph(right), ' ');
}

fn enlarged(f: &mut Frame, col: u16, row: u16, ch: char) {
    let style = style_at(f, 0, 0);
    assert!(f.put_scaled(col, row, ch, 2, style));
}

/// Every `Scaled` cell of `f` has a whole block of `Covered` cells under it, and every
/// `Covered` cell belongs to one: otherwise the diff would write into a block and erase it.
fn blocks_are_whole(f: &Frame) -> bool {
    let mut owned = vec![false; f.cells().len()];
    for r in 0..f.rows() {
        for c in 0..f.cols() {
            if let Some(Cell::Scaled { scale, .. }) = f.get(c, r) {
                for (dr, dc) in (0..scale).flat_map(|a| (0..scale).map(move |b| (a, b))) {
                    let (cc, rr) = (c + u16::from(dc), r + u16::from(dr));
                    if (dr, dc) != (0, 0) && f.get(cc, rr) != Some(Cell::Covered) {
                        return false;
                    }
                    owned[usize::from(rr) * usize::from(f.cols()) + usize::from(cc)] = true;
                }
            }
        }
    }
    f.cells()
        .zip(owned)
        .all(|(cell, own)| own || cell != Cell::Covered)
}

fn fine() -> Frame {
    blank(272, 80)
}

#[test]
fn a_label_block_beside_the_box_is_left_whole() {
    let mut f = fine();
    enlarged(&mut f, 164, 36, 'A');
    opened().draw(&mut f, &info("/srv/h/s.json", None, &[]));
    assert_eq!(f.get(164, 37), Some(Cell::Covered));
    assert_eq!(f.get(165, 37), Some(Cell::Covered));
    assert!(matches!(f.get(164, 36), Some(Cell::Scaled { ch: 'A', .. })));
    assert!(blocks_are_whole(&f));
}

#[test]
fn a_label_block_cut_by_the_box_top_is_removed_whole() {
    let mut f = fine();
    enlarged(&mut f, 120, 30, 'B');
    opened().draw(&mut f, &info("/srv/h/s.json", None, &[]));
    assert!(blocks_are_whole(&f));
    assert!(!matches!(f.get(120, 30), Some(Cell::Scaled { .. })));
}

#[test]
fn a_label_block_cut_by_the_box_bottom_leaves_no_stray_covered_cell() {
    let mut f = fine();
    enlarged(&mut f, 120, 47, 'C');
    opened().draw(&mut f, &info("/srv/h/s.json", None, &[]));
    assert!(blocks_are_whole(&f));
    assert_ne!(f.get(120, 48), Some(Cell::Covered));
}

#[test]
fn a_label_block_cut_by_the_box_sides_is_removed_whole() {
    let mut f = fine();
    enlarged(&mut f, 106, 38, 'D');
    enlarged(&mut f, 162, 38, 'E');
    enlarged(&mut f, 163, 40, 'F');
    opened().draw(&mut f, &info("/srv/h/s.json", None, &[]));
    assert!(blocks_are_whole(&f));
}

/// A 2x2 block is removed exactly when its cells touch the box rectangle: tried at the origins on
/// both sides of each edge of the box, and at one column and row in its middle.
#[test]
fn a_block_is_cleared_exactly_when_it_touches_the_box() {
    let h = ROW_COUNT + BOX_EXTRA;
    let style = style_at(&blank(1, 1), 0, 0);
    // Between the edges every origin takes the same way through, so one stands for them all.
    let around = |from: u16, len: u16| {
        let end = from + len;
        (from - 3..=from + 1)
            .chain([from + len / 2])
            .chain(end - 2..=end + 1)
    };
    for r in around(Y, h) {
        for c in around(X, BOX_W) {
            let mut f = blank(136, 40);
            enlarged(&mut f, c, r, 'Q');
            opened().draw(&mut f, &info("/p", None, &[]));
            let touches = c + 2 > X && c < X + BOX_W && r + 2 > Y && r < Y + h;
            let kept = matches!(f.get(c, r), Some(Cell::Scaled { ch: 'Q', .. }));
            assert_eq!(kept, !touches, "block at ({c},{r})");
            assert!(blocks_are_whole(&f), "block at ({c},{r})");
            for (dr, dc) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let (cc, rr) = (c + dc, r + dr);
                let inside = (X..X + BOX_W).contains(&cc) && (Y..Y + h).contains(&rr);
                if touches && !inside {
                    let blanked = Some(Cell::Glyph { ch: ' ', style });
                    assert_eq!(
                        f.get(cc, rr),
                        blanked,
                        "cell ({cc},{rr}) of block ({c},{r})"
                    );
                }
            }
        }
    }
}

#[test]
fn a_block_at_the_frame_corner_is_cleared_without_touching_a_small_frame() {
    let mut f = blank(136, 40);
    enlarged(&mut f, 134, 38, 'Z');
    opened().draw(&mut f, &info("/p", None, &[]));
    assert!(matches!(f.get(134, 38), Some(Cell::Scaled { ch: 'Z', .. })));
}
