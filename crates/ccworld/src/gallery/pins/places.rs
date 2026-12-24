//! Tests of what a pin catches and what it says: every pixel of every tick is held, and a
//! difference is named by its tile and its ticks.
//!
//! Must not know: how an entry draws.

use super::*;

/// A frame of the given size with every pixel different from its neighbours.
fn frame(width: u16, height: u16, tick: u8) -> RgbFrame {
    let px = (0..usize::from(width) * usize::from(height))
        .map(|i| Rgb {
            r: u8::try_from(i % 251).unwrap(),
            g: u8::try_from(i / 251).unwrap(),
            b: tick,
        })
        .collect();
    RgbFrame { width, height, px }
}

#[test]
fn every_pixel_of_every_tick_is_pinned_by_one_tile_and_one_span() {
    // Neither side divides by the tiles and the ticks do not divide by the spans.
    let frames: Vec<RgbFrame> = (0..11).map(|t| frame(19, 13, t)).collect();
    let pinned = pin_text(&frames);
    for tick in 0..frames.len() {
        for i in 0..frames[tick].px.len() {
            let mut got = frames.clone();
            got[tick].px[i].g ^= 1;
            let err = difference(&pinned, &pin_text(&got), &got);
            let (x, y) = (i % 19, i / 19);
            let tx = (0..TILES.0).find(|&n| part(n, TILES.0, 19).contains(&x));
            let ty = (0..TILES.1).find(|&n| part(n, TILES.1, 13).contains(&y));
            let k = (0..SPANS).find(|&n| part(n, SPANS, 11).contains(&tick));
            let (tx, ty, t) = (tx.unwrap(), ty.unwrap(), part(k.unwrap(), SPANS, 11));
            let (xs, ys) = (part(tx, TILES.0, 19), part(ty, TILES.1, 13));
            assert_eq!(
                err,
                format!(
                    "differs at tile {tx},{ty} (x {}..{}, y {}..{}) in ticks {}..{}",
                    xs.start, xs.end, ys.start, ys.end, t.start, t.end
                )
            );
        }
    }
}

#[test]
fn one_changed_cell_fails_its_own_tile_and_ticks_and_no_other() {
    let name = "harbour-everything";
    let entry = registry().into_iter().find(|e| e.name == name).unwrap();
    let pinned = specs().iter().find(|s| s.name == name).unwrap().pinned;
    let mut frames = (entry.frames)();
    assert!(check_pin(name, pinned, &frames).is_ok());
    assert_eq!(
        (frames[0].width, frames[0].height, frames.len()),
        (816, 320, 40)
    );
    // The 6 x 8 pixel cell in column 60, row 10, at tick 17.
    for y in 80..88 {
        for p in &mut frames[17].px[y * 816 + 360..][..6] {
            p.r ^= 1;
        }
    }
    let err = check_pin(name, pinned, &frames).unwrap_err();
    assert!(
        err.starts_with(
            "harbour-everything: differs at tile 3,1 (x 306..408, y 64..128) in ticks 15..20; \
             re-pin deliberately with CCWORLD_REPIN=1"
        ),
        "{err}"
    );
}

#[test]
fn a_tick_more_or_less_another_size_or_a_file_laid_out_otherwise_fails() {
    let frames: Vec<RgbFrame> = (0..3).map(|t| frame(16, 10, t)).collect();
    let pinned = pin_text(&frames);
    assert!(check_pin("x", &pinned, &frames).is_ok());
    let err = check_pin("x", &pinned, &frames[..2]).unwrap_err();
    assert!(
        err.starts_with("x: pinned `size 16x10 ticks 3`, got `size 16x10 ticks 2`"),
        "{err}"
    );
    // The same pixels in the same order, in a picture of another shape.
    let mut turned = frames.clone();
    for f in &mut turned {
        (f.width, f.height) = (10, 16);
    }
    let err = check_pin("x", &pinned, &turned).unwrap_err();
    assert!(err.contains("got `size 10x16 ticks 3`"), "{err}");
    let mut mixed = frames.clone();
    (mixed[2].width, mixed[2].height) = (10, 16);
    let err = check_pin("x", &pinned, &mixed).unwrap_err();
    assert_eq!(err, "x: a frame is 10x16");
    let err = check_pin("x", &format!("{pinned}\n"), &frames).unwrap_err();
    assert!(err.contains("not laid out"), "{err}");
}
