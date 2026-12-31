//! Tests for slack sails: how a hanging cloth is cut, and how every rig looks with no wind.

use super::super::slack::hang;
use super::*;

const LIT: Rgb = Rgb::new(151, 153, 155);
const DARK: Rgb = Rgb::new(104, 105, 107);
const WOOD: Rgb = Rgb::new(58, 40, 30);
const ROPE: Rgb = Rgb::new(88, 80, 78);
const PENNANT: Rgb = Rgb::new(196, 52, 52);

/// The rig with its sails in `sails`, at hull length `len`.
fn with(rig: Rig, len: i32, sails: Sails) -> ShipSprite {
    ship_sprite(len, &ShipLook { sails, ..look(rig) })
}

/// The rows of column `x` that `sp` paints, first and last.
fn rows(sp: &Sprite, x: i32) -> (i32, i32) {
    let on: Vec<i32> = (0..sp.height())
        .filter(|&y| sp.get(x, y).is_some())
        .collect();
    (on[0], on[on.len() - 1])
}

#[test]
fn a_cloth_hangs_longest_where_it_is_made_fast_in_folds_with_a_darker_foot() {
    for (fast, step) in [(1, 1), (5, -1)] {
        let mut sp = Sprite::new(7, 12);
        hang(&mut sp, (fast, 1, 9), (fast + 4 * step, 3, 5));
        let col = |k: i32| fast + k * step;
        let cut: Vec<_> = (0..5).map(|k| rows(&sp, col(k))).collect();
        assert_eq!(cut, [(1, 9), (1, 8), (2, 7), (2, 6), (3, 5)]);
        let above_foot: Vec<_> = (0..5).map(|k| sp.get(col(k), cut[0].0 + 2)).collect();
        assert_eq!(above_foot, [LIT, DARK, LIT, DARK, LIT].map(Some));
        assert_eq!(sp.get(col(0), 9), Some(Rgb::new(121, 122, 125)));
        assert_eq!(sp.get(col(1), 8), Some(Rgb::new(84, 84, 86)));
        assert_eq!(sp.get(fast - step, 5), None);
        assert_eq!(sp.get(col(5), 4), None);
    }
}

#[test]
fn a_cloth_of_one_column_is_drawn() {
    let mut sp = Sprite::new(3, 6);
    hang(&mut sp, (1, 1, 4), (1, 1, 4));
    assert_eq!(rows(&sp, 1), (1, 4));
    assert_eq!(sp.bounds(), Some((1, 1, 1, 4)));
}

#[test]
fn slack_sails_look_like_no_other_state_at_every_length_and_leave_the_hull_alone() {
    // Each rig from the shortest hull the smallest view gives it.
    for (rig, shortest) in RIGS.into_iter().zip([18, 15, 11]) {
        for len in shortest..=40 {
            let slack = with(rig, len, Sails::Slack);
            for other in [Sails::Set, Sails::Half, Sails::Furled] {
                let other = with(rig, len, other);
                assert_ne!(slack.sprite, other.sprite, "{rig:?} {len}");
                let size = |s: &ShipSprite| (s.sprite.width(), s.sprite.height());
                assert_eq!(size(&slack), size(&other), "{rig:?} {len}");
                assert_eq!(slack.lanterns, other.lanterns, "{rig:?} {len}");
            }
            // From the near deck edge down the sails never reach.
            let set = with(rig, len, Sails::Set);
            let d = Dims::new(len, rig);
            for y in d.cy..d.th {
                for x in 0..d.tw {
                    let (a, b) = (slack.sprite.get(x, y), set.sprite.get(x, y));
                    assert_eq!(a, b, "{rig:?} {len} ({x}, {y})");
                }
            }
        }
    }
}

#[test]
fn slack_canvas_is_duller_and_less_than_full_canvas_and_only_a_sloop_s_reaches_the_bowsprit() {
    for rig in RIGS {
        for len in [11, 15, 18, 23, 29, 35] {
            let (slack, set) = (with(rig, len, Sails::Slack), with(rig, len, Sails::Set));
            assert!(cloth(&slack) < cloth(&set), "{rig:?} {len}");
            let d = Dims::new(len, rig);
            let fore = d.masts[d.masts.len() - 1].x;
            let bright = |s: &ShipSprite, from: i32| {
                (from..d.tw)
                    .flat_map(|x| (0..d.cy - d.dw).map(move |y| (x, y)))
                    .filter_map(|(x, y)| s.sprite.get(x, y))
                    .filter(|&c| cloth_px(c) && c != SNOW)
                    .count()
            };
            // The jib of a full sail fills the way to the bowsprit's tip. Slack, it ends short,
            // but for the sloop's, which stays on its stay.
            let half_way = i32::midpoint(fore, d.tip.0) + 1;
            assert!(bright(&set, half_way) > 0, "{rig:?} {len}");
            let on_the_stay = bright(&slack, half_way) > 0;
            assert_eq!(on_the_stay, rig == Rig::Sloop, "{rig:?} {len}");
            assert!(
                slack.sprite.pixels().contains(&Some(LIT)),
                "{rig:?} {len}: a fold"
            );
        }
    }
}

/// The rows of column `x` above the deck in which `s` shows sailcloth, light or dull,
/// from the top down.
fn canvas_rows(s: &ShipSprite, d: &Dims, x: i32) -> Vec<i32> {
    let dull = |c: Rgb| c.r.abs_diff(c.g) <= 2 && c.b.abs_diff(c.g) <= 6 && c != ROPE;
    (0..d.far_at(x))
        .filter(|&y| s.sprite.get(x, y).is_some_and(dull))
        .collect()
}

#[test]
fn a_slack_sloop_s_sails_keep_every_fastened_edge_of_the_full_ones() {
    for len in 11..=40 {
        let (slack, set) = (
            with(Rig::Sloop, len, Sails::Slack),
            with(Rig::Sloop, len, Sails::Set),
        );
        let d = Dims::new(len, Rig::Sloop);
        let mast = d.masts[0].x;
        let rows = |s: &ShipSprite, x: i32| canvas_rows(s, &d, x);
        // The stay, from the masthead to the tack, and the gaff, from the mast to its end.
        let gaff_end = mast - pct(len, 34).max(3);
        for x in (gaff_end..mast).chain(mast + 1..d.tip.0) {
            assert!(!rows(&set, x).is_empty(), "{len} {x}");
            assert_eq!(rows(&slack, x)[0], rows(&set, x)[0], "{len} {x}");
        }
        // The mast, and the corner at the boom's end.
        let foot = d.far_at(mast) - 2;
        assert!(rows(&slack, mast - 1).starts_with(&rows(&set, mast - 1)));
        for s in [&slack, &set] {
            assert_eq!(rows(s, gaff_end - 1).last(), Some(&foot), "{len}");
        }
    }
}

#[test]
fn a_slack_sloop_s_free_corner_droops_and_its_belly_sags_over_the_boom() {
    for len in 11..=40 {
        let (slack, set) = (
            with(Rig::Sloop, len, Sails::Slack),
            with(Rig::Sloop, len, Sails::Set),
        );
        let d = Dims::new(len, Rig::Sloop);
        let mast = d.masts[0].x;
        let lowest = |s: &ShipSprite| {
            let by_the_mast = mast + 1..=mast + 1 + pct(len, 20);
            by_the_mast
                .filter_map(|x| canvas_rows(s, &d, x).last().copied())
                .max()
        };
        let boom = d.far_at(mast) - 1;
        assert_eq!(lowest(&slack), Some(boom), "{len}");
        assert!(lowest(&set) < lowest(&slack), "{len}");
        // Sea shows between the mast and the drooping corner.
        assert_eq!(slack.sprite.get(mast + 1, boom), None, "{len}");
        let w = pct(len, 34).max(3);
        let on_the_boom = |x: i32| slack.sprite.get(x, boom);
        assert_eq!(on_the_boom(mast - 1), Some(WOOD), "{len}");
        assert_eq!(on_the_boom(mast - w - 1), Some(WOOD), "{len}");
        assert!(
            canvas_rows(&slack, &d, mast - 1 - w / 2).contains(&boom),
            "{len}"
        );
    }
}

/// The sloop of `len` above its deck, a character a pixel: a fold `#`, a hollow `:`, the two at
/// the foot of the cloth `+` and `.`, wood `w`, rope `r`, the pennant `p`, anything else of the
/// ship `?`, nothing a space.
fn sloop_above_deck(len: i32) -> Vec<String> {
    let s = with(Rig::Sloop, len, Sails::Slack).sprite;
    let d = Dims::new(len, Rig::Sloop);
    let mast = &d.masts[0];
    let sign = |c: Option<Rgb>| match c {
        None => ' ',
        Some(LIT) => '#',
        Some(DARK) => ':',
        Some(WOOD) => 'w',
        Some(ROPE) => 'r',
        Some(PENNANT) => 'p',
        Some(c) if c == Rgb::new(121, 122, 125) => '+',
        Some(c) if c == Rgb::new(84, 84, 86) => '.',
        Some(_) => '?',
    };
    (mast.top..d.far_at(mast.x))
        .map(|y| {
            (0..s.width())
                .map(|x| sign(s.get(x, y)))
                .collect::<String>()
        })
        .map(|row| row.trim_end().to_owned())
        .collect()
}

#[test]
fn a_slack_sloop_is_drawn_fold_by_fold() {
    assert_eq!(
        sloop_above_deck(11),
        [
            "         wp",
            "        ww#p",
            "      ww#w+#",
            "     w:##w #:#",
            "   ?+#:#+w #:##",
            "   ww+.+ww +.++.w"
        ]
    );
    assert_eq!(
        sloop_above_deck(23),
        [
            "               wp",
            "              rwrp",
            "             www# r",
            "         wwww##w##:rr",
            "       ww:##:##w##:##r",
            "       ##:##:##w##:##:rr",
            "        #:##:##w+#:##:##r",
            "       r :##:##w #:##:##:rr",
            "      r #:##:##w +:##:##.##r",
            "   ? r ##:##:##w  :##.#+ ++.#r",
            "   wr .+#:##:++w  :#+ +     ++r",
            "   r??ww+.++.www  .+        ww"
        ]
    );
}

#[test]
fn a_short_mast_hangs_one_cloth_over_its_yards_and_a_tall_one_a_cloth_a_yard() {
    // The rows of the column beside the brig's foremast that are the lower yard's wood.
    let yards = |len: i32| {
        let s = with(Rig::Brig, len, Sails::Slack);
        let m = &Dims::new(len, Rig::Brig).masts[1];
        (m.top + 3..m.base - 3)
            .filter(|&y| s.sprite.get(m.x, y) == Some(WOOD))
            .count()
    };
    assert_eq!((yards(15), yards(29)), (0, 1));
}

#[test]
fn every_slack_rig_at_the_lengths_a_window_shows_is_pinned() {
    let sums: Vec<u64> = RIGS
        .iter()
        .zip([[18, 35], [15, 29], [11, 23]])
        .flat_map(|(&rig, lens)| lens.map(|len| with(rig, len, Sails::Slack).sprite.checksum()))
        .collect();
    assert_eq!(
        sums,
        [
            10_204_254_005_517_926_888,
            11_198_040_758_193_649_309,
            18_130_835_031_443_217_407,
            16_170_546_511_827_905_853,
            7_770_213_572_313_497_783,
            11_186_002_822_047_202_308
        ]
    );
}
