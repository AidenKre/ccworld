//! The Rust scene at k = 1 must look like the reference picture: its 8 x 8 block means are
//! compared with a coarse table made once from the reference, which tolerates the different
//! random streams (snow, sea sparkle) but catches misplaced art, a wrong palette and flipped axes.
//!
//! The table is `tests/data/scene-k1-blocks.txt`: 20 rows of 34 `rrggbb` blocks, ships excluded.
//! The island of ADR 0039 is not the reference's: the blocks it changed were taken from this
//! renderer's own picture once that had been looked at, and the rest are the reference's.

use ccworld::world::canvas::Canvas;
use ccworld::world::scene::{Scene, SceneInput};
use scene_table::{BX, BY, Block, parse};

#[path = "../src/gallery/scene_table.rs"]
mod scene_table;

/// Pixels on a block side.
const SIDE: i32 = 8;
/// Largest per-channel difference that still counts as the same colour.
const TOLERANCE: u8 = 20;
/// Block rows holding the bar and panel darkening that this layer does not draw.
const SKIPPED_ROWS: [usize; 3] = [0, 18, 19];
/// Share of compared blocks that must match, in percent.
const PASS_PERCENT: usize = 95;

/// The whole table, row by row.
type Table = Vec<Vec<Block>>;

/// The integer per-channel mean of every 8 x 8 block of the canvas.
fn means(canvas: &Canvas) -> Table {
    (0..BY)
        .map(|by| (0..BX).map(|bx| block_mean(canvas, bx, by)).collect())
        .collect()
}

/// The mean of one block; a pixel outside the canvas counts as black.
fn block_mean(canvas: &Canvas, bx: usize, by: usize) -> Block {
    let mut sum = [0u32; 3];
    let (x0, y0) = (
        i32::try_from(bx).unwrap_or(0) * SIDE,
        i32::try_from(by).unwrap_or(0) * SIDE,
    );
    for y in y0..y0 + SIDE {
        for x in x0..x0 + SIDE {
            let c = canvas.get(x, y).unwrap_or_default();
            for (s, v) in sum.iter_mut().zip([c.r, c.g, c.b]) {
                *s += u32::from(v);
            }
        }
    }
    sum.map(|s| u8::try_from(s / 64).unwrap_or(u8::MAX))
}

/// Whether two blocks agree on every channel within the tolerance.
fn close(a: Block, b: Block) -> bool {
    a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= TOLERANCE)
}

/// The match result: the map (`.` match, `X` miss, `-` skipped), matches, and blocks compared.
fn compare(want: &Table, got: &Table) -> (String, usize, usize) {
    let (mut map, mut hits, mut total) = (String::new(), 0, 0);
    for (by, (wr, gr)) in want.iter().zip(got).enumerate() {
        for (&w, &g) in wr.iter().zip(gr) {
            map.push(if SKIPPED_ROWS.contains(&by) {
                '-'
            } else {
                total += 1;
                if close(w, g) {
                    hits += 1;
                    '.'
                } else {
                    'X'
                }
            });
        }
        map.push('\n');
    }
    (map, hits, total)
}

/// Whether `hits` of `total` reach the pass share.
fn passes(hits: usize, total: usize) -> bool {
    hits * 100 >= PASS_PERCENT * total
}

/// A table of one colour.
fn flat(c: Block) -> Table {
    vec![vec![c; BX]; BY]
}

/// The scene as the reference is made: still, no ships.
fn paint() -> (Scene, Canvas) {
    let mut scene = Scene::new(1);
    let input = SceneInput {
        t_ms: 0,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice: 0,
    };
    let canvas = scene.paint(&input).0.clone();
    (scene, canvas)
}

/// The blocks around the lamp and the tower under it, which are too few to move the 95% share
/// but must each match: a missing lighthouse would otherwise pass.
fn lighthouse_matches(want: &Table, got: &Table, lamp: (i32, i32)) -> bool {
    let (bx, by) = (
        usize::try_from(lamp.0 / SIDE),
        usize::try_from(lamp.1 / SIDE),
    );
    let (Ok(bx), Ok(by)) = (bx, by) else {
        return false;
    };
    (by..=by + 2).all(|y| (bx - 1..=bx + 1).all(|x| close(want[y][x], got[y][x])))
}

#[test]
fn the_scene_matches_the_reference() {
    const PNG: &str = concat!(env!("CARGO_TARGET_TMPDIR"), "/art_scene.png");
    let want = parse(include_str!("data/scene-k1-blocks.txt")).expect("the table parses");
    let (scene, canvas) = paint();
    std::fs::write(PNG, canvas.to_png()).expect("the look-review PNG is written");
    let got = means(&canvas);
    let (map, hits, total) = compare(&want, &got);
    assert!(
        passes(hits, total),
        "{hits} of {total} blocks match (picture: {PNG})\n{map}"
    );
    assert!(
        lighthouse_matches(&want, &got, scene.lamp()),
        "the lighthouse blocks differ (picture: {PNG})\n{map}"
    );
}

#[test]
fn a_scene_without_its_lighthouse_fails_the_lighthouse_check() {
    let want = parse(include_str!("data/scene-k1-blocks.txt")).expect("the table parses");
    let (scene, mut canvas) = paint();
    let lamp = scene.lamp();
    assert!(lighthouse_matches(&want, &means(&canvas), lamp));
    // Sea-coloured rectangle over the lamp and the tower under it.
    let sea = canvas.get(lamp.0 + 20, lamp.1).expect("a sea pixel");
    for y in lamp.1 - 4..lamp.1 + 22 {
        for x in lamp.0 - 5..=lamp.0 + 5 {
            canvas.set(x, y, sea);
        }
    }
    let (_, hits, total) = compare(&want, &means(&canvas));
    assert!(
        passes(hits, total),
        "a missing lighthouse alone passes the 95% share"
    );
    assert!(!lighthouse_matches(&want, &means(&canvas), lamp));
}

#[test]
fn a_difference_of_20_matches_and_21_does_not() {
    assert!(close([10, 10, 10], [30, 0, 10]));
    assert!(!close([10, 10, 10], [31, 10, 10]));
    assert!(!close([10, 10, 10], [10, 10, 31]));
}

#[test]
fn ninety_five_percent_of_578_passes() {
    assert!(passes(550, 578));
    assert!(!passes(549, 578));
}

#[test]
fn rows_0_18_and_19_are_never_compared() {
    let mut got = flat([0, 0, 0]);
    for row in SKIPPED_ROWS {
        got[row] = vec![[255, 255, 255]; BX];
    }
    let (map, hits, total) = compare(&flat([0, 0, 0]), &got);
    assert_eq!((hits, total), (578, 578));
    assert_eq!(map.lines().count(), BY);
    assert!(map.lines().nth(18).is_some_and(|l| l == "-".repeat(BX)));
}

#[test]
fn a_miss_shows_in_the_map() {
    let mut got = flat([0, 0, 0]);
    got[5][7] = [200, 0, 0];
    let (map, hits, total) = compare(&flat([0, 0, 0]), &got);
    assert_eq!((hits, total), (577, 578));
    assert_eq!(map.lines().nth(5).and_then(|l| l.chars().nth(7)), Some('X'));
}

#[test]
fn block_means_floor_the_sum() {
    let mut c = Canvas::new(272, 160);
    c.set(
        0,
        0,
        ccworld_term::Rgb {
            r: 255,
            g: 64,
            b: 63,
        },
    );
    assert_eq!(block_mean(&c, 0, 0), [3, 1, 0]);
    assert_eq!(block_mean(&c, 1, 0), [0, 0, 0]);
}
