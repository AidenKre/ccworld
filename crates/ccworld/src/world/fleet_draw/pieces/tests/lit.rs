//! Tests for the pictures that light a ship: the glint on its ice and the beam's pool.

use super::*;

#[test]
fn the_glint_is_a_small_star_on_a_tip_of_the_ice_while_it_shows() {
    let mut cache = pictured();
    let mut draw = ship(Rig::Ship, CX, CY);
    draw.fx.cold = 256;
    let (_, shown) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, at(1_100));
    let star = part(&shown, GLINT);
    assert_eq!((star.picture.width, star.picture.height), (3, 3));
    let alpha: Vec<u8> = star
        .picture
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[3])
        .collect();
    assert_eq!(alpha[4], 255);
    assert_eq!([alpha[0], alpha[2], alpha[6], alpha[8]], [0; 4]);
    assert!(alpha[1] > 100 && alpha[1] < 200);
    // Its middle is a tip of the crystal: over the hull's picture, in its upper half.
    let hull = part(&shown, HULL);
    let (x, y) = (star.at.0 + 1, star.at.1 + 1);
    assert!((hull.at.0..hull.at.0 + i32::from(hull.picture.width)).contains(&x));
    assert!(y >= hull.at.1 && y < hull.foot - 4, "{y}");
    // Between glints, and on ice not yet grown, there is none.
    let (_, dark) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, at(1_900));
    assert_eq!(dark.len(), 1);
    draw.fx.cold = 150;
    let (_, low) = fleet(&mut cache, &[draw], SEA, at(1_100));
    assert_eq!(low.len(), 1);
    // The star is one picture for every ship.
    let mut other = ship(Rig::Brig, CX, CY);
    other.fx.cold = 256;
    let (_, next) = fleet(&mut cache, &[other], SEA, at(1_100));
    assert!(Arc::ptr_eq(&part(&next, GLINT).picture, &star.picture));
}

#[test]
fn the_beam_lights_the_colours_of_a_hull_and_leaves_its_alpha() {
    let view = View::new(1);
    let mut cache = pictured();
    let draw = ship(Rig::Ship, CX, CY);
    let (_, plain) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, 0);
    let dark = part(&plain, HULL).clone();
    let end = (dark.at.0 + 14, dark.at.1 + 12);
    cache.light(&view, end, 99);
    assert_eq!(cache.pieces(), plain, "no such ship");
    cache.light(&view, end, 3);
    let lit = part(cache.pieces(), HULL).clone();
    assert_eq!(
        (lit.at, lit.order, lit.key),
        (dark.at, dark.order, dark.key)
    );
    let pairs = || {
        dark.picture
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(lit.picture.rgba.as_chunks::<4>().0.iter())
    };
    assert!(pairs().all(|(a, b)| a[3] == b[3]));
    assert!(pairs().all(|(a, b)| a[0] <= b[0] && a[1] <= b[1] && a[2] <= b[2]));
    let brighter = pairs().filter(|(a, b)| a[3] == 255 && b[0] > a[0]).count();
    assert!(brighter > 100, "{brighter}");
    // The pool's inner part adds a fifth of the beam's colour.
    let (x, y) = (14, 12);
    let i = (y * usize::from(dark.picture.width) + x) * 4;
    let (was, now) = (&dark.picture.rgba[i..i + 4], &lit.picture.rgba[i..i + 4]);
    assert_eq!(now[3], 255);
    assert_eq!(i32::from(now[1]) - i32::from(was[1]), 238 * 51 / 256);
    // The same pool on the same hull is the same picture; the ship's own stays unlit.
    let (_, next) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, 0);
    assert!(Arc::ptr_eq(&part(&next, HULL).picture, &dark.picture));
    cache.light(&view, end, 3);
    assert!(Arc::ptr_eq(
        &part(cache.pieces(), HULL).picture,
        &lit.picture
    ));
}

#[test]
fn a_hull_keeps_the_last_four_places_of_the_pool_on_it() {
    let view = View::new(1);
    let mut cache = pictured();
    let draw = ship(Rig::Ship, CX, CY);
    let mut lit = |x: i32| {
        let (_, pieces) = fleet(&mut cache, std::slice::from_ref(&draw), SEA, 0);
        let hull = part(&pieces, HULL);
        cache.light(&view, (hull.at.0 + x, hull.at.1 + 12), 3);
        Arc::clone(&part(cache.pieces(), HULL).picture)
    };
    let first = lit(0);
    let second = lit(1);
    assert_ne!(first, second);
    for x in [2, 3] {
        lit(x);
    }
    // Asked for again, the first is the newest; the fifth place then drops the second.
    assert!(Arc::ptr_eq(&first, &lit(0)));
    lit(4);
    assert!(Arc::ptr_eq(&first, &lit(0)));
    let remade = lit(1);
    assert_eq!(remade, second);
    assert!(!Arc::ptr_eq(&remade, &second));
}
