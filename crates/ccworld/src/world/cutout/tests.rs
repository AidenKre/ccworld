use super::*;

const RED: Rgb = Rgb::new(200, 30, 40);

/// The pixel `(x, y)` of `p`.
fn at(p: &Picture, x: usize, y: usize) -> [u8; 4] {
    let i = (y * usize::from(p.width) + x) * 4;
    p.rgba[i..i + 4].try_into().unwrap()
}

#[test]
fn a_pixel_set_is_solid_a_blended_one_keeps_its_share_and_an_untouched_one_is_clear() {
    let black = Rgb::new(0, 0, 0);
    let white = Rgb::new(255, 255, 255);
    assert_eq!(pixel(black, white), [0, 0, 0, 0]);
    assert_eq!(pixel(RED, RED), [200, 30, 40, 255]);
    // Half of red over black and over white.
    let half = pixel(Rgb::new(100, 15, 20), Rgb::new(228, 143, 148));
    assert_eq!(half[3], 127);
    assert!(
        half[0].abs_diff(200) <= 1 && half[1].abs_diff(30) <= 1,
        "{half:?}"
    );
    // Light added to black, and to white where it changes nothing: its hue at its strength.
    assert_eq!(pixel(Rgb::new(128, 64, 0), white), [255, 127, 0, 128]);
}

#[test]
fn a_cutout_is_the_box_of_what_was_painted_and_says_where_it_lay() {
    let paint = |c: &mut Canvas| {
        c.set(4, 3, RED);
        c.blend(6, 5, RED, 128);
    };
    let (picture, at_) = cutout((12, 9), &paint).unwrap();
    assert_eq!(at_, (4, 3));
    assert_eq!((picture.width, picture.height), (3, 3));
    assert_eq!(picture.rgba.len(), 3 * 3 * 4);
    assert_eq!(at(&picture, 0, 0), [200, 30, 40, 255]);
    assert!((127..=128).contains(&at(&picture, 2, 2)[3]));
    let clear = (0..3)
        .flat_map(|y| (0..3).map(move |x| (x, y)))
        .filter(|&(x, y)| at(&picture, x, y)[3] == 0);
    assert_eq!(clear.count(), 7);
}

#[test]
fn nothing_painted_is_no_cutout() {
    assert!(cutout((8, 8), &|_| {}).is_none());
    assert!(cutout((0, 0), &|c| c.set(0, 0, RED)).is_none());
    let both = grounds((5, 4), &|_| {});
    assert_eq!(painted(&both), None);
    assert_eq!((both.0.width(), both.1.height()), (5, 4));
    assert_eq!(both.1.get(4, 3), Some(Rgb::new(255, 255, 255)));
}

#[test]
fn a_cut_past_the_canvas_is_clear_there() {
    let both = grounds((2, 2), &|c| c.set(1, 1, RED));
    assert_eq!(painted(&both), Some((1, 1, 1, 1)));
    let picture = cut(&both, (1, 1, 2, 1));
    assert_eq!((picture.width, picture.height), (2, 1));
    assert_eq!(picture.rgba, [200, 30, 40, 255, 0, 0, 0, 0]);
}
