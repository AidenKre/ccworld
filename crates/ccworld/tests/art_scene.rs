//! The Rust scene at k = 1 must look like the reference picture: its 8 x 8 block means are
//! compared with a coarse table made once from the reference, which tolerates the different
//! random streams (snow, sea sparkle) but catches misplaced art, a wrong palette and flipped axes.
//!
//! The table is `tests/data/scene-k1-blocks.txt`: 20 rows of 34 `rrggbb` blocks, ships excluded.

use ccworld::world::canvas::Canvas;
use ccworld::world::scene::{Scene, SceneInput};

/// Block columns across the scene.
const BX: usize = 34;
/// Block rows down the scene.
const BY: usize = 20;
/// Pixels on a block side.
const SIDE: i32 = 8;
/// Largest per-channel difference that still counts as the same colour.
const TOLERANCE: u8 = 20;
/// Block rows holding the bar and panel darkening that this layer does not draw.
const SKIPPED_ROWS: [usize; 3] = [0, 18, 19];
/// Share of compared blocks that must match, in percent.
const PASS_PERCENT: usize = 95;

/// One block's mean colour.
type Block = [u8; 3];
/// The whole table, row by row.
type Table = Vec<Vec<Block>>;

/// Parses the table text: a comment line, then exactly `BY` rows of `BX` hex tokens.
fn parse(text: &str) -> Result<Table, String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != BY + 1 || !lines.first().is_some_and(|l| l.starts_with('#')) {
        return Err(format!(
            "expected a comment line and {BY} rows, got {} lines",
            lines.len()
        ));
    }
    lines
        .iter()
        .enumerate()
        .skip(1)
        .map(|(n, line)| {
            let row: Result<Vec<Block>, String> = line
                .split(' ')
                .map(|t| token(t).ok_or_else(|| format!("line {}: bad token {t:?}", n + 1)))
                .collect();
            row.and_then(|r| {
                if r.len() == BX {
                    Ok(r)
                } else {
                    Err(format!("line {}: {} tokens, want {BX}", n + 1, r.len()))
                }
            })
        })
        .collect()
}

/// One `rrggbb` token (lower-case hex only), or `None`.
fn token(t: &str) -> Option<Block> {
    let ok = t.len() == 6
        && t.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let part = |i: usize| t.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    if ok {
        Some([part(0)?, part(2)?, part(4)?])
    } else {
        None
    }
}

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

#[test]
fn the_scene_matches_the_reference() {
    let want = parse(include_str!("data/scene-k1-blocks.txt")).expect("the table parses");
    let mut scene = Scene::new(1);
    let input = SceneInput {
        t_ms: 0,
        ships: &[],
        spotlight: None,
        alarm: false,
    };
    let canvas = scene.paint(&input).0;
    std::fs::write(
        concat!(env!("CARGO_TARGET_TMPDIR"), "/art_scene.png"),
        canvas.to_png(),
    )
    .expect("the look-review PNG is written");
    let (map, hits, total) = compare(&want, &means(canvas));
    assert!(passes(hits, total), "{hits} of {total} blocks match\n{map}");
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
fn the_table_parses_strictly() {
    let row = vec!["0a1b2c"; BX].join(" ");
    let good = format!("# c\n{}\n", vec![row.as_str(); BY].join("\n"));
    let table = parse(&good).expect("good table");
    assert_eq!(table[19][33], [0x0a, 0x1b, 0x2c]);
    assert!(
        parse(&good.replacen("# c\n", "", 1)).is_err(),
        "no comment line"
    );
    assert!(
        parse(&good.replacen("0a1b2c", "0A1B2C", 1))
            .unwrap_err()
            .contains("line 2")
    );
    assert!(
        parse(&good.replacen("0a1b2c", "0a1b2", 1))
            .unwrap_err()
            .contains("line 2")
    );
    assert!(
        parse(&good.replacen(" 0a1b2c", "", 1))
            .unwrap_err()
            .contains("line 2")
    );
    assert!(parse(&format!("{good}{row}\n")).is_err(), "21 rows");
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
