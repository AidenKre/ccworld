//! Tests of the steps that reshape the files around a session: how they simplify, which slot
//! they name, and which strays may show.

use super::*;

#[test]
fn simplifying_the_file_steps_shortens_their_payloads() {
    let ev = |shape| Step::Events { slot: 2, shape };
    assert_eq!(
        simplify(&ev(EvShape::Line(4_096))),
        [
            ev(EvShape::Line(0)),
            ev(EvShape::Line(2_048)),
            Step::Events {
                slot: 1,
                shape: EvShape::Line(4_096)
            }
        ]
    );
    assert_eq!(simplify(&ev(EvShape::Line(1)))[0], ev(EvShape::Line(0)));
    assert_eq!(simplify(&ev(EvShape::Rotate))[0], ev(EvShape::Delete));
    let bytes = simplify(&ev(EvShape::Bytes(vec![1, 200, 3])));
    assert_eq!(bytes[0], ev(EvShape::Bytes(vec![])));
    assert!(bytes.contains(&ev(EvShape::Bytes(vec![1, b'a', 3]))));
    let snap = |text: &str| Step::Snapshot {
        slot: 0,
        text: text.to_string(),
    };
    let texts = simplify(&snap("ab\u{e9}"));
    assert_eq!(texts[0], snap(""));
    assert!(texts.contains(&snap("aba")));
    let long = simplify(&snap(&"x".repeat(5_000)));
    assert_eq!(long.len(), 3);
    assert_eq!(long[0], snap(""));
    assert_eq!(
        simplify(&Step::Age { slot: 0, secs: 9 }),
        [
            Step::Age { slot: 0, secs: 0 },
            Step::Age { slot: 0, secs: 4 }
        ]
    );
    assert_eq!(simplify(&Step::Age { slot: 0, secs: 0 }), []);
    assert_eq!(
        simplify(&Step::Stray {
            n: 3,
            shape: Stray::Dir
        }),
        [Step::Stray {
            n: 0,
            shape: Stray::Dir
        }]
    );
    assert_eq!(simplify(&Step::Zone(5)), [Step::Zone(0)]);
    assert_eq!(simplify(&Step::Zone(0)), []);
}

#[test]
fn a_hostile_seed_simplifies_to_its_own_shape_first() {
    let hook = |seed| Step::Hook {
        slot: 0,
        ev: Ev::Hostile(seed),
    };
    let shapes = crate::payload::HOSTILE_SHAPES;
    assert_eq!(simplify(&hook(shapes * 3 + 4)), [hook(4), hook(0)]);
    assert_eq!(simplify(&hook(4)), [hook(0)]);
    assert_eq!(simplify(&hook(0)), []);
}

#[test]
fn file_steps_name_their_slot_and_a_model_line_simplifies_to_the_first() {
    let age = Step::Age { slot: 5, secs: 1 };
    assert_eq!(slot_of(&age), Some(5));
    assert_eq!(
        slot_of(&Step::Snapshot {
            slot: 2,
            text: String::new()
        }),
        Some(2)
    );
    assert_eq!(
        slot_of(&Step::Stray {
            n: 1,
            shape: Stray::Key
        }),
        None
    );
    assert_eq!(slot_of(&Step::Zone(1)), None);
    let model = |m| Step::Transcript {
        slot: 0,
        line: Line::Model(m),
    };
    assert_eq!(simplify(&model(3)), [model(0)]);
    assert!(!may_notify(&model(3)));
}

#[test]
fn only_the_strays_that_may_be_valid_may_show() {
    let shown: Vec<Stray> = Stray::ALL.into_iter().filter(|s| s.may_show()).collect();
    assert_eq!(
        shown,
        [
            Stray::Exact,
            Stray::Link,
            Stray::Twin,
            Stray::Early10,
            Stray::Early11
        ]
    );
}
