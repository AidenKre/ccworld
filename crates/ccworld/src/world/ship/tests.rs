use super::*;

const AMBER_C: Rgb = Rgb::new(255, 196, 92);
const RED_C: Rgb = Rgb::new(230, 60, 50);
const OFF_C: Rgb = Rgb::new(26, 16, 12);
const HULL_C: Rgb = Rgb::new(92, 56, 40);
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
    let near = |a: u8, b: u8| a.abs_diff(b) <= 12;
    let pale = |c: &Rgb| c.r >= 110 && near(c.r, c.b) && near(c.r, c.g);
    s.sprite
        .pixels()
        .iter()
        .flatten()
        .filter(|c| pale(c))
        .count()
}

#[test]
fn sprite_size_follows_the_art_for_every_rig() {
    // (rig, len, width, height) worked out from the art's formulas.
    let sizes = [
        (Rig::Ship, 9, 17, 16),
        (Rig::Ship, 18, 28, 23),
        (Rig::Ship, 30, 42, 33),
        (Rig::Ship, 40, 54, 40),
        (Rig::Brig, 9, 17, 15),
        (Rig::Brig, 18, 28, 22),
        (Rig::Brig, 30, 42, 31),
        (Rig::Brig, 40, 54, 38),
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
fn a_flag_adds_pixels_of_its_colour_and_none_adds_none() {
    for rig in RIGS {
        let plain = ship_sprite(30, &look(rig));
        let flagged = ShipLook {
            flag: Some(FLAG_BLOCKED),
            ..look(rig)
        };
        assert_eq!(count(&plain, FLAG_BLOCKED), 0);
        assert_eq!(
            count(&ship_sprite(30, &flagged), FLAG_BLOCKED),
            20,
            "5 by 4"
        );
        let small = ShipLook {
            flag: Some(FLAG_ERROR),
            ..look(rig)
        };
        assert_eq!(count(&ship_sprite(12, &small), FLAG_ERROR), 6, "3 by 2");
        assert_eq!(count(&ship_sprite(20, &small), FLAG_ERROR), 12, "4 by 3");
    }
    assert_ne!(FLAG_BLOCKED, FLAG_ERROR);
    assert_eq!(FLAG_ERROR, Rgb::new(220, 40, 40));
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
    assert_eq!(s.sprite.checksum(), 17_316_635_122_000_400_135);
    assert_eq!(s.sprite.get(18, 32), Some(Rgb::new(55, 34, 24)), "keel");
    assert_eq!(
        s.sprite.get(25, 25),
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
    assert_eq!(s.sprite.checksum(), 4_201_353_815_660_217_165);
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
    assert_eq!(s.sprite.checksum(), 11_571_813_067_835_656_028);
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
