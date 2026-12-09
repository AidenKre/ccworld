//! Tests for the art composer: the fit rule, the too-small message, where the picture, labels,
//! corners and bars land, and the index mapping when a ship has no slot.

use super::*;
use crate::model::types::{Activity, BlockReason, PlanLimit, Session};
use crate::render::octant::{encode, octant_char, text_backing};
use crate::ui::labels::{TextGrid, place_labels};
use crate::world::fleet_draw::{DrawnShip, ShipDraw};
use std::path::PathBuf;

mod berthless;
mod gap;
mod ice;
mod lighthouse;
mod overlap;
mod spacing;

const NOW_MS: u64 = 1_700_006_400_000;
const SCALE: Caps = Caps { text_scale: true };
const NONE: Caps = Caps { text_scale: false };
/// The animation clock of most frames here: by then the ships `warmed` saw lie in their slots.
const T0: u64 = 6_000;
/// The frames `warmed` composes before `T0`: three routes a call, so nine ships set off.
const WARM_UP: [u64; 3] = [0, 200, 400];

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

fn blocked(secs: u64) -> Activity {
    Activity::Blocked {
        reason: BlockReason::Question,
        since_ms: NOW_MS - secs * 1000,
    }
}

fn two() -> FleetView {
    view(vec![
        session("s1", "api", blocked(40)),
        session("s2", "web", Activity::Working),
    ])
}

fn input<'a>(v: &'a FleetView, selected: Option<&'a str>) -> ComposeInput<'a> {
    ComposeInput {
        view: v,
        selected,
        rename: None,
        notices: &[],
        now_ms: NOW_MS,
        offset_at: &utc,
        t_ms: T0,
        sea_ice: SeaIce::Auto,
    }
}

/// A composer that has drawn `v` at each of `WARM_UP`, so its ships have sailed in by `T0`.
fn warmed(v: &FleetView) -> Composer {
    let mut c = Composer::new();
    for t_ms in WARM_UP {
        c.compose(
            &ComposeInput {
                t_ms,
                ..input(v, None)
            },
            136,
            40,
            NONE,
        );
    }
    c
}

fn draw(v: &FleetView, selected: Option<&str>, size: (u16, u16), caps: Caps) -> Frame {
    warmed(v).compose(&input(v, selected), size.0, size.1, caps)
}

/// The chars of a row, wide chars once.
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

/// Where the ships of `v` are drawn at k at `T0`, found by painting them on a scene of their
/// own; a new `harbour` first sees `v` at each of `WARM_UP`, as `warmed` does.
fn reference(harbour: &mut Harbour, v: &FleetView, k: i32) -> (Vec<Placed>, Vec<DrawnShip>) {
    if harbour.motion.is_empty() {
        for t in WARM_UP {
            ship_draws(v, harbour, t);
        }
    }
    let placed = ship_draws(v, harbour, T0).placed;
    let sprites: Vec<_> = placed.iter().map(|p| p.draw.clone()).collect();
    let drawn = Scene::new(k)
        .paint(&SceneInput {
            t_ms: T0,
            ships: &sprites,
            spotlight: None,
            alarm: false,
            ice: 0,
        })
        .1;
    (placed, drawn)
}

/// The cell (col, row) each label of `placed` starts at, as `place_labels` puts them at k, with
/// the brackets of ship `selected` (an index of `placed`) already on the grid.
fn label_cells(
    v: &FleetView,
    placed: &[Placed],
    drawn: &[DrawnShip],
    k: i32,
    selected: Option<usize>,
) -> Vec<(u16, u16)> {
    let boxes: Vec<LabelBox> = placed
        .iter()
        .zip(drawn)
        .map(|(p, d)| LabelBox {
            x0: d.x0,
            top: d.top,
            x1: d.x1,
            waterline: d.waterline,
            above: p.label_above,
        })
        .collect();
    let labels: Vec<Vec<Seg>> = placed
        .iter()
        .map(|p| ship_label(&v.ships[p.ship_idx], NOW_MS, &utc))
        .collect();
    let mut grid = TextGrid::new(COLS, ROWS);
    if let Some(i) = selected.filter(|&i| i < boxes.len()) {
        let (b, d) = (&boxes[i], &placed[i].draw);
        let view = View::new(k);
        let reach = ship_reach(&view, d, &drawn[i], &[]);
        let _ = b;
        Ring::round(reach, (2 * k, 4 * k), (1, 36)).reserve(&mut grid);
    }
    place_labels(&mut grid, &boxes, &labels, (2 * k, 4 * k), selected)
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect()
}

#[test]
fn fit_picks_fine_only_with_room_and_text_scaling() {
    assert_eq!(fit(272, 80, SCALE), Fit::Fine);
    assert_eq!(fit(272, 80, NONE), Fit::Coarse);
    assert_eq!(fit(271, 80, SCALE), Fit::Coarse);
    assert_eq!(fit(272, 79, SCALE), Fit::Coarse);
    assert_eq!(fit(136, 40, SCALE), Fit::Coarse);
    assert_eq!(fit(135, 40, SCALE), Fit::TooSmall);
    assert_eq!(fit(136, 39, SCALE), Fit::TooSmall);
}

#[test]
fn too_small_is_black_with_one_centred_message() {
    let v = two();
    let mut c = Composer::new();
    let f = c.compose(&input(&v, None), 100, 21, SCALE);
    let msg = "window too small: need 136 x 40, have 100 x 21";
    assert_eq!(
        text(&f, 10),
        format!("{}{msg}{}", " ".repeat(27), " ".repeat(27))
    );
    for row in (0..21).filter(|&r| r != 10) {
        assert_eq!(text(&f, row), " ".repeat(100), "row {row}");
    }
    let black = |c: u16, r: u16| matches!(f.get(c, r), Some(Cell::Glyph { style, .. }) if style.bg == Rgb::new(0, 0, 0));
    assert!(black(0, 0) && black(50, 10) && black(99, 20));
    assert_eq!(c.positions(), []);
    let narrow = draw(&v, None, (20, 3), SCALE);
    assert!(text(&narrow, 1).starts_with("window too small"));
}

#[test]
fn coarse_frame_puts_the_picture_labels_and_bars_where_they_belong() {
    let v = two();
    let f = draw(&v, Some("s1"), (150, 45), NONE);
    let (placed, drawn) = reference(&mut Harbour::default(), &v, 1);
    assert_eq!(placed.len(), 2);
    assert!(text(&f, 2).contains("2 sessions"), "{}", text(&f, 2));
    assert!(text(&f, 1).trim().is_empty() && text(&f, 0).trim().is_empty());
    let cells = label_cells(&v, &placed, &drawn, 1, Some(0));
    for (p, (col, row)) in placed.iter().zip(cells) {
        let want = plain(&ship_label(&v.ships[p.ship_idx], NOW_MS, &utc));
        let got: String = (7 + col..7 + col + 40)
            .filter_map(|c| match f.get(c, 2 + row) {
                Some(Cell::Glyph { ch, .. }) => Some(ch),
                _ => None,
            })
            .take(want.chars().count())
            .collect();
        assert_eq!(got, want);
    }
    let mine = frame_cells(&f);
    assert!(!mine.is_empty());
    let d = drawn[0];
    let (left, right) = (
        mine.iter().map(|c| c.0).min(),
        mine.iter().map(|c| c.0).max(),
    );
    assert!(
        i32::from(left.unwrap_or(u16::MAX)) <= d.x0 / 2 + 7
            && i32::from(right.unwrap_or(0)) >= d.x1 / 2
    );
    let other = draw(&v, Some("s2"), (150, 45), NONE);
    assert_ne!(frame_cells(&other), mine);
}

/// Whether every cell of the 136 x 40 frame `f` is the picture of a scene painted with
/// `spotlight`, the bar and the panel darkened: a cell is that picture's cell, or a text cell
/// on the picture's text backing.
fn shows_picture(f: &Frame, placed: &[Placed], spotlight: Option<usize>) -> bool {
    let sprites: Vec<_> = placed.iter().map(|p| p.draw.clone()).collect();
    shows_scene(f, &sprites, T0, spotlight)
}

/// `shows_picture` for the ships `sprites` at `t_ms`.
fn shows_scene(f: &Frame, sprites: &[ShipDraw], t_ms: u64, spotlight: Option<usize>) -> bool {
    shows_scene_after(&[], f, sprites, t_ms, spotlight)
}

/// `shows_scene` for a scene that has painted the frames of `history` first, each a list of
/// ships and a time: a flag that appeared on a ship in the picture is still running up its
/// halyard, and only a scene that saw the ship without it draws that.
fn shows_scene_after(
    history: &[(&[ShipDraw], u64)],
    f: &Frame,
    sprites: &[ShipDraw],
    t_ms: u64,
    spotlight: Option<usize>,
) -> bool {
    let mut scene = Scene::new(1);
    for &(ships, t_ms) in history {
        scene.paint(&SceneInput {
            t_ms,
            ships,
            spotlight,
            alarm: false,
            ice: 0,
        });
    }
    let (canvas, _) = scene.paint(&SceneInput {
        t_ms,
        ships: sprites,
        spotlight,
        alarm: false,
        ice: 0,
    });
    let shade = Rgb::new(8, 10, 16);
    canvas.rect((0, 0), (271, 3), shade, 184);
    canvas.rect((0, 148), (271, 159), shade, 220);
    let mut expect = blank(136, 40);
    encode(canvas, &mut expect, 0, 0);
    (0..40).all(|row| {
        (0..136).all(|col| {
            let got = f.get(col, row);
            shown(got) == shown(expect.get(col, row))
                || matches!(got, Some(Cell::Glyph { style, .. })
                    if style.bg == text_backing(canvas, col, row, 1))
        })
    })
}

/// The 8 colours an octant cell shows, `None` for any other cell. A composer that drew
/// earlier frames may draw a cell as its glyph's complement with the colours exchanged, or a
/// space in another foreground: the same picture as a fresh encode.
fn shown(cell: Option<Cell>) -> Option<[Rgb; 8]> {
    let Some(Cell::Glyph { ch, style }) = cell else {
        return None;
    };
    let ink = (0..=255u8).find(|&p| octant_char(p) == (ch, false))?;
    Some(std::array::from_fn(|i| {
        if ink >> i & 1 == 1 {
            style.fg
        } else {
            style.bg
        }
    }))
}

#[test]
fn the_top_bar_and_panel_rows_of_the_picture_are_darkened() {
    let f = draw(&view(Vec::new()), None, (136, 40), NONE);
    assert!(shows_picture(&f, &[], None));
}

#[test]
fn a_ship_without_a_slot_does_not_shift_the_others() {
    let mut ships: Vec<Session> = (1..=8)
        .map(|i| session(&format!("s{i}"), &format!("n{i}"), blocked(10 + i)))
        .collect();
    let mut c = warmed(&view(ships.clone()));
    let mut harbour = Harbour::default();
    // A second before `T0`, so the beam has finished swinging to the ship it ends on.
    let settled = view(ships.clone());
    let earlier = ComposeInput {
        t_ms: T0 - 1_000,
        ..input(&settled, None)
    };
    c.compose(&earlier, 136, 40, NONE);
    reference(&mut harbour, &settled, 1);
    // The ninth blocked ship comes first in the list but the pier is full.
    ships.insert(0, session("s0", "n0", blocked(99)));
    let v = view(ships);
    let f = c.compose(&input(&v, Some("s8")), 136, 40, NONE);
    let ids: Vec<&str> = c.positions().iter().map(|p| p.0.as_str()).collect();
    assert_eq!(ids, ["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"]);
    let (placed, drawn) = reference(&mut harbour, &v, 1);
    assert_eq!(placed.iter().map(|p| p.ship_idx).min(), Some(1));
    for (i, p) in placed.iter().enumerate() {
        assert_eq!(c.positions()[i].1, drawn[i].spot.0);
        assert_eq!(c.positions()[i].2, drawn[i].spot.1);
        assert_eq!(c.positions()[i].0, v.ships[p.ship_idx].id);
    }
    let cells = label_cells(&v, &placed, &drawn, 1, Some(7));
    for (p, (col, row)) in placed.iter().zip(&cells) {
        let name = &v.ships[p.ship_idx].name;
        assert!(
            text(&f, *row).contains(name.as_str()),
            "{name} at {col},{row}"
        );
    }
    // Without the selection frame, which the picture of a bare scene does not have.
    let bare = c.compose(&input(&v, None), 136, 40, NONE);
    assert!(shows_picture(&bare, &placed, Some(7)));
    assert!(!shows_picture(&bare, &placed, Some(6)));
    let d = drawn[7];
    let mine = frame_cells(&f);
    assert!(
        mine.iter().any(|c| i32::from(c.0) <= d.x0 / 2)
            && mine.iter().any(|c| i32::from(c.0) >= d.x1 / 2)
    );
}

/// Every cell of `f` drawn in a colour of the selection frame's line: the frame, found in the
/// finished frame.
pub(super) fn frame_cells(f: &Frame) -> Vec<(u16, u16)> {
    let on = |c: Rgb| crate::ui::frame::LEVELS.contains(&c);
    (0..f.rows())
        .flat_map(|r| (0..f.cols()).map(move |c| (c, r)))
        .filter(|&(c, r)| match f.get(c, r) {
            Some(Cell::Glyph { style, .. }) => on(style.fg) || on(style.bg),
            _ => false,
        })
        .collect()
}

#[test]
fn fine_frames_scale_the_label_chars() {
    let v = two();
    let f = draw(&v, None, (272, 80), SCALE);
    let (placed, drawn) = reference(&mut Harbour::default(), &v, 2);
    let (col, row) = label_cells(&v, &placed, &drawn, 2, None)[0];
    let first = plain(&ship_label(&v.ships[placed[0].ship_idx], NOW_MS, &utc))
        .chars()
        .next();
    let Some(Cell::Scaled { ch, scale, .. }) = f.get(col * 2, row * 2) else {
        panic!("not a scaled cell: {:?}", f.get(col * 2, row * 2));
    };
    assert_eq!((Some(ch), scale), (first, 2));
    assert_eq!(f.cols(), 272);
}

#[test]
fn fine_frames_are_centred_in_a_larger_window() {
    let v = two();
    let f = draw(&v, None, (280, 84), SCALE);
    assert_eq!(text(&f, 1).trim(), "");
    let g = draw(&v, None, (272, 80), SCALE);
    assert_eq!(f.get(4 + 100, 2 + 40), g.get(100, 40));
}

#[test]
fn positions_list_each_ship_once_and_composing_twice_agrees() {
    let v = two();
    let i = input(&v, Some("s1"));
    let mut c = warmed(&v);
    let a = c.compose(&i, 136, 40, NONE);
    let ids: Vec<String> = c.positions().iter().map(|p| p.0.clone()).collect();
    assert_eq!(ids, ["s1", "s2"]);
    assert!(c.positions().iter().all(|p| p.1 > 0 && p.2 > 0));
    assert_eq!(a, c.compose(&i, 136, 40, NONE));
    assert_eq!(a, draw(&v, Some("s1"), (136, 40), NONE));
}

#[test]
fn the_plan_limit_turns_the_alarm_on() {
    let mut v = two();
    let calm = draw(&v, None, (136, 40), NONE);
    v.plan_limit = Some(PlanLimit {
        window: "5h".into(),
        resets_at_s: 1_700_010_000,
    });
    assert_ne!(calm, draw(&v, None, (136, 40), NONE));
}

#[test]
fn no_control_char_reaches_the_frame_even_for_a_wide_name() {
    let v = view(vec![session("s1", "日本語日本語", Activity::Working)]);
    let f = draw(&v, Some("s1"), (136, 40), NONE);
    for row in 0..40 {
        assert!(!text(&f, row).contains('\0'), "row {row}");
    }
    assert!(text(&f, 37).contains("日本語"), "{}", text(&f, 37));
}

#[test]
fn notices_the_panel_and_the_rename_prompt_reach_the_frame() {
    let v = two();
    let notes = vec!["api needs you".to_string()];
    let mut i = input(&v, Some("s2"));
    i.notices = &notes;
    let f = warmed(&v).compose(&i, 136, 40, NONE);
    assert!(text(&f, 0).contains("api needs you"), "{}", text(&f, 0));
    assert!(text(&f, 37).contains("web"), "{}", text(&f, 37));
    assert!(
        text(&f, 38).contains("Enter: switch to it"),
        "{}",
        text(&f, 38)
    );
    let idle = draw(&v, None, (136, 40), NONE);
    assert!(text(&idle, 37).contains("ccworld"));
    assert!(!text(&idle, 0).contains("needs you"));
    let mut r = RenameState::new("s2", "web");
    r.buffer.push('x');
    i.rename = Some(&r);
    let f = warmed(&v).compose(&i, 136, 40, NONE);
    assert!(
        text(&f, 38).contains("rename web: webx"),
        "{}",
        text(&f, 38)
    );
    assert!(text(&f, 38).contains("Enter save"));
}

#[test]
fn tone_colours_and_the_scene_cache() {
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
    let mut scenes = Vec::new();
    scene_for(&mut scenes, 1);
    scene_for(&mut scenes, 2);
    scene_for(&mut scenes, 1);
    assert_eq!(scenes.len(), 2);
    assert_eq!(scene_for(&mut scenes, 2).view().k, 2);
}

#[test]
fn the_composer_times_effects_on_the_animation_clock_and_forgets_gone_ships() {
    let mut c = Composer::new();
    let at = |v, t_ms| ComposeInput {
        t_ms,
        ..input(v, None)
    };
    let calm = two();
    c.compose(&at(&calm, 0), 136, 40, NONE);
    assert_eq!(c.harbour.fx.len(), 2);
    let err = Activity::Error {
        message: "x".into(),
        since_ms: NOW_MS,
    };
    let v = view(vec![session("s2", "web", err)]);
    c.compose(&at(&v, 1_000), 136, 40, NONE);
    c.compose(&at(&v, 1_400), 136, 40, NONE);
    assert_eq!(c.harbour.fx.len(), 1);
    let fx = c.harbour.fx.ship_fx(&v.ships[0], &v, 1_400);
    assert_eq!(fx.error_ms, Some(400));
}

mod frame;
mod sailing;
