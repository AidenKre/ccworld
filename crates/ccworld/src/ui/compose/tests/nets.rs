//! Tests for the scraps of net on the whole screen: both ships of a pair change, and nothing
//! else does.

use super::*;
use crate::model::types::Clash;
use crate::world::scrap;

/// Three sessions; with `clash`, `s1` at sea and `s3` at the gray dock edited one file.
fn three(clash: bool) -> FleetView {
    let mut v = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "web", Activity::Working),
        session("s3", "docs", Activity::Done { since_ms: NOW_MS }),
    ]);
    for (own, other) in [("s1", "s3"), ("s3", "s1")].into_iter().filter(|_| clash) {
        let clash = Clash {
            other: other.to_owned(),
            file: "routes.rs".to_owned(),
            at_ms: NOW_MS,
            until_ms: NOW_MS + 1,
            weak: false,
            tangle: 0,
        };
        v.clashes.insert(own.to_owned(), clash);
    }
    v
}

/// The keys of the ships whose pictures hold a pixel of `colour`.
fn dyed(c: &mut Composer, colour: Rgb) -> Vec<u64> {
    let holds = |s: &ccworld_term::Sprite| {
        let mut px = s.picture.rgba.as_chunks::<4>().0.iter();
        px.any(|p| *p == [colour.r, colour.g, colour.b, 255])
    };
    let all = c.sprites();
    let mut keys: Vec<u64> = all.iter().filter(|s| holds(s)).map(|s| s.key.0).collect();
    keys.dedup();
    keys.sort_unstable();
    keys
}

#[test]
fn a_clash_puts_a_net_on_both_ships_and_moves_no_ship_label_or_mark() {
    let (calm, clash) = (three(false), three(true));
    let mut c = warmed(&calm);
    c.set_pictures(true);
    let before = c.compose(&input(&calm, Some("s2")), 136, 40);
    assert_eq!(dyed(&mut c, scrap::corks(0)), []);
    let (at, mark) = (c.positions().to_vec(), c.marker());

    let shown = c.compose(&input(&clash, Some("s2")), 136, 40);
    let mut both = [seed("s1"), seed("s3")];
    both.sort_unstable();
    assert_eq!(dyed(&mut c, scrap::corks(0)), both);
    assert_eq!((c.positions(), c.marker()), (&at[..], mark));
    // The nets ride with the pictures: not a cell of the frame is sent for them.
    assert_eq!(shown, before);

    c.compose(&input(&calm, Some("s2")), 136, 40);
    assert_eq!(dyed(&mut c, scrap::corks(0)), []);
}

/// How many pixels of `colour` the ship `id` shows in the cells its picture has left.
fn shown(c: &mut Composer, id: &str, colour: Rgb) -> usize {
    let dye = [colour.r, colour.g, colour.b, 255];
    let all = c.sprites();
    let left = |s: &&ccworld_term::Sprite| s.key.0 == seed(id);
    let count = |s: &ccworld_term::Sprite| {
        let places = (0..).zip(s.picture.rgba.as_chunks::<4>().0);
        let width = i32::from(s.picture.width);
        let seen = |n: i32| {
            let (x, y) = (s.x + n % width, s.y + n / width);
            let (col, row) = (x.div_euclid(2), y.div_euclid(4));
            s.clip.is_none_or(|(left, top, cols, rows)| {
                let across = i32::from(left)..i32::from(left) + i32::from(cols);
                let down = i32::from(top)..i32::from(top) + i32::from(rows);
                across.contains(&col) && down.contains(&row)
            })
        };
        places.filter(|(n, p)| **p == dye && seen(*n)).count()
    };
    all.iter().filter(left).map(count).sum()
}

#[test]
fn the_corks_of_a_selected_ship_still_show_beside_the_corner_of_the_selection() {
    let clash = three(true);
    let mut c = warmed(&clash);
    c.set_pictures(true);
    c.compose(&input(&clash, Some("s2")), 136, 40);
    let whole = ["s1", "s3"].map(|id| shown(&mut c, id, scrap::corks(0)));
    assert_eq!(whole, [6, 6]);
    for id in ["s1", "s3"] {
        for t_ms in (T0..T0 + 4_000).step_by(200) {
            let at = ComposeInput {
                t_ms,
                ..input(&clash, Some(id))
            };
            c.compose(&at, 136, 40);
            let left = shown(&mut c, id, scrap::corks(0));
            assert!((3..6).contains(&left), "{id} at {t_ms}: {left}");
        }
    }
}

fn seed(id: &str) -> u64 {
    crate::ui::ships::seed_for(id)
}
