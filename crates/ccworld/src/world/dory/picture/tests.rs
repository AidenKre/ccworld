use super::*;

const SMALL: Look = Look {
    size: 7,
    right: true,
};

/// The alpha and colour of the pixel `(x, y)` of `p`.
fn at(p: &Picture, x: u16, y: u16) -> [u8; 4] {
    let i = (usize::from(y) * usize::from(p.width) + usize::from(x)) * 4;
    p.rgba[i..i + 4].try_into().unwrap()
}

#[test]
fn the_box_holds_the_boat_and_its_glow_and_nothing_more() {
    // The boat is 7 by 7 with its top plank in row 4; the glow of 3 round the flame at
    // column 6 reaches two columns past the bow and no higher than the mast.
    assert_eq!(SMALL.bounds(), (0, -4, 10, 7));
    let left = Look {
        right: false,
        ..SMALL
    };
    assert_eq!(left.bounds(), (-3, -4, 10, 7));
    let large = Look { size: 13, ..SMALL };
    assert_eq!(large.bounds(), (0, -9, 18, 13));
}

#[test]
fn each_look_has_its_own_key() {
    let looks = [(7, false), (7, true), (13, false), (13, true)];
    let keys = looks.map(|(size, right)| Look { size, right }.picture((2, 4)).key);
    assert_eq!(keys, [0, 1, 2, 3]);
}

#[test]
fn a_picture_is_the_box_at_the_size_of_the_cells() {
    let p = SMALL.picture((8, 16));
    assert_eq!((p.width, p.height), (40, 28));
    assert_eq!(p.rgba.len(), 40 * 28 * 4);
    // Column 4 of row 0 is the mast, one picture pixel being 4 by 4 device pixels.
    for (x, y) in [(16, 0), (19, 3)] {
        assert_eq!(at(&p, x, y), [84, 58, 38, 255], "{x} {y}");
    }
    assert_eq!(at(&p, 15, 0)[3], 0, "nothing beside the mast");
}

#[test]
fn a_cell_that_does_not_divide_gives_some_pixels_one_more() {
    // 11 across is 5.5 for a picture pixel and 21 down 5.25.
    let p = SMALL.picture((11, 21));
    assert_eq!((p.width, p.height), (55, 37));
    // The mast, picture column 4, starts at device pixel 22 and ends before 28.
    let mast: Vec<u16> = (0..p.width)
        .filter(|&x| at(&p, x, 0) == [84, 58, 38, 255])
        .collect();
    assert_eq!(mast, [22, 23, 24, 25, 26, 27]);
}

#[test]
fn a_blended_pixel_and_the_glow_are_let_through_in_their_share() {
    let p = SMALL.picture((2, 4));
    // The shadow is 77/256 of a near black.
    let shadow = at(&p, 1, 6);
    assert!((75..=78).contains(&shadow[3]), "{shadow:?}");
    assert!(shadow[0] < 10 && shadow[2] < 20, "{shadow:?}");
    // Past the bow there is only the lantern's light: amber, faint.
    let glow = at(&p, 8, 3);
    assert!((1..200).contains(&glow[3]), "{glow:?}");
    assert!(glow[0] > 240 && glow[2] < 100, "{glow:?}");
}
