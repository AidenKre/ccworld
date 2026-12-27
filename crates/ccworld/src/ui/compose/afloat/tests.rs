use super::*;
use crate::ui::labels::RESERVED;
use crate::world::fleet_draw::FLAG;
use ccworld_term::Rgb;

/// A dory of the coarse size placed at `at`, bow right: its picture box is 10 x 7 picture
/// pixels from four rows above the point.
fn dory(key: u32, at: (i32, i32)) -> Afloat {
    Afloat {
        key: (9, key),
        at,
        look: Look {
            size: 7,
            right: true,
        },
    }
}

fn glyph(col: u16, row: u16, ch: char) -> TextCell {
    TextCell {
        col,
        row,
        ch,
        fg: Rgb::new(1, 2, 3),
        bold: false,
    }
}

/// The keys of the dories `shown` keeps.
fn keys(shown: &Shown) -> Vec<u32> {
    shown.dories.iter().map(|d| d.key.1).collect()
}

/// Whether the dory at `(20, 24)`, over columns 10 to 14 and rows 5 to 6, stays shown with
/// `text`.
fn stays(text: &[TextCell]) -> bool {
    let mut shown = Shown::default();
    shown.take(&[dory(0, (20, 24))], None, &[]);
    shown.keep(text, (4, 159), 136);
    !shown.dories.is_empty()
}

#[test]
fn a_text_cell_under_any_part_of_the_picture_hides_the_dory() {
    assert_eq!(touched(&dory(0, (20, 24))), (10, 5, 14, 6));
    for (col, row) in [(10, 5), (14, 5), (10, 6), (14, 6), (12, 5)] {
        assert!(!stays(&[glyph(col, row, ' ')]), "{col} {row}");
    }
    for (col, row) in [(9, 5), (15, 5), (10, 4), (14, 7)] {
        assert!(stays(&[glyph(col, row, 'a')]), "{col} {row}");
    }
    // A wide char covers the cell to its right too.
    assert!(!stays(&[glyph(9, 5, '港')]));
    // The cells the selection marker keeps free of text hide a dory as well.
    assert!(!stays(&[glyph(12, 5, RESERVED)]));
}

#[test]
fn a_dory_that_reaches_into_a_bar_is_hidden() {
    for (interior, kept) in [((20, 27), true), ((24, 159), false), ((4, 23), false)] {
        let mut shown = Shown::default();
        shown.take(&[dory(0, (20, 24))], None, &[]);
        shown.keep(&[], interior, 136);
        assert_eq!(!shown.dories.is_empty(), kept, "{interior:?}");
    }
}

#[test]
fn a_box_over_the_frame_hides_what_it_touches_and_no_more() {
    let mut composer = Composer::new();
    composer
        .afloat
        .take(&[dory(0, (20, 24)), dory(1, (60, 24))], None, &[]);
    composer.cover((15, 0, 15, 40));
    assert_eq!(keys(&composer.afloat), [0, 1], "it starts beside the first");
    composer.cover((14, 6, 1, 1));
    assert_eq!(keys(&composer.afloat), [1]);
    composer.cover((0, 7, 80, 3));
    assert_eq!(keys(&composer.afloat), [1], "it starts under them");
    composer.cover((0, 0, 31, 6));
    assert_eq!(composer.afloat.dories, []);
}

#[test]
fn a_dory_is_placed_in_picture_pixels_at_its_box_and_its_picture_is_built_once() {
    let mut composer = Composer::new();
    composer
        .afloat
        .take(&[dory(0, (20, 24)), dory(1, (60, 24))], None, &[]);
    let small = composer.sprites();
    // The box starts four rows above the point; the terminal's adapter enlarges the picture.
    assert_eq!((small[0].key, small[0].x, small[0].y), ((9, 0), 20, 20));
    assert_eq!((small[1].x, small[1].y), (60, 20));
    assert!(Arc::ptr_eq(&small[0].picture, &small[1].picture));
    assert!(Arc::ptr_eq(
        &small[0].picture,
        &composer.sprites()[0].picture
    ));
    assert_eq!((small[0].picture.width, small[0].picture.height), (10, 7));
    assert_eq!(small[0].picture.device((11, 21)), (55, 37));
    assert_eq!((small[0].z, small[0].clip), (1, None));
    composer.afloat.clear();
    assert_eq!(composer.sprites(), []);
}

#[test]
fn a_dory_past_the_left_edge_keeps_its_negative_place() {
    let mut composer = Composer::new();
    composer.afloat.take(&[dory(0, (-3, 24))], None, &[]);
    assert_eq!(composer.sprites()[0].x, -3);
}

/// A part of the ship `key`, `size` picture pixels with its top left at `at`.
fn piece(key: (u64, u32), at: (i32, i32), size: (u16, u16), order: i32) -> Piece {
    Piece {
        key,
        at,
        picture: Arc::new(Picture {
            width: size.0,
            height: size.1,
            rgba: vec![9; usize::from(size.0) * usize::from(size.1) * 4],
        }),
        order,
        foot: at.1 + i32::from(size.1) - 1,
    }
}

/// A hull over columns 10 to 15 and rows 4 to 7.
fn hull() -> Piece {
    piece((5, HULL), (20, 16), (12, 16), 12)
}

/// The key's second half and the clip of each sprite `composer` shows.
fn clips(composer: &mut Composer) -> Vec<(u32, Option<Cells>)> {
    let sprites = composer.sprites();
    sprites.iter().map(|s| (s.key.1, s.clip)).collect()
}

/// The clips of the hull with `text` on the frame.
fn cut_by(text: &[TextCell]) -> Vec<(u32, Option<Cells>)> {
    let mut composer = Composer::new();
    composer.afloat.take(&[], None, &[hull()]);
    composer.afloat.keep(text, (4, 159), 136);
    clips(&mut composer)
}

#[test]
fn a_ship_that_nothing_touches_is_one_whole_picture_where_the_scene_has_it() {
    let mut composer = Composer::new();
    composer.afloat.take(&[], None, &[hull()]);
    composer.afloat.keep(&[], (4, 159), 136);
    let shown = composer.sprites();
    assert_eq!(shown.len(), 1);
    assert_eq!((shown[0].key, shown[0].x, shown[0].y), ((5, HULL), 20, 16));
    assert_eq!((shown[0].z, shown[0].clip), (12, None));
    assert!(Arc::ptr_eq(&shown[0].picture, &hull_of(&composer)));
    // Text beside it, above it and under it takes nothing from it.
    for (col, row) in [(9, 5), (16, 5), (12, 3), (12, 8)] {
        assert_eq!(
            cut_by(&[glyph(col, row, 'a')]),
            [(HULL, None)],
            "{col} {row}"
        );
    }
}

/// The picture of the first part `composer` holds.
fn hull_of(composer: &Composer) -> Arc<Picture> {
    Arc::clone(&composer.afloat.parts[0].piece.picture)
}

#[test]
fn a_label_across_a_ship_takes_its_own_cells_and_leaves_the_rest_showing() {
    let label = [glyph(12, 5, 'a'), glyph(13, 5, ' ')];
    assert_eq!(
        cut_by(&label),
        [
            (HULL, Some((10, 4, 6, 1))),
            (HULL + 1, Some((10, 6, 6, 2))),
            (HULL + 2, Some((10, 5, 2, 1))),
            (HULL + 3, Some((14, 5, 2, 1))),
        ]
    );
    // A wide char takes the cell to its right too, and the marker's cells are taken as well.
    let wide = cut_by(&[glyph(12, 5, '港')]);
    assert_eq!(wide, cut_by(&label));
    let kept = cut_by(&[glyph(15, 7, RESERVED)]);
    assert_eq!(
        kept,
        [(HULL, Some((10, 4, 6, 3))), (HULL + 1, Some((10, 7, 5, 1)))]
    );
    // A label over all of it leaves nothing to show.
    let all: Vec<TextCell> = (4..=7)
        .flat_map(|row| (10..=15).map(move |col| glyph(col, row, 'x')))
        .collect();
    assert_eq!(cut_by(&all), []);
}

#[test]
fn a_ship_is_cut_at_the_bars_and_at_the_edges_of_the_frame() {
    let shown = |at: (i32, i32), interior: (i32, i32), cols: u16| {
        let mut composer = Composer::new();
        composer
            .afloat
            .take(&[], None, &[piece((5, HULL), at, (12, 16), 4)]);
        composer.afloat.keep(&[], interior, cols);
        clips(&mut composer)
    };
    assert_eq!(shown((20, 16), (16, 31), 136), [(HULL, None)]);
    assert_eq!(
        shown((20, 16), (20, 159), 136),
        [(HULL, Some((10, 5, 6, 3)))]
    );
    assert_eq!(shown((20, 16), (4, 27), 136), [(HULL, Some((10, 4, 6, 3)))]);
    assert_eq!(shown((20, 16), (4, 159), 13), [(HULL, Some((10, 4, 3, 4)))]);
    assert_eq!(shown((20, 16), (4, 159), 16), [(HULL, None)]);
    assert_eq!(shown((-6, 16), (4, 159), 136), [(HULL, Some((0, 4, 3, 4)))]);
    assert_eq!(shown((20, 16), (32, 159), 136), []);
    assert_eq!(shown((20, 16), (4, 15), 136), []);
    assert_eq!(shown((20, 16), (4, 159), 10), []);
}

#[test]
fn a_box_over_the_frame_takes_its_cells_from_the_ships() {
    let mut composer = Composer::new();
    let far = piece((6, HULL), (60, 16), (12, 16), 4);
    composer.afloat.take(&[], None, &[hull(), far]);
    composer.afloat.keep(&[], (4, 159), 136);
    composer.cover((16, 0, 14, 40));
    assert_eq!(clips(&mut composer), [(HULL, None), (HULL, None)]);
    composer.cover((0, 6, 14, 30));
    assert_eq!(
        clips(&mut composer),
        [
            (HULL, Some((10, 4, 6, 2))),
            (HULL + 1, Some((14, 6, 2, 2))),
            (HULL, None)
        ]
    );
    composer.cover((0, 0, 136, 40));
    assert_eq!(composer.sprites(), []);
}

#[test]
fn a_dory_lies_over_the_ships_whose_waterline_it_has_passed() {
    let mut composer = Composer::new();
    // Waterlines in rows 31 and 51; the flag is no hull and counts for nothing.
    let ships = [
        piece((5, HULL), (20, 16), (12, 16), 4),
        piece((5, FLAG), (22, 10), (4, 3), 5),
        piece((6, HULL), (40, 36), (12, 16), 12),
    ];
    let dories = [30, 31, 50, 51, 90].map(|y| dory(0, (100, y)));
    composer.afloat.take(&dories, None, &ships);
    composer.afloat.keep(&[], (4, 159), 136);
    let shown = composer.sprites();
    let heights: Vec<i32> = shown.iter().map(|s| s.z).collect();
    assert_eq!(heights, [4, 5, 12, 1, 9, 9, 17, 17]);
    assert_eq!(shown[3].key, (9, 0));
}

#[test]
fn text_takes_cells_only_from_the_ships_in_its_row_and_each_frame_starts_afresh() {
    let mut composer = Composer::new();
    let low = piece((6, HULL), (20, 48), (12, 16), 12);
    composer.afloat.take(&[], None, &[hull(), low]);
    composer.afloat.keep(&[glyph(10, 12, 'a')], (4, 159), 136);
    assert_eq!(
        clips(&mut composer),
        [
            (HULL, None),
            (HULL, Some((10, 13, 6, 3))),
            (HULL + 1, Some((11, 12, 5, 1)))
        ]
    );
    // The same ships with the text gone: nothing of the last frame's cut is left.
    composer.afloat.take(&[], None, &[hull()]);
    composer.afloat.keep(&[glyph(10, 12, 'a')], (4, 159), 136);
    assert_eq!(clips(&mut composer), [(HULL, None)]);
    composer.afloat.clear();
    assert_eq!(composer.sprites(), []);
}

#[test]
fn the_ships_are_cells_until_pictures_are_asked_for() {
    let mut composer = Composer::new();
    assert!(!composer.afloat.on);
    composer.set_pictures(true);
    assert!(composer.afloat.on);
    composer.set_pictures(false);
    assert!(!composer.afloat.on);
}

/// An owl's picture over columns 10 to 13 and rows 5 to 6.
fn owl(slot: usize) -> Aloft {
    Aloft {
        slot,
        at: (20, 21),
        picture: Arc::new(Picture {
            width: 8,
            height: 7,
            rgba: vec![255; 8 * 7 * 4],
        }),
    }
}

#[test]
fn an_owl_under_text_a_bar_or_a_box_is_hidden_whole() {
    let kept = |text: &[TextCell], interior| {
        let mut shown = Shown {
            owls: vec![owl(0)],
            ..Shown::default()
        };
        shown.keep(text, interior, 136);
        !shown.owls.is_empty()
    };
    assert_eq!(crossed(&owl(0)), (10, 5, 13, 6));
    assert!(kept(&[glyph(9, 5, 'a'), glyph(14, 6, 'a')], (20, 27)));
    for (col, row) in [(10, 5), (13, 6)] {
        assert!(!kept(&[glyph(col, row, ' ')], (4, 159)), "{col} {row}");
    }
    for interior in [(24, 159), (4, 23)] {
        assert!(!kept(&[], interior), "{interior:?}");
    }
    let mut composer = Composer::new();
    composer.afloat.owls = vec![owl(0)];
    composer.cover((14, 5, 3, 3));
    assert_eq!(composer.afloat.owls.len(), 1);
    composer.cover((13, 6, 1, 1));
    assert_eq!(composer.afloat.owls.len(), 0);
}

#[test]
fn an_owl_lies_over_the_dories_and_is_placed_by_its_slot() {
    let mut composer = Composer::new();
    composer.afloat.take(&[dory(0, (60, 24))], None, &[]);
    composer.afloat.owls = vec![owl(4), owl(1)];
    let all = composer.sprites();
    assert_eq!((all[1].key, all[1].x, all[1].y), ((u64::MAX, 4), 20, 21));
    assert_eq!((all[2].key, all[2].z), ((u64::MAX, 1), all[1].z + 1));
    assert!(all[1].z > all[0].z);
    assert_eq!(all[1].clip, None);
    composer.afloat.clear();
    assert_eq!(composer.sprites(), []);
}
