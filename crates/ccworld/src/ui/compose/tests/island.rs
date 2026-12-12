//! Tests for the keeper's label in the composed window: on the middle of the island at the
//! smallest window and the two the owner looks at, on the same cells while ships sail, clear of
//! every ship label and of the lighthouse's brackets, and gone with the keeper.

use super::*;
use crate::ui::labels::RESERVED;
use crate::ui::marker;

/// The keeper at work at a three-figure rate, which its label shows in 14 cells.
fn busy() -> Session {
    Session {
        tokens_per_min: 420,
        ..session("k", "keeper", Activity::Working)
    }
}

/// Ships anchored above the lighthouse, four berthed round the island, one at sea, and the
/// keeper working.
fn harbour() -> FleetView {
    let anchored = || Activity::Anchored {
        since_ms: NOW_MS - 600_000,
    };
    let mut v = view(vec![
        session("n1", "north-west", anchored()),
        session("s1", "south-east", anchored()),
        session("n2", "north-east", anchored()),
        session("p1", "api", blocked(40)),
        session("p2", "web", blocked(40)),
        session("p3", "docs", blocked(40)),
        session("p4", "cli", blocked(40)),
        session("f1", "fisher", Activity::Working),
    ]);
    v.keeper = Some(busy());
    v
}

/// The composer and the frames of `v` at `size` from the first frame to `T0`, as the window
/// shows them while the ships sail in and once they lie in their slots.
fn sail_in(v: &FleetView, selected: Option<&str>, size: (u16, u16)) -> (Composer, Vec<Frame>) {
    let mut c = Composer::new();
    let frames = (0..=T0 / 200)
        .map(|i| {
            let at = ComposeInput {
                t_ms: i * 200,
                ..input(v, selected)
            };
            c.compose(&at, size.0, size.1)
        })
        .collect();
    (c, frames)
}

/// Whether `c` is the marker's orange or that orange averaged with what lies beside it: a cell
/// holds two colours, so where a bar shares a cell with snow and rock the encoder blends them,
/// to (228, 135, 14) on the island at 272 x 80. Snow, rock, sea, the tower's red and white, the
/// lamp's yellow, hulls and the label's text and band all fail it.
fn orange(c: Rgb) -> bool {
    let (r, g, b) = (i32::from(c.r), i32::from(c.g), i32::from(c.b));
    r >= 150 && r - g >= 40 && g - b >= 40
}

/// How many of the four brackets of `m` (at `t_ms`, in a picture of 2 x 4 pixels a cell) show
/// in `f`: a bracket shows when both its arms do, in the marker's [`orange`], in a cell of the
/// corner's row up to two cells along and in a cell of the corner's column up to one row
/// across. A bracket whose bar is under text shows only the stub of its upright arm.
fn corners_shown(f: &Frame, m: Marker, t_ms: u64) -> usize {
    let o = m.outer_in(marker::phase(t_ms));
    let lit = |col: i32, row: i32| {
        let at = (u16::try_from(col), u16::try_from(row));
        let (Ok(col), Ok(row)) = at else {
            return false;
        };
        matches!(f.get(col, row), Some(Cell::Glyph { style, .. })
            if orange(style.fg) || orange(style.bg))
    };
    [
        (o.x0, o.y0, 1, 1),
        (o.x1, o.y0, -1, 1),
        (o.x0, o.y1, 1, -1),
        (o.x1, o.y1, -1, -1),
    ]
    .into_iter()
    .filter(|&(x, y, dx, dy)| {
        let (col, row) = (x.div_euclid(2), y.div_euclid(4));
        (0..3).any(|i| lit(col + i * dx, row)) && (0..2).any(|j| lit(col, row + j * dy))
    })
    .count()
}

#[test]
fn the_markers_orange_and_its_blends_pass_and_the_island_and_label_fail() {
    for c in [marker::FLARE, marker::LIT, marker::DIM] {
        assert!(orange(c), "{c:?}");
    }
    assert!(orange(Rgb::new(228, 135, 14)));
    for c in [
        Rgb::new(255, 255, 255),
        Rgb::new(203, 210, 224),
        Rgb::new(255, 103, 91),
        Rgb::new(255, 255, 149),
        Rgb::new(95, 58, 41),
        Rgb::new(9, 25, 48),
    ] {
        assert!(!orange(c), "{c:?}");
    }
}

/// The `len` chars of row `row` of `f` from column `col`.
fn cells(f: &Frame, col: u16, row: u16, len: usize) -> String {
    text(f, row).chars().skip(col.into()).take(len).collect()
}

#[test]
fn the_keepers_label_is_on_the_middle_of_the_island_while_ships_sail_and_lie_round_it() {
    let v = harbour();
    // One row under the island's middle, clear of the lighthouse's bottom brackets.
    for (size, (col, row)) in [((136, 40), (61, 22)), ((272, 80), (129, 41))] {
        let (_, frames) = sail_in(&v, None, size);
        for (i, f) in frames.iter().enumerate() {
            assert_eq!(
                cells(f, col, row, 14),
                "keeper 420/min",
                "{size:?} frame {i}"
            );
        }
        let last = frames.last().unwrap();
        // One row up is where the lighthouse's bottom brackets go, which holds no words.
        assert!(!text(last, row - 1).contains("keeper"), "{size:?}");
        let found: Vec<u16> = (0..size.1)
            .filter(|&r| text(last, r).contains("keeper 420/min"))
            .collect();
        assert_eq!(found, [row], "{size:?}");
    }
}

#[test]
fn a_selected_berthed_ship_and_the_lighthouse_keep_their_markers_with_the_keeper_running() {
    let v = harbour();
    let (mut c, frames) = sail_in(&v, Some("p2"), (136, 40));
    let last = frames.last().unwrap();
    let ship = c.marker().expect("a marker round p2");
    assert_eq!(corners_shown(last, ship, T0), 4);
    assert_eq!(cells(last, 61, 22, 14), "keeper 420/min");
    c.select_lighthouse(true);
    let lit = c.compose(&input(&v, None), 136, 40);
    let light = c.marker().expect("a marker round the lighthouse");
    assert_ne!(light, ship);
    assert_eq!(corners_shown(&lit, light, T0), 4);
    assert_eq!(cells(&lit, 61, 22, 14), "keeper 420/min");
}

/// With the keeper running and the lighthouse selected, the whole window shows all four of its
/// brackets in the marker's colour, in every phase of the blink, and the keeper's label whole
/// on the island under them.
#[test]
fn the_lighthouse_brackets_and_the_keepers_label_both_show_whole() {
    let v = harbour();
    for (size, (col, row)) in [((136, 40), (61, 22)), ((272, 80), (129, 41))] {
        let (mut c, _) = sail_in(&v, None, size);
        c.select_lighthouse(true);
        for step in 0..marker::CYCLE_FRAMES {
            let t_ms = T0 + 200 + step * marker::FRAME_MS;
            let at = ComposeInput {
                t_ms,
                ..input(&v, None)
            };
            let f = c.compose(&at, size.0, size.1);
            let light = c.marker().expect("a marker round the lighthouse");
            assert_eq!(corners_shown(&f, light, t_ms), 4, "{size:?} at {t_ms}");
            assert_eq!(cells(&f, col, row, 14), "keeper 420/min", "{size:?}");
            let o = light.outer_in(marker::phase(t_ms));
            assert!(4 * i32::from(row) > o.y1, "{size:?}: {o:?}");
        }
    }
}

/// Gives the first cell of a keeper's label, as the text layer of a `size` window places it
/// with the lighthouse's brackets where that window draws them. The scene is built once.
fn label_starts(size: (u16, u16)) -> impl Fn(Session) -> (u16, u16) {
    let pic = View::sized(size.0, size.1);
    let lamp = Scene::for_view(pic).lamp();
    let cell = pic.label_cell();
    let rows = (cell.1, (i32::from(size.1) - PANEL_ROWS) * cell.1 - 1);
    let lit = Marker::round(lighthouse_body(&pic, lamp), pic.k, rows);
    move |keeper| {
        let v = FleetView {
            keeper: Some(keeper),
            ..view(Vec::new())
        };
        let (_, named) = label_grid(
            &input(&v, None),
            None,
            &[],
            &[],
            (false, &lit),
            None,
            (&pic, cell, size),
        );
        let (col, row, _) = named.expect("a label");
        (col, row)
    }
}

/// The figures change from one second to the next, and a label that moved with their width
/// would slide about the island.
#[test]
fn a_figure_changing_width_leaves_the_keepers_label_on_its_first_cell() {
    let working = |tokens_per_min, subagents| Session {
        tokens_per_min,
        subagents,
        ..session("k", "keeper", Activity::Working)
    };
    for (size, start) in [((136, 40), (61, 22)), ((272, 80), (129, 41))] {
        let label_start = label_starts(size);
        for rate in [0, 7, 42, 137, 999, 1_000, 4_200, 10_000, 999_999] {
            for agents in [0, 1, 2, 12] {
                let got = label_start(working(rate, agents));
                assert_eq!(got, start, "{size:?}: {rate}/min, {agents} agents");
            }
        }
        // The age of a wait grows a digit, shrinks to a new unit and gains agents.
        let waiting = |secs, subagents| Session {
            subagents,
            ..session("k", "keeper", blocked(secs))
        };
        let first = label_start(waiting(9, 0));
        for (secs, agents) in [(10, 0), (59, 1), (60, 0), (600, 12), (7_200, 2)] {
            let got = label_start(waiting(secs, agents));
            assert_eq!(got, first, "{size:?}: {secs} s, {agents} agents");
        }
    }
}

#[test]
fn no_keeper_no_label_on_the_island() {
    let mut v = harbour();
    v.keeper = None;
    for size in [(136, 40), (272, 80)] {
        let (_, frames) = sail_in(&v, None, size);
        let last = frames.last().unwrap();
        assert!(
            !(0..size.1).any(|r| text(last, r).contains("keeper")),
            "{size:?}"
        );
    }
}

#[test]
fn a_long_label_at_the_smallest_window_is_whole_and_centred_without_its_agents() {
    let limited = Activity::Limited {
        resets_at_s: NOW_MS / 1000 + 3600,
        since_ms: NOW_MS,
    };
    let v = FleetView {
        keeper: Some(Session {
            subagents: 3,
            ..session("k", "keeper", limited)
        }),
        ..harbour()
    };
    let words = plain(&keeper_label(
        v.keeper.as_ref().unwrap(),
        NOW_MS,
        LocalTime::utc(),
    ));
    let len = words.chars().count();
    assert_eq!(words, "keeper limit · resets 01:00 · 3 agents");
    let (_, frames) = sail_in(&v, None, (136, 40));
    let last = frames.last().unwrap();
    // The island's middle is pixel 137.5, and a cell is 2 pixels, so the label's middle sits
    // there. "keeper limit · resets 01:00" is placed by a room of 29 cells, as each run of digits
    // counts for 3, so it starts at (275 - 29 * 2 + 2) / 4 = 54; the agents follow to the right. The row is one under the middle's, clear of the lighthouse's bottom brackets.
    assert_eq!(cells(last, 54, 22, len), words);
}

/// A selection marker that falls on the label's row leaves the label whole and keeps the rest of
/// its cells, and a ship label that wants the keeper's row is drawn under it, not over it.
#[test]
fn a_marker_on_the_keepers_row_is_kept_and_a_ship_label_stays_where_it_hangs() {
    let v = FleetView {
        keeper: Some(busy()),
        ..view(vec![session("s1", "api", blocked(40))])
    };
    let (placed, _) = reference(&mut Harbour::default(), &v, 1);
    let refs: Vec<&Placed> = placed.iter().collect();
    // A ship whose marker reaches row 21 and whose label hangs from row 22.
    let b = LabelAnchor {
        left: 132,
        below: 84,
        room: None,
    };
    let pic = View::sized(MIN_COLS, MIN_ROWS);
    let body = Rect {
        x0: 130,
        y0: 70,
        x1: 140,
        y1: 84,
    };
    let marker = Marker::round(body, 1, marker_rows(1));
    let (g, named) = label_grid(
        &input(&v, Some("s1")),
        Some("s1"),
        &refs,
        &[b],
        (false, &nowhere()),
        Some(marker),
        (&pic, (2, 4), (MIN_COLS, MIN_ROWS)),
    );
    assert_eq!(named, Some((61, 21, 14)));
    let kept = marker.cells((2, 4), (MIN_COLS, MIN_ROWS));
    assert!(
        kept.iter()
            .any(|&(col, row)| row == 21 && (61..75).contains(&col))
    );
    let words: String = (61..75)
        .filter_map(|col| g.get(col, 21).map(|c| c.0))
        .collect();
    assert_eq!(words, "keeper 420/min");
    let off_name = |&&(col, row): &&(u16, u16)| row != 21 || !(61..75).contains(&col);
    assert!(kept.iter().filter(off_name).count() > 0);
    for &(col, row) in kept.iter().filter(off_name) {
        assert_eq!(g.get(col, row).map(|c| c.0), Some(RESERVED), "{col},{row}");
    }
    // The ship's label hangs under its hull in row 22, where no bracket reaches, and is not on
    // the keeper's row.
    let label = plain(&ship_label(&v.ships[0], NOW_MS, LocalTime::utc()));
    let row_of = |r: u16| -> String {
        (0..MIN_COLS)
            .filter_map(|col| g.get(col, r).map(|c| c.0))
            .collect()
    };
    assert!(!row_of(21).contains(&label), "{}", row_of(21));
    assert!(row_of(22).contains(&label), "{}", row_of(22));
}
