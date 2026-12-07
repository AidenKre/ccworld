//! The signal flag: its cloth, staff and halyard, and the sprite with and without it.

use super::*;
use crate::world::canvas::{mix, shade};

/// The cloth's pixels as `flag::cloth` hands them out, for a hull `l` long in `FLAG_BLOCKED`.
fn cells(l: i32, pose: i32, dir: i32) -> Vec<(i32, i32, Rgb)> {
    let mut out = Vec::new();
    flag::cloth(
        &mut |x, y, c| out.push((x, y, c)),
        (0, 10),
        dir,
        l,
        FLAG_BLOCKED,
        pose,
    );
    out
}

/// The cloth drawn as text, row 0 being the row above the top row, hoist edge in column 1:
/// `m` the flag's own colour, `l` where the fold turns to the light, `s` where it turns away,
/// and the capitals the same on the darker underside.
fn picture(l: i32, pose: i32) -> Vec<String> {
    let light = mix(FLAG_BLOCKED, Rgb::new(255, 250, 235), 64);
    let dark = shade(FLAG_BLOCKED, 196);
    let (wide, high) = flag::size(l);
    let mut rows = vec![
        vec!['.'; usize::try_from(wide + 1).unwrap_or(0)];
        2 + usize::try_from(high).unwrap_or(0)
    ];
    for (x, y, p) in cells(l, pose, 1) {
        let ch = [
            (FLAG_BLOCKED, 'm'),
            (light, 'l'),
            (dark, 's'),
            (shade(FLAG_BLOCKED, 170), 'M'),
            (shade(light, 170), 'L'),
            (shade(dark, 170), 'S'),
        ]
        .iter()
        .find_map(|&(c, ch)| (c == p).then_some(ch))
        .unwrap_or('?');
        let (col, row) = (
            usize::try_from(x).unwrap_or(0),
            usize::try_from(y - 9).unwrap_or(0),
        );
        assert_eq!(rows[row][col], '.', "a pixel drawn twice at ({x},{y})");
        rows[row][col] = ch;
    }
    rows.into_iter().map(|r| r.into_iter().collect()).collect()
}

#[test]
fn the_cloth_is_two_sevenths_of_the_hull_long_and_a_ninth_high() {
    let sizes = [11, 12, 15, 18, 23, 29, 30, 35].map(flag::size);
    assert_eq!(
        sizes,
        [
            (3, 2),
            (3, 2),
            (4, 3),
            (5, 3),
            (7, 4),
            (8, 4),
            (9, 4),
            (10, 5)
        ]
    );
    assert_eq!(flag::size(1), (3, 2), "never smaller than 3 by 2");
}

#[test]
fn the_cloth_ripples_through_four_poses_that_repeat() {
    assert_eq!(flag::POSES, 4);
    assert_eq!(
        picture(30, 0),
        [
            ".......sml",
            ".llmssssm.",
            ".llmssssm.",
            ".llmsssSML",
            ".LLMSSS...",
            ".........."
        ]
    );
    assert_eq!(
        picture(30, 1),
        [
            ".........s",
            ".mlllm.ss.",
            ".mlllmmss.",
            ".mlllmmssS",
            ".MLLLMmSS.",
            "......M..."
        ]
    );
    assert_eq!(
        picture(30, 2),
        [
            "..........",
            ".ssmlll...",
            ".ssmllllms",
            ".ssmllllm.",
            ".SSMLLLlm.",
            ".......LMS"
        ]
    );
    assert_eq!(
        picture(30, 3),
        [
            "......m...",
            ".msssmmll.",
            ".msssmmlll",
            ".msssmMll.",
            ".MSSSM.LL.",
            ".........L"
        ]
    );
    assert_eq!(
        picture(18, 0),
        [".....m", ".lmss.", ".lmssM", ".LMSS.", "......"]
    );
    assert_eq!(
        picture(18, 1),
        ["......", ".mll.s", ".mlls.", ".MLLsS", "....S."]
    );
    assert_eq!(
        picture(35, 0),
        [
            "........mml",
            ".llmmsssmm.",
            ".llmmsssm..",
            ".llmmsssmm.",
            ".llmmsssMML",
            ".LLMMSSS...",
            "..........."
        ]
    );
    assert_eq!(
        picture(35, 1),
        [
            "..........s",
            ".mllll..ss.",
            ".mllllmsss.",
            ".mllllmss..",
            ".mllllmsssS",
            ".MLLLLmsSS.",
            "......MS..."
        ]
    );
    for pose in -4..8 {
        assert_eq!(
            cells(30, pose, 1),
            cells(30, pose.rem_euclid(4), 1),
            "{pose}"
        );
    }
    assert_ne!(cells(30, 0, 1), cells(30, 1, 1));
}

#[test]
fn the_hoist_edge_holds_still_and_the_fly_end_moves_one_pixel() {
    for l in [12, 20, 30, 35] {
        let (wide, _) = flag::size(l);
        for pose in 0..4 {
            let at = |column: i32| -> Vec<i32> {
                cells(l, pose, 1)
                    .into_iter()
                    .filter(|&(x, ..)| x == column)
                    .map(|(_, y, _)| y)
                    .collect()
            };
            let rest = |column: i32| {
                cells(l, 0, 1)
                    .iter()
                    .filter(|c| c.0 == column)
                    .map(|c| c.1)
                    .min()
            };
            assert_eq!(
                at(1).iter().min(),
                Some(&10),
                "the hoist edge, l={l} pose={pose}"
            );
            let fly = at(wide).into_iter().min().unwrap_or(0);
            assert!((9..=11).contains(&fly), "l={l} pose={pose}: fly top {fly}");
            assert!(rest(wide).is_some());
        }
        let tops: Vec<i32> = (0..4)
            .map(|p| {
                cells(l, p, 1)
                    .iter()
                    .filter(|c| c.0 == wide)
                    .map(|c| c.1)
                    .min()
                    .unwrap_or(0)
            })
            .collect();
        assert!(tops.iter().min() < tops.iter().max(), "l={l}: {tops:?}");
    }
}

#[test]
fn a_flag_that_flies_left_is_the_mirror_of_one_that_flies_right() {
    for l in [12, 30] {
        let right = cells(l, 2, 1);
        let left = cells(l, 2, -1);
        assert_eq!(left.len(), right.len());
        for (a, b) in right.iter().zip(&left) {
            assert_eq!((-a.0, a.1, a.2), (b.0, b.1, b.2));
        }
    }
}

#[test]
fn the_cloth_has_a_swallow_tail_on_the_larger_flags_only() {
    // 4 rows high: the two middle rows lose their last 2 columns at the fly.
    let rows = |l: i32, x: i32| cells(l, 0, 1).iter().filter(|c| c.0 == x).count();
    let (wide, high) = flag::size(30);
    assert_eq!((wide, high), (9, 4));
    assert_eq!(rows(30, wide), 2);
    assert_eq!(rows(30, wide - 2), 4);
    assert_eq!(rows(12, flag::size(12).0), 2, "3 by 2 has no tail");
    assert_eq!(cells(12, 0, 1).len(), 6);
}

#[test]
fn the_staff_is_a_wooden_post_from_above_the_cloth_to_the_masthead() {
    let mut put = Vec::new();
    flag::staff(&mut |x, y, c| put.push((x, y, c)), 7, 3, 12);
    let want: Vec<_> = (2..12).map(|y| (7, y, WOOD)).collect();
    assert_eq!(put, want);
}

#[test]
fn the_halyard_runs_from_just_above_the_deck_to_a_staff_over_the_foremast() {
    for rig in RIGS {
        for len in [11, 15, 23, 29, 35] {
            let d = Dims::new(len, rig);
            let fore = d.masts.last().expect("a mast");
            let (_, high) = flag::size(d.l);
            let run = rig::halyard(&d);
            assert_eq!(run.x, fore.x, "{rig:?} {len}");
            assert_eq!(run.mast_top, fore.top);
            assert_eq!(run.deck, fore.base - high);
            assert_eq!(run.top, (fore.top - high).max(1));
            assert!(run.top >= 1 && run.top < run.deck, "{rig:?} {len}: {run:?}");
            assert_eq!(ship_sprite(len, &look(rig)).halyard, run);
        }
    }
}

/// A ship's look with a signal flag of `colour` and no masthead light.
fn flown(rig: Rig, colour: Rgb) -> ShipLook {
    ShipLook {
        flag: Some(colour),
        ..look(rig)
    }
}

#[test]
fn the_flagged_sprite_is_the_unflagged_one_with_the_staff_and_cloth_drawn_on() {
    for rig in RIGS {
        for len in [12, 20, 30, 35] {
            let flagged = ship_sprite(len, &flown(rig, FLAG_BLOCKED));
            let bare = ship_sprite_unflagged(len, &flown(rig, FLAG_BLOCKED));
            assert_eq!(bare.halyard, flagged.halyard);
            assert_eq!(bare.lanterns, flagged.lanterns);
            assert_eq!(
                ship_sprite(len, &look(rig)).sprite,
                ship_sprite_unflagged(len, &look(rig)).sprite
            );
            let run = flagged.halyard;
            let mut drawn = bare.sprite.clone();
            let put = &mut |x, y, c| drawn.put(x, y, c);
            flag::staff(put, run.x, run.top, run.mast_top);
            flag::cloth(put, (run.x, run.top), 1, flagged.len, FLAG_BLOCKED, 0);
            assert_eq!(drawn, flagged.sprite, "{rig:?} {len}");
            assert_ne!(bare.sprite, flagged.sprite);
        }
    }
}

/// How many pixels of `s` are any of the colours the cloth of `colour` is drawn in.
fn cloth_pixels(s: &ShipSprite, colour: Rgb) -> usize {
    let light = mix(colour, Rgb::new(255, 250, 235), 64);
    let dark = shade(colour, 196);
    let all = [
        colour,
        light,
        dark,
        shade(colour, 170),
        shade(light, 170),
        shade(dark, 170),
    ];
    s.sprite
        .pixels()
        .iter()
        .flatten()
        .filter(|p| all.contains(p))
        .count()
}

#[test]
fn a_flag_adds_pixels_of_its_colour_and_none_adds_none() {
    for rig in RIGS {
        for colour in [FLAG_BLOCKED, FLAG_ERROR] {
            for len in [12, 18, 20, 30, 35] {
                let plain = ship_sprite(len, &look(rig));
                assert_eq!(cloth_pixels(&plain, colour), 0, "{rig:?} {len}: no flag");
                let flagged = ship_sprite(len, &flown(rig, colour));
                assert_eq!(
                    cloth_pixels(&flagged, colour),
                    cells(len, 0, 1).len(),
                    "{rig:?} {len} {colour:?}"
                );
                // The exact colour is the unshaded part of the fold, a share of the cloth.
                let exact = count(&flagged, colour);
                assert!(exact < cloth_pixels(&flagged, colour));
                assert!(len < 30 || exact > 0);
            }
        }
        // The foremast is the one that carries it: at the 10 by 5 size the unshaded cloth at
        // rest is 15 pixels.
        assert_eq!(
            count(&ship_sprite(35, &flown(rig, FLAG_BLOCKED)), FLAG_BLOCKED),
            15,
            "{rig:?}"
        );
    }
    assert_ne!(FLAG_BLOCKED, FLAG_ERROR);
    assert_eq!(FLAG_ERROR, Rgb::new(220, 40, 40));
}

#[test]
fn blocked_is_yellow_and_error_is_red() {
    let Rgb { r, g, b } = FLAG_BLOCKED;
    assert!(
        r >= 240 && (190..=230).contains(&g) && b <= 80,
        "{FLAG_BLOCKED:?}"
    );
    let Rgb { r, g, b } = FLAG_ERROR;
    assert!(r >= 200 && g <= 60 && b <= 60, "{FLAG_ERROR:?}");
}

#[test]
fn a_sloop_strikes_its_pennant_while_it_flies_a_flag_but_the_other_rigs_keep_theirs() {
    let pennant = |rig: Rig, flagged: bool| {
        let l = if flagged {
            flown(rig, FLAG_BLOCKED)
        } else {
            look(rig)
        };
        count(&ship_sprite(28, &l), PENNANT)
    };
    assert!(pennant(Rig::Sloop, false) > 0);
    assert_eq!(
        pennant(Rig::Sloop, true),
        0,
        "the staff stands where the pennant lay"
    );
    for rig in [Rig::Ship, Rig::Brig] {
        assert!(pennant(rig, false) > 0);
        assert_eq!(pennant(rig, true), pennant(rig, false), "{rig:?}");
    }
}
