use super::*;

const AMBER_C: Rgb = Rgb::new(255, 196, 92);
const RED_C: Rgb = Rgb::new(230, 60, 50);
const OFF_C: Rgb = Rgb::new(26, 16, 12);
const HULL_C: Rgb = Rgb::new(92, 56, 40);
const SNOW: Rgb = Rgb::new(228, 236, 248);
const RIGS: [Rig; 3] = [Rig::Ship, Rig::Brig, Rig::Sloop];

fn look(rig: Rig) -> ShipLook {
    ShipLook {
        rig,
        sails: Sails::Set,
        ports_lit: 0,
        ports_red: false,
        flag: None,
        masthead: None,
        seed: 7,
    }
}

fn count(s: &ShipSprite, c: Rgb) -> usize {
    s.sprite.pixels().iter().filter(|&&p| p == Some(c)).count()
}

/// Pixels that look like sailcloth: light and neutral (snow on the deck is the same for
/// every sail state and cancels out of comparisons).
fn cloth(s: &ShipSprite) -> usize {
    let all = s.sprite.pixels().iter().flatten();
    all.filter(|&&c| cloth_px(c)).count()
}

fn cloth_px(c: Rgb) -> bool {
    let near = |a: u8, b: u8| a.abs_diff(b) <= 12;
    c.r >= 110 && near(c.r, c.b) && near(c.r, c.g)
}

#[test]
fn sprite_size_follows_the_art_for_every_rig() {
    // (rig, len, width, height) worked out from the art's formulas.
    let sizes = [
        (Rig::Ship, 9, 17, 16),
        (Rig::Ship, 18, 28, 24),
        (Rig::Ship, 30, 42, 34),
        (Rig::Ship, 40, 54, 41),
        (Rig::Brig, 9, 17, 15),
        (Rig::Brig, 18, 28, 22),
        (Rig::Brig, 30, 42, 31),
        (Rig::Brig, 40, 54, 37),
        (Rig::Sloop, 9, 17, 16),
        (Rig::Sloop, 18, 28, 23),
        (Rig::Sloop, 30, 42, 33),
        (Rig::Sloop, 40, 54, 40),
    ];
    for (rig, len, w, h) in sizes {
        let s = ship_sprite(len, &look(rig));
        let got = (s.sprite.width(), s.sprite.height());
        assert_eq!(got, (w, h), "{rig:?} {len}");
        assert_eq!(s.len, len);
    }
}

#[test]
fn a_hull_shorter_than_nine_is_drawn_as_nine() {
    for rig in RIGS {
        let (short, nine) = (ship_sprite(8, &look(rig)), ship_sprite(9, &look(rig)));
        assert_eq!(short.sprite, nine.sprite);
        assert_eq!((short.len, short.lanterns), (9, nine.lanterns));
        assert_eq!(ship_sprite(-5, &look(rig)).len, 9);
    }
}

#[test]
fn hull_lengths_are_the_fleet_lengths() {
    assert_eq!(hull_len(Rig::Ship), fx(34));
    assert_eq!(hull_len(Rig::Brig), fx(28));
    assert_eq!(hull_len(Rig::Sloop), fx(22));
}

#[test]
fn lit_ports_count_by_share_and_turn_red() {
    for rig in RIGS {
        let at = |lit: u16, red: bool| {
            let l = ShipLook {
                ports_lit: lit,
                ports_red: red,
                ..look(rig)
            };
            ship_sprite(30, &l)
        };
        let n = count(&at(256, false), AMBER_C);
        assert!(n >= 4, "{rig:?} has ports");
        assert_eq!(count(&at(0, false), AMBER_C), 0);
        assert_eq!(count(&at(128, false), AMBER_C), n.div_ceil(2));
        let red = at(256, true);
        assert_eq!(
            (count(&red, RED_C), count(&red, AMBER_C)),
            (n, 0),
            "{rig:?}"
        );
        assert_eq!(count(&at(0, true), RED_C), 0);
    }
}

#[test]
fn the_lit_ports_are_the_sternmost() {
    let l = ShipLook {
        ports_lit: 128,
        ..look(Rig::Ship)
    };
    let s = ship_sprite(30, &l);
    let xs = |c: Rgb| -> Vec<i32> {
        (0..s.sprite.width())
            .filter(|&x| (0..s.sprite.height()).any(|y| s.sprite.get(x, y) == Some(c)))
            .collect()
    };
    let (lit, dark) = (xs(AMBER_C), xs(OFF_C));
    assert!(!lit.is_empty() && !dark.is_empty());
    assert!(lit.iter().max() < dark.iter().min());
}

#[test]
fn fewer_sails_show_less_canvas() {
    for rig in RIGS {
        for len in [22, 28, 30, 34, 40] {
            let c = |sails| cloth(&ship_sprite(len, &ShipLook { sails, ..look(rig) }));
            let (set, half, furled) = (c(Sails::Set), c(Sails::Half), c(Sails::Furled));
            assert!(
                furled < half && half < set,
                "{rig:?} {len}: {furled} {half} {set}"
            );
        }
    }
}

#[test]
fn the_masthead_lantern_sits_above_every_hull_pixel() {
    for rig in RIGS {
        let plain = ship_sprite(30, &look(rig));
        assert_eq!(plain.lanterns.len(), 1);
        let on = ShipLook {
            masthead: Some(LANTERN_DONE),
            ..look(rig)
        };
        let lit = ship_sprite(30, &on);
        assert_eq!(lit.lanterns.len(), 2);
        assert_eq!(lit.lanterns[0], plain.lanterns[0]);
        let (x, y) = lit.lanterns[1];
        assert_eq!(lit.sprite.get(x, y), Some(LANTERN_DONE));
        assert_eq!(plain.sprite.get(x, y), None);
        let row_has_hull =
            |r: i32| (0..lit.sprite.width()).any(|c| lit.sprite.get(c, r) == Some(HULL_C));
        let hull_top = (0..lit.sprite.height()).find(|&r| row_has_hull(r));
        assert!(
            hull_top.is_some_and(|top| y < top),
            "{rig:?}: lantern row {y}"
        );
        assert!(y < lit.lanterns[0].1, "above the stern lantern");
    }
}

#[test]
fn the_stern_lantern_is_gold_on_a_post() {
    let s = ship_sprite(30, &look(Rig::Brig));
    let (x, y) = s.lanterns[0];
    assert_eq!(x, 3);
    assert_eq!(s.sprite.get(x, y), Some(LANTERN_DONE));
    assert_eq!(s.sprite.get(x, y + 1), Some(Rgb::new(58, 40, 30)));
}

#[test]
fn the_rigs_differ_and_a_seed_changes_only_the_snow() {
    let sprites: Vec<_> = RIGS
        .iter()
        .map(|&r| ship_sprite(30, &look(r)).sprite)
        .collect();
    assert!(sprites[0] != sprites[1] && sprites[1] != sprites[2]);
    let a = ship_sprite(30, &look(Rig::Ship));
    let b = ship_sprite(30, &look(Rig::Ship));
    assert_eq!(a.sprite, b.sprite);
    let other = ShipLook {
        seed: 8,
        ..look(Rig::Ship)
    };
    let c = ship_sprite(30, &other);
    assert_ne!(a.sprite, c.sprite);
    assert_eq!(a.lanterns, c.lanterns);
}

/// A ship at length 30 with everything shown, pinned by checksum and a few pixels.
fn pinned(rig: Rig) -> ShipSprite {
    let l = ShipLook {
        ports_lit: 200,
        flag: Some(FLAG_BLOCKED),
        masthead: Some(LANTERN_DONE),
        ..look(rig)
    };
    ship_sprite(30, &l)
}

#[test]
fn the_ship_rig_at_length_30_is_pinned() {
    let s = pinned(Rig::Ship);
    assert_eq!(s.sprite.checksum(), 18_387_544_953_691_824_392);
    assert_eq!(s.sprite.get(18, 33), Some(Rgb::new(55, 34, 24)), "keel");
    assert_eq!(
        s.sprite.get(25, 26),
        Some(Rgb::new(58, 40, 30)),
        "foot of the foremast"
    );
    assert_eq!(
        s.sprite.get(s.lanterns[0].0, s.lanterns[0].1),
        Some(LANTERN_DONE)
    );
    assert_eq!(s.sprite.get(41, 0), None, "empty corner");
}

#[test]
fn the_brig_rig_at_length_30_is_pinned() {
    let s = pinned(Rig::Brig);
    assert_eq!(s.sprite.checksum(), 14_569_670_136_679_481_146);
    assert_eq!(s.sprite.get(18, 30), Some(Rgb::new(55, 34, 24)), "keel");
    assert_eq!(
        s.sprite.get(23, 23),
        Some(Rgb::new(58, 40, 30)),
        "foot of the foremast"
    );
    assert_eq!(
        s.sprite.get(s.lanterns[0].0, s.lanterns[0].1),
        Some(LANTERN_DONE)
    );
    assert_eq!(s.sprite.get(41, 0), None, "empty corner");
}

#[test]
fn the_sloop_rig_at_length_30_is_pinned() {
    let s = pinned(Rig::Sloop);
    assert_eq!(s.sprite.checksum(), 14_167_440_515_103_983_177);
    assert_eq!(s.sprite.get(18, 32), Some(Rgb::new(55, 34, 24)), "keel");
    assert_eq!(
        s.sprite.get(18, 25),
        Some(Rgb::new(58, 40, 30)),
        "foot of the foremast"
    );
    assert_eq!(
        s.sprite.get(s.lanterns[0].0, s.lanterns[0].1),
        Some(LANTERN_DONE)
    );
    assert_eq!(s.sprite.get(41, 0), None, "empty corner");
}

/// How many separate stacks of rigging stand above the deck: runs of columns holding cloth,
/// yards or a mast, split by columns of bare sea.
fn stacks(s: &ShipSprite) -> usize {
    let wood = Rgb::new(58, 40, 30);
    let rows = 0..=s.sprite.height() - 14;
    let busy = |x: i32| {
        rows.clone().any(|y| {
            s.sprite
                .get(x, y)
                .is_some_and(|c| c == wood || c == SNOW || cloth_px(c))
        })
    };
    let cols: Vec<bool> = (0..s.sprite.width()).map(busy).collect();
    cols.iter()
        .enumerate()
        .filter(|&(i, &on)| on && (i == 0 || !cols[i - 1]))
        .count()
}

#[test]
fn the_rigs_show_three_two_and_one_stacks_of_sail() {
    for (rig, want) in [(Rig::Ship, 3), (Rig::Brig, 2), (Rig::Sloop, 1)] {
        for len in [28, 40] {
            let s = ship_sprite(len, &look(rig));
            assert_eq!(stacks(&s), want, "{rig:?} at {len}");
        }
    }
}

#[test]
fn the_ships_main_is_the_tallest_mast_and_the_brigs_are_alike() {
    let top = |rig: Rig, nth: usize| {
        let d = Dims::new(28, rig);
        d.masts[nth].top
    };
    assert!(top(Rig::Ship, 1) < top(Rig::Ship, 0) - 3 && top(Rig::Ship, 1) < top(Rig::Ship, 2) - 1);
    assert!(top(Rig::Brig, 0).abs_diff(top(Rig::Brig, 1)) <= 1);
}

#[test]
fn the_sloop_flies_a_mainsail_aft_of_its_mast_and_no_yards() {
    let s = ship_sprite(28, &look(Rig::Sloop));
    let d = Dims::new(28, Rig::Sloop);
    let m = &d.masts[0];
    let row = m.top + 8;
    assert!(
        s.sprite.get(m.x - 3, row).is_some_and(cloth_px),
        "mainsail aft"
    );
    let wood = Some(Rgb::new(58, 40, 30));
    // The gaff is wood on a diagonal that runs aft from the mast over three rows; the bow
    // side of the mast has no yard on those rows.
    let w = pct(d.l, 34).max(3);
    let y1 = m.top + pct(m.base - m.top, 14);
    let gaff = |xs: std::ops::Range<i32>| {
        (y1..=y1 + 2)
            .flat_map(|y| xs.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| s.sprite.get(x, y) == wood)
            .count()
    };
    assert_eq!(s.sprite.get(m.x - 1, y1), wood, "the gaff's throat");
    assert_eq!(s.sprite.get(m.x - w, y1 + 2), wood, "the gaff's peak");
    assert_eq!(gaff(m.x - w..m.x), usize::try_from(w).unwrap_or(0));
    assert_eq!(gaff(m.x + 1..m.x + 6), 0, "no yard on the bow side");
    assert_eq!(gaff(m.x..m.x + 1), 3, "only the mast");
    // The boom lies under the foot.
    let foot = d.far_at(m.x) - 2;
    let boom = (m.x - w - 1..m.x).filter(|&x| s.sprite.get(x, foot + 1) == wood);
    assert_eq!(boom.count(), usize::try_from(w + 1).unwrap_or(0));
}

#[test]
fn a_masthead_light_is_two_by_two_on_long_hulls_and_one_pixel_on_short() {
    let on = |len| {
        let l = ShipLook {
            masthead: Some(LANTERN_DONE),
            ..look(Rig::Brig)
        };
        count(&ship_sprite(len, &l), LANTERN_DONE) - 1
    };
    assert_eq!((on(28), on(30)), (4, 4));
    assert_eq!((on(27), on(18)), (1, 1));
}

#[test]
fn every_length_18_ship_is_pinned() {
    let sums: Vec<u64> = RIGS
        .iter()
        .map(|&r| ship_sprite(18, &look(r)).sprite.checksum())
        .collect();
    assert_eq!(
        sums,
        [
            11_566_253_057_699_990_758,
            17_582_105_395_208_568_585,
            17_702_107_692_573_652_114
        ]
    );
}

#[test]
fn the_gallery_entries_are_registered() {
    let names: Vec<&str> = crate::gallery::registry().iter().map(|e| e.name).collect();
    assert!(names.contains(&"ship-rigs") && names.contains(&"ship-gunports"));
}

mod flags;
mod slack;
