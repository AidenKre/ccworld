use super::*;
use crate::world::ship::{Rig, Sails, ShipLook, ship_sprite};

fn ship(rig: Rig) -> Sprite {
    let look = ShipLook {
        rig,
        sails: Sails::Furled,
        ports_lit: 256,
        ports_red: false,
        flag: None,
        masthead: None,
        seed: 3,
    };
    ship_sprite(28, &look).sprite
}

/// The ship pasted on a dark sea, encased `amount` of the way, at scene time `time`.
fn painted(amount: u16, time: Fx) -> Canvas {
    let view = View::new(1);
    let s = ship(Rig::Brig);
    let mut c = Canvas::new(80, 60);
    c.rect((0, 0), (79, 59), Rgb::new(10, 20, 40), 256);
    c.paste(s.pixels(), s.width(), (20, 10));
    let shape = Shape::around(&s, (0, 0), 1).unwrap();
    paint_crystal(&mut c, &view, &shape, (20, 10), amount, (5, time));
    c
}

fn changed(a: &Canvas, b: &Canvas) -> usize {
    a.pixels()
        .iter()
        .zip(b.pixels())
        .filter(|(p, q)| p != q)
        .count()
}

#[test]
fn a_warm_ship_is_drawn_as_it_always_was() {
    let s = ship(Rig::Brig);
    let mut c = Canvas::new(80, 60);
    c.paste(s.pixels(), s.width(), (20, 10));
    assert_eq!(
        changed(&painted(0, 0), &{
            let mut d = Canvas::new(80, 60);
            d.rect((0, 0), (79, 59), Rgb::new(10, 20, 40), 256);
            d.paste(s.pixels(), s.width(), (20, 10));
            d
        }),
        0
    );
}

#[test]
fn the_crystal_grows_from_the_waterline_up() {
    let bare = painted(0, 0);
    let rows = |c: &Canvas| {
        (0..60)
            .filter(|&y| (0..80).any(|x| c.get(x, y) != bare.get(x, y)))
            .collect::<Vec<i32>>()
    };
    let (low, mid, full) = (
        rows(&painted(40, 0)),
        rows(&painted(128, 0)),
        rows(&painted(FULL, 0)),
    );
    assert_ne!(low.len(), 0);
    assert!(low.len() < mid.len() && mid.len() < full.len());
    // Every stage reaches the same bottom row, under the waterline; only the top climbs.
    assert_eq!(low.last(), full.last());
    assert!(full[0] < mid[0] && mid[0] < low[0]);
    assert!(changed(&bare, &painted(128, 0)) < changed(&bare, &painted(FULL, 0)));
}

#[test]
fn a_full_crystal_covers_every_column_of_the_ship_and_rises_above_it() {
    let s = ship(Rig::Ship);
    let shape = Shape::around(&s, (0, 0), 1).unwrap();
    for x in 0..s.width() {
        if let Some(y) = (0..s.height()).find(|&y| s.get(x, y).is_some()) {
            assert!(shape.top(x).unwrap() < y, "column {x}");
        }
    }
    assert!(
        shape.tips.len() >= 3,
        "a point over each of the three masts"
    );
    let high = (0..s.height()).find(|&y| (0..s.width()).any(|x| s.get(x, y).is_some()));
    assert_eq!(shape.tops.iter().min().copied(), high.map(|y| y - 3));
    assert_eq!(shape.bottom, s.height());
}

#[test]
fn the_points_are_lit_on_the_left_and_shaded_on_the_right() {
    assert_eq!(face(&[4, 12], 4), Face::Ridge);
    assert_eq!(face(&[4, 12], 2), Face::Lit);
    assert_eq!(face(&[4, 12], 6), Face::Shaded);
    assert_eq!(face(&[4, 12], 8), Face::Seam);
    assert_eq!(face(&[4, 12], 10), Face::Lit);
    assert_eq!(face(&[4, 12], 14), Face::Shaded);
    assert_eq!(peaks(&[5, 3, 3, 6, 2, 4]), vec![1, 4]);
}

#[test]
fn the_ice_is_cyan_and_saturated_colours_stay_readable() {
    let full = painted(FULL, 0);
    let bare = painted(0, 0);
    let mut cyan = 0;
    for (p, q) in full.pixels().iter().zip(bare.pixels()) {
        let (r, g, b) = (i32::from(p.r), i32::from(p.g), i32::from(p.b));
        if p != q && b > r + 40 && g > r + 30 {
            cyan += 1;
        }
    }
    assert!(cyan > 200, "{cyan} cyan pixels");
    // A lit port, amber, stays warmer than it is blue.
    let mut c = Canvas::new(3, 3);
    c.rect((0, 0), (2, 2), Rgb::new(255, 196, 92), 256);
    tint(&mut c, 1, 1, Face::Shaded);
    let p = c.get(1, 1).unwrap();
    assert!(p.r > p.b, "{p:?}");
    let mut d = Canvas::new(3, 3);
    d.rect((0, 0), (2, 2), Rgb::new(92, 56, 40), 256);
    tint(&mut d, 1, 1, Face::Shaded);
    let q = d.get(1, 1).unwrap();
    assert!(q.b > q.r, "{q:?}");
}

#[test]
fn a_set_crystal_glints_now_and_then_and_a_growing_one_does_not() {
    let frames: Vec<Canvas> = (0..20).map(|i| painted(FULL, i * 64)).collect();
    let differ = frames
        .windows(2)
        .filter(|w| changed(&w[0], &w[1]) > 0)
        .count();
    assert!(differ > 0 && differ < 19, "{differ}");
    assert!(frames.iter().any(|f| changed(f, &frames[0]) <= 5));
    let growing: Vec<Canvas> = (0..20).map(|i| painted(150, i * 64)).collect();
    assert!(growing.windows(2).all(|w| changed(&w[0], &w[1]) == 0));
}

#[test]
fn a_shape_moved_is_the_shape_made_there() {
    let s = ship(Rig::Sloop);
    let here = Shape::around(&s, (0, 0), 2).unwrap();
    assert_eq!(here.moved((7, -3)), Shape::around(&s, (7, -3), 2).unwrap());
}

#[test]
fn a_crystal_painted_at_an_offset_is_the_one_made_there() {
    let view = View::new(1);
    let s = ship(Rig::Brig);
    let sea = || {
        let mut c = Canvas::new(80, 60);
        c.rect((0, 0), (79, 59), Rgb::new(10, 20, 40), 256);
        c.paste(s.pixels(), s.width(), (20, 10));
        c
    };
    let here = Shape::around(&s, (0, 0), 1).unwrap();
    let there = Shape::around(&s, (20, 10), 1).unwrap();
    // Key 5 shows a glint at time 140; half grown has an open top edge and no glint.
    for amount in [FULL / 2, FULL] {
        let (mut moved, mut made) = (sea(), sea());
        paint_crystal(&mut moved, &view, &here, (20, 10), amount, (5, 140));
        paint_crystal(&mut made, &view, &there, (0, 0), amount, (5, 140));
        assert!(changed(&sea(), &made) > 0);
        assert_eq!(moved, made);
    }
}

#[test]
fn the_reach_is_the_box_of_every_pixel_a_full_crystal_paints() {
    let view = View::new(1);
    let s = ship(Rig::Brig);
    let shape = Shape::around(&s, (0, 0), 1).unwrap();
    let mut blank = Canvas::new(80, 60);
    blank.rect((0, 0), (79, 59), Rgb::new(10, 20, 40), 256);
    let mut grown = blank.clone();
    paint_crystal(&mut grown, &view, &shape, (20, 10), FULL, (5, 0));
    let w = usize::try_from(blank.width()).unwrap_or(1);
    let mut inked = (0..blank.pixels().len())
        .filter(|&i| blank.pixels()[i] != grown.pixels()[i])
        .map(|i| {
            (
                i32::try_from(i % w).unwrap_or(0),
                i32::try_from(i / w).unwrap_or(0),
            )
        });
    let first = inked.next().unwrap();
    let (x0, y0, x1, y1) = inked.fold((first.0, first.1, first.0, first.1), |b, (x, y)| {
        (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
    });
    let reach = shape.reach((20, 10));
    assert_eq!((reach.x0, reach.y0, reach.x1, reach.y1), (x0, y0, x1, y1));
    assert_eq!(
        shape.reach((0, 0)),
        Shape::around(&s, (0, 0), 1).unwrap().reach((0, 0))
    );
    assert_eq!(
        shape.reach((7, -3)),
        Shape::around(&s, (7, -3), 1).unwrap().reach((0, 0))
    );
}

/// The brig's crystal, made round the sprite at its own corner.
fn brig_shape() -> Shape {
    Shape::around(&ship(Rig::Brig), (0, 0), 1).unwrap()
}

/// The block alone, `amount` of the way up, on a ground of `fill`, with the outline `pale`
/// asks for.
fn block(amount: u16, fill: Rgb, pale: Option<bool>) -> Canvas {
    let mut c = Canvas::new(80, 60);
    c.rect((0, 0), (79, 59), fill, 256);
    paint_block(&mut c, &View::new(1), &brig_shape(), (20, 10), amount, pale);
    c
}

#[test]
fn a_crystal_is_its_block_with_the_glint_on_it() {
    let (view, shape) = (View::new(1), brig_shape());
    let sea = Rgb::new(10, 20, 40);
    for (time, glints) in [(0, false), (150, true), (300, false)] {
        let mut whole = Canvas::new(80, 60);
        whole.rect((0, 0), (79, 59), sea, 256);
        paint_crystal(&mut whole, &view, &shape, (20, 10), FULL, (5, time));
        let mut parts = block(FULL, sea, None);
        let tip = glint_at(&shape, (20, 10), FULL, (5, time));
        assert_eq!(tip.is_some(), glints, "{time}");
        if let Some(tip) = tip {
            assert_ne!(changed(&whole, &parts), 0);
            paint_glint(&mut parts, tip);
        }
        assert_eq!(changed(&whole, &parts), 0, "{time}");
    }
    assert_eq!(changed(&block(0, sea, None), &block(0, sea, Some(true))), 0);
    assert_eq!(block(0, sea, None).get(30, 30), Some(sea));
}

#[test]
fn the_outline_is_dark_on_a_pale_ground_and_bright_on_a_dark_one_or_as_it_is_told() {
    let (sea, ice) = (Rgb::new(10, 20, 40), Rgb::new(200, 215, 230));
    assert_eq!(
        changed(&block(FULL, sea, None), &block(FULL, sea, Some(false))),
        0
    );
    assert_eq!(
        changed(&block(FULL, ice, None), &block(FULL, ice, Some(true))),
        0
    );
    // Told otherwise, only the outline differs: a ring one pixel wide, darker when pale.
    let (bright, dark) = (block(FULL, sea, Some(false)), block(FULL, sea, Some(true)));
    let ring = changed(&bright, &dark);
    assert!((40..200).contains(&ring), "{ring}");
    let lum = |c: &Canvas| -> u32 {
        let lit = c
            .pixels()
            .iter()
            .zip(bright.pixels().iter().zip(dark.pixels()));
        lit.filter(|(_, (a, b))| a != b)
            .map(|(p, _)| u32::from(p.g))
            .sum()
    };
    assert!(lum(&dark) < lum(&bright));
}

#[test]
fn a_ground_is_pale_from_a_luminance_over_140() {
    assert!(!is_pale(Rgb::new(140, 140, 140)));
    assert!(is_pale(Rgb::new(141, 140, 140)));
    assert!(is_pale(Rgb::new(140, 141, 140)));
    assert!(is_pale(Rgb::new(140, 140, 141)));
    // Green counts six parts in ten, red three and blue one.
    assert!(is_pale(Rgb::new(0, 234, 0)));
    assert!(!is_pale(Rgb::new(0, 233, 0)));
    assert!(!is_pale(Rgb::new(255, 0, 255)));
    assert!(is_pale(Rgb::new(255, 107, 0)));
    assert!(!is_pale(Rgb::new(255, 105, 0)));
    assert!(!is_pale(Rgb::new(10, 20, 40)));
}

#[test]
fn a_glint_shows_on_a_tip_of_grown_ice_for_half_a_second_of_each_round() {
    let shape = brig_shape();
    // Key 0 starts its round at time 0: 128 is half a second in.
    let first = glint_at(&shape, (0, 0), FULL, (0, 0)).unwrap();
    let x = shape.tips[0];
    assert_eq!(first, (x, shape.top(x).unwrap() + 1));
    assert_eq!(
        glint_at(&shape, (20, 10), FULL, (0, 0)),
        Some((x + 20, first.1 + 10))
    );
    assert!(glint_at(&shape, (0, 0), FULL, (0, 127)).is_some());
    assert_eq!(glint_at(&shape, (0, 0), FULL, (0, 128)), None);
    assert_eq!(glint_at(&shape, (0, 0), FULL, (0, 460)), None);
    // The next round, 1.8 s on, is on the next tip; another key starts on another.
    let second = glint_at(&shape, (0, 0), FULL, (0, 461)).unwrap();
    assert_eq!(second.0, shape.tips[1 % shape.tips.len()]);
    let other = glint_at(&shape, (0, 0), FULL, (7, 0)).unwrap();
    assert_eq!(other.0, shape.tips[7 % shape.tips.len()]);
    assert_eq!(glint_at(&shape, (0, 0), 191, (0, 0)), None);
    assert_eq!(glint_at(&shape, (0, 0), 192, (0, 0)), Some(first));
}

#[test]
fn a_glint_is_a_bright_pixel_with_a_fainter_one_on_each_side() {
    let mut c = Canvas::new(5, 5);
    paint_glint(&mut c, (2, 2));
    let black = Rgb::new(0, 0, 0);
    assert_eq!(c.get(2, 2), Some(GLINT));
    for at in [(1, 2), (3, 2), (2, 1), (2, 3)] {
        let p = c.get(at.0, at.1).unwrap();
        assert!(
            p != black && p.g < GLINT.g && p.g > GLINT.g / 2,
            "{at:?} {p:?}"
        );
    }
    let lit = c.pixels().iter().filter(|&&p| p != black).count();
    assert_eq!(lit, 5);
}
