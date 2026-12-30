//! Tests for slack sails: how a hanging cloth is cut, and how every rig looks with no wind.

use super::super::slack::hang;
use super::*;

const LIT: Rgb = Rgb::new(151, 153, 155);
const DARK: Rgb = Rgb::new(104, 105, 107);
const WOOD: Rgb = Rgb::new(58, 40, 30);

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
fn slack_canvas_is_duller_and_less_than_full_canvas_and_leaves_the_bowsprit_bare() {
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
            // The jib of a full sail fills the way to the bowsprit's tip; slack, it ends short.
            let half_way = i32::midpoint(fore, d.tip.0) + 1;
            assert!(bright(&set, half_way) > 0, "{rig:?} {len}");
            assert_eq!(bright(&slack, half_way), 0, "{rig:?} {len}");
            assert!(
                slack.sprite.pixels().contains(&Some(LIT)),
                "{rig:?} {len}: a fold"
            );
        }
    }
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
            18_390_449_673_834_121_846,
            6_772_438_821_239_841_263
        ]
    );
}
