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
