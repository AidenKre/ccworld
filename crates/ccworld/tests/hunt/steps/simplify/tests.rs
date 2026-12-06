//! Tests of the simplifiers: sizes keep their parity, waits merge, slots close up, and a
//! string or bytes payload shrinks to the part that matters.

use super::super::{Ev, Fault, FileKind, Line, SIZE, Step};
use super::*;
use crate::shrink::shrink;

fn size_of(step: &Step) -> (u16, u16) {
    match step {
        Step::Resize(c, r) => (*c, *r),
        _ => (0, 0),
    }
}

#[test]
fn a_size_shrinks_to_the_boundary_and_keeps_its_parity() {
    // Fails while the window is at least 7 columns wider than the boundary, by an odd margin.
    let fails = |l: &[Step]| {
        l.iter().any(|s| {
            let (c, r) = size_of(s);
            c >= SIZE.0 + 7 && (c - SIZE.0) % 2 == 1 && r == 60
        })
    };
    let out = shrink(
        vec![Step::Resize(199, 60)],
        simplify,
        rewrites,
        fails,
        1_000,
    );
    assert_eq!(out, [Step::Resize(SIZE.0 + 7, 60)]);
}

#[test]
fn a_size_that_fails_anywhere_goes_to_the_boundary() {
    let out = shrink(
        vec![Step::Resize(77, 9)],
        simplify,
        rewrites,
        |l| !l.is_empty(),
        100,
    );
    assert_eq!(out, [Step::Resize(SIZE.0, SIZE.1)]);
}

#[test]
fn sizes_move_toward_the_boundary_from_either_side_by_an_even_step() {
    let (c, r) = (SIZE.0 + 9, SIZE.1 - 6);
    let sizes = simplify(&Step::Resize(c, r));
    assert_eq!(sizes[0], Step::Resize(SIZE.0, SIZE.1));
    assert!(sizes.len() > 3, "{sizes:?}");
    for s in &sizes[1..] {
        let (nc, nr) = size_of(s);
        assert!(nc.abs_diff(SIZE.0) <= c.abs_diff(SIZE.0), "{s:?}");
        assert!(nr.abs_diff(SIZE.1) <= r.abs_diff(SIZE.1), "{s:?}");
        assert_ne!((nc, nr), (c, r));
        assert_eq!(nc.abs_diff(SIZE.0) % 2, c.abs_diff(SIZE.0) % 2, "{s:?}");
        assert_eq!(nr.abs_diff(SIZE.1) % 2, r.abs_diff(SIZE.1) % 2, "{s:?}");
    }
    assert!(sizes.contains(&Step::Resize(SIZE.0 + 9, SIZE.1 - 4)));
    assert!(sizes.contains(&Step::Resize(SIZE.0 + 7, SIZE.1 - 6)));
    assert_eq!(
        simplify(&Step::Resize(SIZE.0 + 1, SIZE.1)),
        [Step::Resize(SIZE.0, SIZE.1)]
    );
}

#[test]
fn adjacent_waits_merge_when_the_failure_does_not_need_them_apart() {
    let steps = vec![
        Step::Wait(1_000),
        Step::Wait(2_000),
        Step::Focus(true),
        Step::Wait(500),
        Step::Wait(700),
        Step::Wait(800),
    ];
    let out = shrink(
        steps,
        |_| vec![],
        rewrites,
        |l| l.contains(&Step::Focus(true)),
        1_000,
    );
    assert_eq!(out, [Step::Focus(true)]);
    let out = shrink(
        vec![Step::Wait(1_000), Step::Wait(2_000), Step::Wait(5)],
        |_| vec![],
        rewrites,
        |l| l.iter().any(|s| matches!(s, Step::Wait(n) if *n >= 3_000)),
        1_000,
    );
    assert_eq!(out, [Step::Wait(3_005)]);
}

#[test]
fn merging_waits_never_overflows() {
    let list = rewrites(&[Step::Wait(u32::MAX), Step::Wait(5), Step::Wait(5)]);
    assert_eq!(list[0], [Step::Wait(u32::MAX)]);
}

#[test]
fn slots_close_up_to_the_smallest_free_ones() {
    let steps = vec![
        Step::Start { slot: 9, name: 0 },
        Step::Start { slot: 30, name: 0 },
        Step::Tear { slot: 9 },
    ];
    let out = rewrites(&steps);
    assert_eq!(
        out,
        [vec![
            Step::Start { slot: 0, name: 0 },
            Step::Start { slot: 1, name: 0 },
            Step::Tear { slot: 0 },
        ]]
    );
    assert_eq!(rewrites(&out[0]), Vec::<Vec<Step>>::new());
}

#[test]
fn a_seed_goes_to_zero_and_a_plain_step_has_nothing_to_go_to() {
    let hook = |seed| Step::Hook {
        slot: 0,
        ev: Ev::Junk(seed),
    };
    assert_eq!(simplify(&hook(77)), [hook(0)]);
    assert_eq!(simplify(&hook(0)), []);
    let file = |seed| Step::File {
        slot: 0,
        kind: FileKind::Torn(seed),
    };
    assert_eq!(simplify(&file(5)), [file(0)]);
    let line = |seed| Step::Transcript {
        slot: 0,
        line: Line::Garbage(seed),
    };
    assert_eq!(simplify(&line(5)), [line(0)]);
}

#[test]
fn a_string_shrinks_to_the_one_char_that_matters() {
    let out = shrink(
        vec!["港口 harbour 🚢 x ⚓ line".to_owned()],
        |s: &String| simpler_text(s),
        |_| vec![],
        |l| l.iter().any(|s| s.contains('x')),
        10_000,
    );
    assert_eq!(out, ["x"]);
}

#[test]
fn non_ascii_text_becomes_ascii_when_only_its_length_matters() {
    let out = shrink(
        vec!["港口🚢".to_owned()],
        |s: &String| simpler_text(s),
        |_| vec![],
        |l| l.iter().any(|s| s.chars().count() >= 3),
        10_000,
    );
    assert_eq!(out, ["aaa"]);
    assert_eq!(simpler_text(""), Vec::<String>::new());
    assert!(simpler_text("ab").iter().all(|s| s != "ab"));
}

#[test]
fn bytes_shrink_to_the_one_byte_that_matters() {
    let out = shrink(
        vec![vec![0x80, 1, 2, 0xff, 7, 9, 0xc3]],
        |b: &Vec<u8>| simpler_bytes(b),
        |_| vec![],
        |l| l.iter().any(|b| b.contains(&7)),
        10_000,
    );
    assert_eq!(out, [vec![7]]);
    let out = shrink(
        vec![vec![0x80, 0xff, 0xc3]],
        |b: &Vec<u8>| simpler_bytes(b),
        |_| vec![],
        |l| l.iter().any(|b| b.len() == 3),
        10_000,
    );
    assert_eq!(out, [vec![b'a'; 3]]);
    assert_eq!(simpler_bytes(&[]), Vec::<Vec<u8>>::new());
}

#[test]
fn a_bytes_step_shrinks_to_the_byte_that_matters_and_a_plain_cut() {
    let step = Step::Bytes {
        bytes: b"\x1b[1;5A jjq\xff".to_vec(),
        cut: 99,
    };
    let out = shrink(
        vec![step],
        simplify,
        rewrites,
        |l| {
            l.iter()
                .any(|s| matches!(s, Step::Bytes { bytes, .. } if bytes.contains(&b'q')))
        },
        10_000,
    );
    assert_eq!(
        out,
        [Step::Bytes {
            bytes: b"q".to_vec(),
            cut: 0
        }]
    );
}

#[test]
fn a_long_bytes_step_is_only_halved() {
    let step = Step::Bytes {
        bytes: vec![b'j'; 2_000],
        cut: 0,
    };
    let lens: Vec<usize> = simplify(&step)
        .iter()
        .map(|s| match s {
            Step::Bytes { bytes, .. } => bytes.len(),
            _ => usize::MAX,
        })
        .collect();
    assert_eq!(lens, [0, 1_000, 1_000]);
}

#[test]
fn a_storm_shrinks_to_the_one_size_that_matters_at_the_boundary() {
    let storm = Step::Storm(vec![(200, 50), (137, 60), (160, 41), (10, 5)]);
    let out = shrink(
        vec![storm],
        simplify,
        rewrites,
        |l| {
            l.iter().any(|s| match s {
                Step::Storm(v) => v.iter().any(|&(c, r)| c > SIZE.0 && r == 60),
                _ => false,
            })
        },
        10_000,
    );
    assert_eq!(out, [Step::Storm(vec![(SIZE.0 + 1, 60)])]);
}

#[test]
fn remote_words_and_a_click_shrink() {
    let step = Step::Fault(Fault::Remote("no kitty socket".to_owned()));
    let out = shrink(
        vec![step],
        simplify,
        rewrites,
        |l| {
            l.iter()
                .any(|s| matches!(s, Step::Fault(Fault::Remote(w)) if w.contains('k')))
        },
        10_000,
    );
    assert_eq!(out, [Step::Fault(Fault::Remote("k".to_owned()))]);
    assert_eq!(simplify(&Step::FocusSession(3)), [Step::FocusSession(1)]);
    assert_eq!(simplify(&Step::FocusSession(0)), []);
}
