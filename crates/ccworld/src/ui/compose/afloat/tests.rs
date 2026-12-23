use super::*;
use crate::ui::labels::RESERVED;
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
    shown.take(&[dory(0, (20, 24))]);
    shown.keep(text, (4, 159));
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
        shown.take(&[dory(0, (20, 24))]);
        shown.keep(&[], interior);
        assert_eq!(!shown.dories.is_empty(), kept, "{interior:?}");
    }
}

#[test]
fn a_box_over_the_frame_hides_what_it_touches_and_no_more() {
    let mut composer = Composer::new();
    composer
        .afloat
        .take(&[dory(0, (20, 24)), dory(1, (60, 24))]);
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
fn a_sprite_is_placed_in_device_pixels_at_its_box_and_built_once_per_cell_size() {
    let mut composer = Composer::new();
    composer
        .afloat
        .take(&[dory(0, (20, 24)), dory(1, (60, 24))]);
    let small = composer.sprites((8, 16));
    // Picture (20, 20) with 4 device pixels to a picture pixel each way.
    assert_eq!((small[0].key, small[0].x, small[0].y), ((9, 0), 80, 80));
    assert_eq!((small[1].x, small[1].y), (240, 80));
    assert!(Arc::ptr_eq(&small[0].picture, &small[1].picture));
    assert!(Arc::ptr_eq(
        &small[0].picture,
        &composer.sprites((8, 16))[0].picture
    ));
    let odd = composer.sprites((11, 21));
    assert_eq!((odd[0].x, odd[0].y), (110, 105));
    assert_eq!((odd[0].picture.width, odd[0].picture.height), (55, 37));
    composer.afloat.clear();
    assert_eq!(composer.sprites((8, 16)), []);
}

#[test]
fn a_dory_past_the_left_edge_keeps_its_negative_place() {
    let mut composer = Composer::new();
    composer.afloat.take(&[dory(0, (-3, 24))]);
    assert_eq!(composer.sprites((10, 20))[0].x, -15);
}
