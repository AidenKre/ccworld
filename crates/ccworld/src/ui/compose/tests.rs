//! Tests for the art composer: the fit rule, the too-small message, where the picture, labels,
//! marker and bars land, and the index mapping when a ship has no slot.

use super::*;
use crate::model::types::{Activity, BlockReason, Compaction, PlanLimit, Session};
use crate::render::octant::{encode, octant_char, text_backing};
use crate::ui::labels::{LabelBox, PANEL_ROWS, RESERVED, TextGrid, place_labels};
use crate::ui::text::{LocalTime, Seg, keeper_label, keeper_room, ship_label};
use crate::world::dory::Crews;
use crate::world::effects::OLD_MS;
use crate::world::extent::Rect;
use crate::world::fleet_draw::{DrawnShip, ShipDraw};
use crate::world::geo::View;
use ccworld_term::Cell;
use picture::{shown, shows_marked, shows_picture, shows_scene, shows_scene_after};

mod berthless;
mod countdown;
mod creep;
mod fill;
mod frames;
mod gap;
mod ice;
mod island;
mod lighthouse;
mod overlap;
mod picture;
mod resize;
mod sea_ahead;
mod size;
mod spacing;

const NOW_MS: u64 = 1_700_006_400_000;
/// The animation clock of most frames here: by then the ships `warmed` saw lie in their slots.
const T0: u64 = 6_000;
/// The frames `warmed` composes before `T0`: three routes a call, so nine ships set off.
const WARM_UP: [u64; 3] = [0, 200, 400];

fn session(id: &str, name: &str, activity: Activity) -> Session {
    Session {
        id: id.into(),
        pid: 1,
        cwd: "x".into(),
        name: name.into(),
        activity,
        model: Some("opus".into()),
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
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
        local: LocalTime::utc(),
        t_ms: T0,
        sea_ice: SeaIce::Auto,
        ice_start: 0,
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
        );
    }
    c
}

fn draw(v: &FleetView, selected: Option<&str>, size: (u16, u16)) -> Frame {
    warmed(v).compose(&input(v, selected), size.0, size.1)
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

/// The pixel rows the marker keeps between at k: under the top bar, above the panel.
fn marker_rows(k: i32) -> (i32, i32) {
    (4 * k, 4 * k * (i32::from(MIN_ROWS) - 3) - 1)
}

/// A lighthouse marker wholly above the picture, so it touches no cell of the label grid.
fn nowhere() -> Marker {
    let body = Rect {
        x0: -100,
        y0: -100,
        x1: -90,
        y1: -90,
    };
    Marker::round(body, 1, (-200, -50))
}

/// The doubled difference between the middles of `a` and `b`, along x and y: at most 2 when
/// they are within a pixel of each other.
fn centre_gap(a: Rect, b: Rect) -> (i32, i32) {
    (
        ((a.x0 + a.x1) - (b.x0 + b.x1)).abs(),
        ((a.y0 + a.y1) - (b.y0 + b.y1)).abs(),
    )
}

/// The cell (col, row) each label of `placed` starts at, as `place_labels` puts them at k, with
/// the cells of the marker of ship `selected` (an index of `placed`) already reserved.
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
        .map(|p| ship_label(&v.ships[p.ship_idx], NOW_MS, LocalTime::utc()))
        .collect();
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    if let Some(d) = selected.and_then(|i| drawn.get(i)) {
        Marker::round(d.body, k, marker_rows(k)).reserve(&mut grid, (2 * k, 4 * k));
    }
    place_labels(&mut grid, &boxes, &labels, (2 * k, 4 * k), selected)
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect()
}

#[test]
fn fit_holds_the_picture_in_any_window_of_136_x_40_or_more() {
    assert_eq!(fit(272, 80), Fit::Fits);
    assert_eq!(fit(137, 41), Fit::Fits);
    assert_eq!(fit(271, 80), Fit::Fits);
    assert_eq!(fit(272, 79), Fit::Fits);
    assert_eq!(fit(136, 40), Fit::Fits);
    assert_eq!(fit(135, 40), Fit::TooSmall);
    assert_eq!(fit(136, 39), Fit::TooSmall);
}

#[test]
fn too_small_is_black_with_one_centred_message() {
    let v = two();
    let mut c = Composer::new();
    let f = c.compose(&input(&v, None), 100, 21);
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
    let narrow = draw(&v, None, (20, 3));
    assert!(text(&narrow, 1).starts_with("window too small"));
}

#[test]
fn coarse_frame_puts_the_picture_labels_and_bars_where_they_belong() {
    let v = two();
    let f = draw(&v, Some("s1"), (136, 40));
    let (placed, drawn) = reference(&mut Harbour::default(), &v, 1);
    assert_eq!(placed.len(), 2);
    assert!(text(&f, 0).contains("2 sessions"), "{}", text(&f, 0));
    assert!(text(&f, 39).contains("╰") && text(&f, 39).contains("╯"));
    let cells = label_cells(&v, &placed, &drawn, 1, Some(0));
    for (p, (col, row)) in placed.iter().zip(cells) {
        let want = plain(&ship_label(&v.ships[p.ship_idx], NOW_MS, LocalTime::utc()));
        let got: String = (col..col + 40)
            .filter_map(|c| match f.get(c, row) {
                Some(Cell::Glyph { ch, .. }) => Some(ch),
                _ => None,
            })
            .take(want.chars().count())
            .collect();
        assert_eq!(got, want);
    }
    // The marker is round the first ship, centred on it, and painted: the cells it lies on
    // differ from those of a frame with nothing selected.
    let mut composer = warmed(&v);
    composer.compose(&input(&v, Some("s1")), 136, 40);
    let marker = composer.marker().expect("a marker round s1");
    assert_eq!(marker, Marker::round(drawn[0].body, 1, marker_rows(1)));
    assert!(centre_gap(marker.outer, drawn[0].body) <= (0, 0));
    let (c0, r0) = marker.cells((2, 4), (136, 40))[0];
    let bare = draw(&v, None, (136, 40));
    assert_ne!(f.get(c0, r0), bare.get(c0, r0));
    let mut other = warmed(&v);
    other.compose(&input(&v, Some("s2")), 136, 40);
    assert_eq!(
        other.marker(),
        Some(Marker::round(drawn[1].body, 1, marker_rows(1)))
    );
    assert_ne!(other.marker(), composer.marker());
}

#[test]
fn the_top_bar_and_panel_rows_of_the_picture_are_darkened() {
    let f = draw(&view(Vec::new()), None, (136, 40));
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
    c.compose(&earlier, 136, 40);
    reference(&mut harbour, &settled, 1);
    // The ninth blocked ship comes first in the list but the pier is full.
    ships.insert(0, session("s0", "n0", blocked(99)));
    let v = view(ships);
    let f = c.compose(&input(&v, Some("s8")), 136, 40);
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
    let marker = c.marker().expect("a marker round s8");
    assert!(shows_marked(&f, &placed, Some(7), marker));
    assert!(!shows_marked(&f, &placed, Some(6), marker));
    assert!(!shows_picture(&f, &placed, Some(7)));
    assert_eq!(
        c.marker(),
        Some(Marker::round(drawn[7].body, 1, marker_rows(1)))
    );
}

#[test]
fn a_big_frame_draws_its_labels_at_scale_one() {
    let v = two();
    let f = draw(&v, None, (272, 80));
    assert_eq!((f.cols(), f.rows()), (272, 80));
    let scaled = (0..80).flat_map(|r| (0..272).map(move |c| (c, r)));
    assert!(
        scaled
            .clone()
            .all(|(c, r)| !matches!(f.get(c, r), Some(Cell::Scaled { .. })))
    );
    let said = |name: &str| (0..80).any(|r| text(&f, r).contains(name));
    assert!(said(&v.ships[0].name) && said(&v.ships[1].name));
}

#[test]
fn a_larger_window_is_filled_to_its_last_row_and_column() {
    let v = two();
    let f = draw(&v, None, (280, 84));
    assert!(text(&f, 0).contains("2 sessions"), "{}", text(&f, 0));
    let last = text(&f, 83);
    assert!(last.starts_with('╰') && last.ends_with('╯'), "{last}");
    assert_eq!(last.chars().count(), 280);
    assert!(text(&f, 81).starts_with('╭') && text(&f, 81).ends_with('╮'));
}

#[test]
fn positions_list_each_ship_once_and_composing_twice_agrees() {
    let v = two();
    let i = input(&v, Some("s1"));
    let mut c = warmed(&v);
    let a = c.compose(&i, 136, 40);
    let ids: Vec<String> = c.positions().iter().map(|p| p.0.clone()).collect();
    assert_eq!(ids, ["s1", "s2"]);
    assert!(c.positions().iter().all(|p| p.1 > 0 && p.2 > 0));
    assert_eq!(a, c.compose(&i, 136, 40));
    assert_eq!(a, draw(&v, Some("s1"), (136, 40)));
}

#[test]
fn the_plan_limit_turns_the_alarm_on() {
    let mut v = two();
    let calm = draw(&v, None, (136, 40));
    v.plan_limit = Some(PlanLimit {
        window: "5h".into(),
        resets_at_s: 1_700_010_000,
    });
    assert_ne!(calm, draw(&v, None, (136, 40)));
}

#[test]
fn no_control_char_reaches_the_frame_even_for_a_wide_name() {
    let v = view(vec![session("s1", "日本語日本語", Activity::Working)]);
    let f = draw(&v, Some("s1"), (136, 40));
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
    let f = warmed(&v).compose(&i, 136, 40);
    assert!(text(&f, 0).contains("api needs you"), "{}", text(&f, 0));
    assert!(text(&f, 37).contains("web"), "{}", text(&f, 37));
    assert!(
        text(&f, 38).contains("Enter: switch to it"),
        "{}",
        text(&f, 38)
    );
    let idle = draw(&v, None, (136, 40));
    assert!(text(&idle, 37).contains("ccworld"));
    assert!(!text(&idle, 0).contains("needs you"));
    let mut r = RenameState::new("s2", "web");
    r.buffer.push('x');
    i.rename = Some(&r);
    let f = warmed(&v).compose(&i, 136, 40);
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
    let mut held = None;
    assert_eq!(scene_for(&mut held, (204, 60)).view().w, 408);
    let first: *const Scene = scene_for(&mut held, (204, 60));
    assert!(std::ptr::eq(first, scene_for(&mut held, (204, 60))));
    assert_eq!(scene_for(&mut held, (136, 40)).view().w, 272);
    assert_eq!(held.as_ref().map(|h| h.0), Some((136, 40)));
}

#[test]
fn the_composer_times_effects_on_the_animation_clock_and_forgets_gone_ships() {
    let mut c = Composer::new();
    let at = |v, t_ms| ComposeInput {
        t_ms,
        ..input(v, None)
    };
    let calm = two();
    c.compose(&at(&calm, 0), 136, 40);
    assert_eq!(c.harbour.fx.len(), 2);
    let err = Activity::Error {
        message: "x".into(),
        since_ms: NOW_MS,
    };
    let v = view(vec![session("s2", "web", err)]);
    c.compose(&at(&v, 1_000), 136, 40);
    c.compose(&at(&v, 1_400), 136, 40);
    assert_eq!(c.harbour.fx.len(), 1);
    let fx = c.harbour.fx.ship_fx(&v.ships[0], &v, 1_400);
    assert_eq!(fx.error_ms, Some(400));
}

#[test]
fn effects_that_began_while_nothing_was_drawn_are_old_after_settling() {
    let mut c = Composer::new();
    let at = |v, t_ms| ComposeInput {
        t_ms,
        ..input(v, None)
    };
    let calm = two();
    c.compose(&at(&calm, 0), 136, 40);
    let hit = |since_ms| {
        let activity = Activity::Error {
            message: "x".into(),
            since_ms,
        };
        let mut s = session("s2", "web", activity);
        s.compaction = Some(Compaction {
            at_ms: since_ms,
            pre_tokens: None,
        });
        view(vec![s])
    };
    let unseen = hit(NOW_MS);
    c.settle();
    c.compose(&at(&unseen, 9_000), 136, 40);
    let fx = c.harbour.fx.ship_fx(&unseen.ships[0], &unseen, 9_000);
    assert_eq!((fx.error_ms, fx.compacted_ms), (Some(OLD_MS), None));
    let seen = hit(NOW_MS + 1);
    c.compose(&at(&seen, 9_200), 136, 40);
    let fx = c.harbour.fx.ship_fx(&seen.ships[0], &seen, 9_200);
    assert_eq!((fx.error_ms, fx.compacted_ms), (Some(0), Some(0)));
}

mod sailing;
