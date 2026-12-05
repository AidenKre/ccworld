//! Tests of the generator: the same seed gives the same run, tame runs hold only steps the
//! oracle follows, wild runs reach every kind of step, and simplifying lowers numbers.
use super::*;

const P: Profile = Profile {
    steps: 30,
    wait: 4_000,
    huge: 2_048,
};

#[test]
fn a_seed_gives_the_same_run_every_time() {
    assert_eq!(generate(7, P), generate(7, P));
    assert_ne!(generate(7, P), generate(8, P));
}

#[test]
fn runs_stay_within_the_profile() {
    for seed in 0..300 {
        let steps = generate(seed, P);
        assert!(
            (5..=32).contains(&steps.len()),
            "seed {seed}: {}",
            steps.len()
        );
        for s in &steps {
            if let Step::Wait(ms) = s {
                assert!((200..15_000).contains(ms), "{ms}");
            }
        }
    }
}

#[test]
fn tame_runs_hold_only_steps_the_oracle_follows() {
    let tame: Vec<u64> = (0..300).filter(|s| is_tame(*s)).collect();
    assert!(tame.len() > 40 && tame.len() < 120, "{}", tame.len());
    for seed in tame {
        for s in generate(seed, P) {
            let ok = match s {
                Step::Start { slot, name } => slot < 3 && name < 3,
                Step::Hook { slot, ev } => {
                    slot < 3 && !matches!(ev, Ev::End | Ev::Junk(_) | Ev::SubStart | Ev::SubStop)
                }
                Step::Press(key) => matches!(key, Key::Tab | Key::Up | Key::Left),
                Step::Wait(_) | Step::Focus(_) => true,
                Step::Resize(c, r) => (136..200).contains(&c) && (40..70).contains(&r),
                _ => false,
            };
            assert!(ok, "seed {seed}: {s:?}");
        }
    }
}

#[test]
fn wild_runs_reach_every_kind_of_step() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..400 {
        for s in generate(seed, P) {
            let name = format!("{s:?}");
            seen.insert(name.split(['(', ' ']).next().unwrap_or("").to_string());
            if let Step::Hook {
                ev: Ev::Junk(_), ..
            } = s
            {
                seen.insert("Junk".to_string());
            }
            if let Step::Transcript {
                line: Line::Huge(_),
                ..
            } = s
            {
                seen.insert("Huge".to_string());
            }
        }
    }
    for want in [
        "Start",
        "Hook",
        "File",
        "Transcript",
        "Gone",
        "Tear",
        "Wait",
        "Jump",
        "Press",
        "Focus",
        "Resize",
        "Hooks",
        "Dir",
        "Junk",
        "Huge",
    ] {
        assert!(seen.contains(want), "never drew {want}: {seen:?}");
    }
}

#[test]
fn simplifying_lowers_numbers_and_slots() {
    assert_eq!(
        simplify(&Step::Wait(4_000)),
        [Step::Wait(200), Step::Wait(2_000)]
    );
    assert_eq!(simplify(&Step::Wait(200)), []);
    assert_eq!(simplify(&Step::Jump(-9)), [Step::Jump(-4), Step::Jump(-1)]);
    assert_eq!(simplify(&Step::Jump(1)), [Step::Jump(0)]);
    assert_eq!(simplify(&Step::Jump(0)), []);
    assert_eq!(
        simplify(&Step::Resize(10, 5))[0],
        Step::Resize(SIZE.0, SIZE.1)
    );
    assert_eq!(simplify(&Step::Resize(SIZE.0, SIZE.1)), []);
    let t = Step::Transcript {
        slot: 6,
        line: Line::Huge(100),
    };
    assert_eq!(
        simplify(&t),
        [
            Step::Transcript {
                slot: 6,
                line: Line::Huge(50)
            },
            Step::Transcript {
                slot: 3,
                line: Line::Huge(100)
            },
        ]
    );
    assert_eq!(
        simplify(&Step::Start { slot: 1, name: 5 }),
        [
            Step::Start { slot: 1, name: 0 },
            Step::Start { slot: 0, name: 5 }
        ]
    );
    assert_eq!(simplify(&Step::Focus(true)), []);
}

#[test]
fn only_the_steps_that_can_send_a_notice_may_notify() {
    let hook = |ev| Step::Hook { slot: 0, ev };
    for ev in [
        Ev::Permission,
        Ev::Question,
        Ev::Plan,
        Ev::Fail,
        Ev::Stop,
        Ev::IdleNote,
    ] {
        assert!(may_notify(&hook(ev)), "{ev:?}");
    }
    for ev in [
        Ev::Start,
        Ev::Prompt,
        Ev::Resolve,
        Ev::SubStart,
        Ev::SubStop,
        Ev::Compact,
        Ev::End,
        Ev::Junk(1),
    ] {
        assert!(!may_notify(&hook(ev)), "{ev:?}");
    }
    let line = |line| Step::Transcript { slot: 0, line };
    assert!(may_notify(&line(Line::Error)));
    assert!(may_notify(&line(Line::Limit)));
    assert!(!may_notify(&line(Line::Tool)));
    assert!(!may_notify(&Step::Wait(1_000)));
    assert!(!may_notify(&Step::Press(Key::Enter)));
}

#[test]
fn every_run_ends_with_a_long_wait_and_a_wild_one_starts_a_session_first() {
    let mut wild = 0;
    for seed in 0..200 {
        let steps = generate(seed, P);
        assert!(
            matches!(steps.last(), Some(Step::Wait(ms)) if *ms >= FINAL_WAIT),
            "seed {seed}"
        );
        if !is_tame(seed) {
            wild += 1;
            let first = steps.iter().find(|s| slot_of(s).is_some());
            assert!(
                matches!(first, Some(Step::Start { .. })),
                "seed {seed}: {first:?}"
            );
        }
    }
    assert!(wild > 100, "{wild}");
}

#[test]
fn a_wild_run_opens_with_a_stretch_of_waiting_and_resizes_past_the_picture() {
    let (mut waited, mut wild, mut wide) = (0, 0, false);
    for seed in (0..400).filter(|s| !is_tame(*s)) {
        let steps = generate(seed, P);
        wild += 1;
        let rest = &steps[..steps.len() - 1];
        waited += usize::from(
            rest.iter()
                .any(|s| matches!(s, Step::Wait(ms) if *ms >= FINAL_WAIT)),
        );
        wide |= steps
            .iter()
            .any(|s| matches!(s, Step::Resize(c, _) if *c > SIZE.0));
    }
    // A run with fewer than three steps has no opening.
    assert!(waited * 10 > wild * 8, "{waited} of {wild}");
    assert!(wide);
}
