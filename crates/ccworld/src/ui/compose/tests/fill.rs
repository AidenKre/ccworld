//! Tests that the picture fills the window: no cell of a frame is left black and blank, the
//! top bar is on the first row and the panel's frame on the last, ships and the island keep
//! their size in cells as the window grows, the selection marker keeps between that window's
//! bar and panel, and a composer keeps one scene whatever the windows it has drawn.

use super::*;
use crate::world::geo::{CX, CY};

/// Whether the cell at (`col`, `row`) is the blank black one a window's border is made of.
fn is_border(f: &Frame, col: u16, row: u16) -> bool {
    matches!(
        f.get(col, row),
        Some(Cell::Glyph { ch: ' ', style }) if style.bg == Rgb::new(0, 0, 0)
    )
}

/// The ships of `v` as the scene of `scene` draws them at `T0`, and the scene's lamp.
fn drawn_in(v: &FleetView, mut scene: Scene) -> (Vec<DrawnShip>, (i32, i32)) {
    let mut harbour = Harbour::default();
    for t in WARM_UP {
        ship_draws(v, &mut harbour, t);
    }
    let sprites: Vec<_> = ship_draws(v, &mut harbour, T0)
        .placed
        .iter()
        .map(|p| p.draw.clone())
        .collect();
    let input = SceneInput {
        t_ms: T0,
        ships: &sprites,
        spotlight: None,
        alarm: false,
        ice: 0,
    };
    (scene.paint(&input).1, scene.lamp())
}

#[test]
fn a_window_bigger_than_the_smallest_has_no_blank_border() {
    let v = two();
    for (cols, rows) in [(136, 40), (137, 41), (204, 60), (272, 80), (400, 120)] {
        let f = draw(&v, None, (cols, rows));
        assert_eq!((f.cols(), f.rows()), (cols, rows));
        let blank = (0..rows)
            .flat_map(|r| (0..cols).map(move |c| (c, r)))
            .find(|&(c, r)| is_border(&f, c, r));
        assert_eq!(blank, None, "{cols} x {rows}");
    }
}

#[test]
fn the_bars_are_on_the_first_and_last_rows_and_span_the_window() {
    let v = two();
    for (cols, rows) in [(136, 40), (137, 43), (204, 60), (272, 80)] {
        let f = draw(&v, Some("s1"), (cols, rows));
        let (top, last) = (text(&f, 0), text(&f, rows - 1));
        assert!(top.contains("2 sessions"), "{cols} x {rows}: {top}");
        assert!(top.chars().count() >= usize::from(cols) - 1);
        assert!(last.starts_with('╰') && last.ends_with('╯'), "{last}");
        assert_eq!(last.chars().count(), usize::from(cols));
        let title = text(&f, rows - 3);
        assert!(title.starts_with('╭') && title.ends_with('╮'), "{title}");
        assert!(title.contains("api"), "{title}");
    }
}

#[test]
fn ships_and_the_island_keep_their_size_in_cells_in_a_bigger_window() {
    let v = two();
    let (small, small_lamp) = drawn_in(&v, Scene::new(1));
    let (big, big_lamp) = drawn_in(&v, Scene::for_view(View::sized(272, 80)));
    assert_eq!(small.len(), 2);
    for (a, b) in small.iter().zip(&big) {
        assert_eq!(a.x1 - a.x0, b.x1 - b.x0);
        assert_eq!(a.waterline - a.top, b.waterline - b.top);
    }
    // The island stays in the middle of the picture, the same distance from its edge in
    // pixels that it was from the middle, so it is as many cells wide.
    assert_eq!(small_lamp.0 - 136, big_lamp.0 - 272);
    let (pic, wide) = (View::sized(136, 40), View::sized(272, 80));
    assert_eq!(pic.label_cell(), wide.label_cell());
    assert_eq!(wide.to_screen(CX, CY).0, 2 * pic.to_screen(CX, CY).0);
}

#[test]
fn in_a_big_window_the_marker_is_held_by_that_windows_panel_not_the_smallest_ones() {
    // A done ship lies at the calm dock, south of the island, which in a window this tall is
    // below where the panel of a 136 x 40 window would start.
    let v = view(vec![
        session("s1", "api", Activity::Done { since_ms: 1 }),
        session("s2", "web", Activity::Working),
    ]);
    let pic = View::sized(272, 80);
    let mut scene = Scene::for_view(pic);
    let mut harbour = Harbour::default();
    harbour.resize(scene.view());
    for t in WARM_UP {
        ship_draws(&v, &mut harbour, t);
    }
    let sprites: Vec<_> = ship_draws(&v, &mut harbour, T0)
        .placed
        .iter()
        .map(|p| p.draw.clone())
        .collect();
    let input_at = SceneInput {
        t_ms: T0,
        ships: &sprites,
        spotlight: None,
        alarm: false,
        ice: 0,
    };
    let drawn = scene.paint(&input_at).1;
    let mut c = warmed(&v);
    c.compose(&input(&v, Some("s1")), 272, 80);
    let marker = c.marker().expect("a marker round s1");
    // Under the one row of the top bar, above the three of the panel, at this window's height.
    assert_eq!(
        marker,
        Marker::round(drawn[0].body, 1, (4, 4 * (80 - 3) - 1))
    );
    // This ship lies below where the panel of a 136 x 40 window would start, and its brackets
    // are whole there.
    assert!(marker.outer.y0 > marker_rows(1).1, "{marker:?}");
    assert_eq!(centre_gap(marker.outer, drawn[0].body), (0, 0));
}

#[test]
fn resizing_there_and_back_leaves_one_scene_and_the_same_frame() {
    let v = two();
    let i = input(&v, Some("s1"));
    let mut c = warmed(&v);
    assert_eq!(c.compose(&i, 136, 40).cols(), 136);
    assert_eq!(c.scene.as_ref().map(|s| s.0), Some((136, 40)));
    let wide = c.compose(&i, 204, 60);
    assert_eq!(c.scene.as_ref().map(|s| s.0), Some((204, 60)));
    assert_eq!((wide.cols(), wide.rows()), (204, 60));
    // Each size starts the encoder afresh, so the same window twice is drawn the same, cell
    // for cell, however many sizes lay between.
    let first = c.compose(&i, 136, 40);
    let _ = c.compose(&i, 204, 60);
    let _ = c.compose(&i, 100, 30);
    let last = c.compose(&i, 136, 40);
    assert_eq!(c.scene.as_ref().map(|s| s.0), Some((136, 40)));
    assert_eq!(last, first);
}

#[test]
fn a_window_too_small_keeps_the_scene_it_had() {
    let v = two();
    let mut c = warmed(&v);
    let _ = c.compose(&input(&v, None), 204, 60);
    let _ = c.compose(&input(&v, None), 135, 60);
    assert_eq!(c.scene.as_ref().map(|s| s.0), Some((204, 60)));
}
