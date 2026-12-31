//! Tests of a man's pictures and the fire's: their shape by letters, their edge and light, and
//! what a hidden pixel does.

use super::*;
use crate::world::spotlight;

const GROUND: Rgb = Rgb::new(0, 0, 0);
/// Where the feet stand on the test's canvas, and its size.
const AT: (i32, i32) = (6, 9);
const SIZE: (i32, i32) = (13, 11);

/// `look` painted on black: a letter for each solid pixel, `*` for light, `:` for the edge.
fn drawn_on(look: Look, hidden: &dyn Fn(i32, i32) -> bool) -> Vec<String> {
    let mut c = Canvas::new(SIZE.0, SIZE.1);
    c.rect((0, 0), (SIZE.0 - 1, SIZE.1 - 1), GROUND, 256);
    paint(&mut c, AT, look, hidden);
    let letter = |rgb: Rgb| {
        let solid = "YysgOFBbkhWLlrwm".chars().find(|&ch| ink(ch) == Some(rgb));
        match solid {
            _ if rgb == GROUND => '.',
            Some(ch) => ch,
            None if rgb.r > rgb.b => '*',
            None => ':',
        }
    };
    let row = |y| (0..SIZE.0).map(|x| letter(c.get(x, y).unwrap())).collect();
    (0..SIZE.1).map(row).collect()
}

fn picture(facing: Facing, pose: Pose) -> Vec<String> {
    drawn_on(Look::Man(facing, pose), &|_, _| false)
}

#[test]
fn a_man_stands_in_a_soft_edge_with_his_lantern_the_way_he_faces() {
    let right = picture(Facing::Right, Pose::Stand);
    assert_eq!(
        right,
        [
            ".....:::.....",
            "....:yyY::...",
            "...:yyyyYY:..",
            "...:s:FF::...",
            "....:sBB:*...",
            "...:syyYYh*..",
            "...:syyY:L**.",
            "...:ssyY:l**.",
            "....:k:b***..",
            "....:k.bb*...",
            ".....:.::....",
        ]
    );
    let left: Vec<String> = right.iter().map(|r| r.chars().rev().collect()).collect();
    assert_eq!(picture(Facing::Left, Pose::Stand), left);
}

/// The columns of the near boot and of the far one that stand on the snow in step `n`.
fn down(n: usize) -> (Vec<usize>, Vec<usize>) {
    let row = &picture(Facing::Right, Pose::Walk(n))[9];
    let of = |ch: char| row.match_indices(ch).map(|m| m.0).collect();
    (of('b'), of('k'))
}

#[test]
fn the_boot_that_carries_him_keeps_its_place_on_the_snow_as_he_goes_by() {
    // He goes one pixel to the right a step, so a boot that stands goes one to the left.
    for n in 0..4 {
        let (near, far) = (down(n).0, down(n + 4).1);
        assert_eq!(near, [7 - n, 8 - n], "step {n}");
        assert_eq!(far, near, "step {n}: the other leg does the same");
    }
    assert_eq!(down(0).1, [3, 4], "both are down as he changes feet");
    assert_eq!(down(4).0, [3, 4]);
    for n in [1, 2, 3] {
        assert_eq!((down(n).1, down(n + 4).0), (vec![], vec![]), "step {n}");
    }
}

/// The column of the lantern's flame.
fn flame(facing: Facing, pose: Pose) -> usize {
    picture(facing, pose)[7].find('l').unwrap()
}

#[test]
fn the_lantern_swings_as_he_walks() {
    let swing = |f| [0, 1, 2, 3, 4, 5, 6, 7].map(|n| flame(f, Pose::Walk(n)));
    assert_eq!(swing(Facing::Right), [9, 10, 10, 9, 9, 8, 8, 9]);
    assert_eq!(swing(Facing::Left), [3, 2, 2, 3, 3, 4, 4, 3]);
    assert_eq!(swing(Facing::Toward), [9, 9, 10, 10, 10, 10, 9, 9]);
    assert_eq!(
        picture(Facing::Left, Pose::Walk(8)),
        picture(Facing::Left, Pose::Walk(0))
    );
}

#[test]
fn he_shows_his_face_as_he_comes_and_his_back_as_he_goes() {
    let has = |facing, ch: char| picture(facing, Pose::Walk(2)).concat().contains(ch);
    assert!(has(Facing::Toward, 'F') && has(Facing::Toward, 'B'));
    assert!(!has(Facing::Away, 'F') && !has(Facing::Away, 'B'));
    let legs = |n| picture(Facing::Toward, Pose::Walk(n))[8..10].to_vec();
    assert_eq!(legs(0), ["....:k:b:**..", ".....::b:*..."]);
    assert_eq!(legs(4), ["....:k:b:***.", "....:k::..*.."]);
}

#[test]
fn what_he_does_standing_is_seen() {
    let of = |pose| picture(Facing::Right, pose);
    assert_eq!(of(Pose::Lift)[2..4], ["...:yyyyYYL**", "...:s:FFY:l**"]);
    assert_eq!(of(Pose::Glance)[3], "....:FFF::...");
    assert_eq!(
        of(Pose::Stamp(true))[8..10],
        ["....:kbbb**..", "....:k:::*..."]
    );
    assert_eq!(
        of(Pose::Stamp(false))[8..10],
        ["...:kk:b***..", "....:::bb*..."]
    );
    assert_eq!(of(Pose::Warm)[5], "...:syyyOFF:.");
    assert_eq!(of(Pose::Rub)[3..5], ["...:s:FFF:...", "....:sBOF:..."]);
    assert_eq!(of(Pose::WarmStamp)[..8], of(Pose::Warm)[..8]);
    assert_eq!(
        of(Pose::WarmStamp)[8..10],
        ["....:kbbb:...", "....:k:::...."]
    );
    for pose in [Pose::Warm, Pose::Rub, Pose::WarmStamp] {
        assert!(
            !of(pose).concat().contains(['h', 'L', 'l', '*']),
            "no lantern"
        );
    }
}

#[test]
fn the_fire_flickers_over_its_logs_and_lights_the_snow() {
    let shapes: Vec<_> = (0..FLAMES)
        .map(|n| drawn_on(Look::Fire(n), &|_, _| false))
        .collect();
    for (n, fire) in shapes.iter().enumerate() {
        assert_eq!(fire[9], ".***wrlrm***.", "{n}");
        assert_eq!(fire[10], "..*********..", "{n}: its pool of light");
        for other in &shapes[..n] {
            assert_ne!(fire, other);
        }
    }
    assert_eq!(
        shapes[0][2..9],
        [
            "......*......",
            ".....***.....",
            "....**L**....",
            "....**Ll**...",
            "...**LWl**...",
            "..**lWWl**...",
            "..**rlWlr**..",
        ]
    );
    assert_eq!(drawn_on(Look::Fire(FLAMES), &|_, _| false), shapes[0]);
}

#[test]
fn light_and_edge_are_as_strong_as_they_should_be() {
    let mut c = Canvas::new(SIZE.0, SIZE.1);
    let white = Rgb::new(255, 255, 255);
    c.rect((0, 0), (SIZE.0 - 1, SIZE.1 - 1), white, 256);
    paint(
        &mut c,
        AT,
        Look::Man(Facing::Right, Pose::Stand),
        &|_, _| false,
    );
    let mixed = |rgb: Rgb, alpha: Alpha| {
        let mut one = Canvas::new(1, 1);
        one.rect((0, 0), (0, 0), white, 256);
        one.blend(0, 0, rgb, alpha);
        one.get(0, 0)
    };
    assert_eq!(c.get(5, 0), mixed(EDGE, EDGE_OVER), "over his hat");
    assert_eq!(c.get(3, 6), mixed(EDGE, EDGE_BESIDE), "behind his coat");
    assert_eq!(c.get(5, 10), mixed(EDGE, EDGE_LEGS), "under his boot");
    assert_eq!(c.get(6, 9), Some(white), "between his legs");
    assert_eq!(
        c.get(10, 7),
        mixed(GLOW, LANTERN_GLOW[0]),
        "beside the flame"
    );
    assert_eq!(
        c.get(11, 7),
        mixed(GLOW, LANTERN_GLOW[1]),
        "farther from it"
    );
    assert_eq!(c.get(12, 7), Some(white));
    let mut c = Canvas::new(SIZE.0, SIZE.1);
    c.rect((0, 0), (SIZE.0 - 1, SIZE.1 - 1), white, 256);
    paint(&mut c, AT, Look::Fire(0), &|_, _| false);
    let red = |x, y| c.get(x, y).unwrap().b;
    assert!(
        red(6, 10) < red(3, 10) && red(3, 10) < red(1, 10),
        "it fades to its rim"
    );
}

#[test]
fn nothing_he_carries_or_lights_is_as_bright_as_the_beam() {
    let bright = |c: Rgb| u32::from(c.r) * 3 + u32::from(c.g) * 6 + u32::from(c.b);
    for ch in "YysgOFBbkhWLlrwm".chars() {
        let rgb = ink(ch).unwrap();
        assert!(bright(rgb) < bright(spotlight::LIGHT), "{ch}");
    }
    assert!(bright(GLOW) < bright(spotlight::LIGHT));
    assert_eq!(ink('.'), None);
}

#[test]
fn a_hidden_pixel_is_left_as_it_was() {
    let look = Look::Man(Facing::Right, Pose::Stand);
    let whole = drawn_on(look, &|_, _| false);
    let cut = drawn_on(look, &|x, y| y >= 6 || x == 8);
    for (y, row) in cut.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let want = if y >= 6 || x == 8 {
                '.'
            } else {
                whole[y].chars().nth(x).unwrap()
            };
            assert_eq!(ch, want, "{x} {y}");
        }
    }
}
