//! Tests of the generator: the same seed gives the same run, tame runs hold only steps the
//! oracle follows, wild runs reach every kind of step, and simplifying lowers numbers.
use super::*;
use ccworld::world::rng::Rng;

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
        let (steps, motif) = drawn(seed, P);
        // A motif is played whole, and none is longer than thirty steps.
        let most = if motif.is_some() { 63 } else { 33 };
        assert!(
            (5..=most).contains(&steps.len()),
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
                Step::Wait(_) | Step::Focus(_) | Step::Fault(Fault::TextScale) => true,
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
            if let Step::Hook {
                ev: Ev::Hostile(_), ..
            } = s
            {
                seen.insert("Hostile".to_string());
            }
            if let Step::Transcript {
                line: Line::Model(_),
                ..
            } = s
            {
                seen.insert("Model".to_string());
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
        "Bytes",
        "Storm",
        "Fault",
        "FocusSession",
        "Junk",
        "Huge",
        "Stray",
        "Events",
        "Age",
        "Snapshot",
        "Zone",
        "Hostile",
        "Model",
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

/// A config with every kind on at the base weights.
fn flat() -> swarm::Config {
    let mut cfg = swarm::Config::draw(&mut Rng::new(0));
    cfg.on = [true; r#gen::KINDS];
    cfg.scale = [0; r#gen::KINDS];
    cfg
}

#[test]
fn the_first_step_is_a_start_and_every_step_is_recorded() {
    let mut ctx = r#gen::Ctx::new(3);
    let mut g = r#gen::Generator::new(Rng::new(5), P);
    let first = g.next(&ctx);
    assert!(matches!(first, Step::Start { .. }), "{first:?}");
    ctx.record(&first);
    for _ in 0..500 {
        let step = g.next(&ctx);
        ctx.record(&step);
    }
    let played: u32 = ctx.tried.iter().flatten().sum();
    assert_eq!(played, 501);
    assert!(ctx.started.iter().any(|s| *s));
}

#[test]
fn a_swarm_leaves_a_kind_off_in_most_cases_and_start_and_wait_never() {
    let mut off = 0;
    for seed in 0..300 {
        let cfg = swarm::Config::draw(&mut Rng::new(seed));
        off += usize::from(cfg.kinds_off() > 0);
        assert!(cfg.on[r#gen::Kind::Start as usize] && cfg.on[r#gen::Kind::Wait as usize]);
    }
    assert!(off * 100 >= 300 * 40, "{off} of 300");
}

#[test]
fn a_kind_that_is_off_is_never_drawn() {
    let mut cfg = flat();
    cfg.on[r#gen::Kind::Hook as usize] = false;
    let mut g = r#gen::Generator::new(Rng::new(9), P);
    g.set_config(cfg);
    let mut ctx = r#gen::Ctx::new(3);
    ctx.record(&Step::Start { slot: 0, name: 0 });
    for _ in 0..400 {
        let step = g.next(&ctx);
        assert_ne!(r#gen::Kind::of(&step), r#gen::Kind::Hook, "{step:?}");
        ctx.record(&step);
    }
}

#[test]
fn a_kind_not_yet_tried_in_the_situation_is_drawn_about_twice_as_often() {
    let mut g = r#gen::Generator::new(Rng::new(3), P);
    g.set_config(flat());
    let mut ctx = r#gen::Ctx::new(3);
    ctx.record(&Step::Start { slot: 0, name: 0 });
    ctx.tried[1] = [1; r#gen::KINDS];
    ctx.tried[1][r#gen::Kind::Press as usize] = 0;
    let hits = (0..4000)
        .filter(|_| matches!(g.next(&ctx), Step::Press(_)))
        .count();
    // A press weighs 13 of 115; untried it weighs 26 of 128: about 810 of 4000 against 450.
    assert!((700..950).contains(&hits), "{hits}");
}

#[test]
fn boundary_values_make_up_a_third_of_the_size_and_wait_draws() {
    let waits = corpus::wait_edges();
    let (mut draws, mut edges) = (0, 0);
    for seed in 0..300 {
        let mut g = r#gen::Generator::new(Rng::new(seed), P);
        let mut ctx = r#gen::Ctx::new(3);
        ctx.record(&Step::Start { slot: 0, name: 0 });
        for _ in 0..40 {
            let step = g.next(&ctx);
            match step {
                Step::Wait(ms) => {
                    draws += 1;
                    edges += usize::from(waits.contains(&ms));
                }
                Step::Resize(c, r) => {
                    draws += 1;
                    edges += usize::from(corpus::SIZE_EDGES.contains(&(c, r)));
                }
                _ => {}
            }
            ctx.record(&step);
        }
    }
    assert!(draws > 1_000, "{draws}");
    assert!(edges * 100 >= draws * 30, "{edges} of {draws}");
}

#[test]
fn every_motif_expands_to_plain_steps_of_its_shape() {
    for m in motif::MOTIFS {
        for seed in 0..50 {
            let steps = m.expand(&mut Rng::new(seed));
            assert!((5..=30).contains(&steps.len()), "{m:?}: {}", steps.len());
            assert!(matches!(steps.first(), Some(Step::Start { .. })), "{m:?}");
            assert!(matches!(steps.last(), Some(Step::Wait(_))), "{m:?}");
        }
        let steps = m.expand(&mut Rng::new(1));
        let at = |f: &dyn Fn(&Step) -> bool| steps.iter().position(f);
        match m {
            motif::Motif::Overlay => {
                let key = |s: &Step| matches!(s, Step::Press(Key::Char('s' | 'r')));
                assert!(at(&key).is_some());
            }
            motif::Motif::WideName => {
                let odd = |s: &Step| matches!(s, Step::Resize(c, _) if (c - SIZE.0) % 2 == 1);
                assert!(at(&odd).is_some());
                let wide = Step::Start {
                    slot: 0,
                    name: corpus::WIDE_NAME,
                };
                assert_eq!(steps[0], wide);
            }
            motif::Motif::Twin => {
                let start = |s: &Step| matches!(s, Step::Start { .. });
                assert_eq!(steps.iter().filter(|s| start(s)).count(), 2);
            }
            motif::Motif::RenameGone => {
                let typed = at(&|s| matches!(s, Step::Press(Key::Char('x'))));
                let gone = at(&|s| matches!(s, Step::Gone { .. }));
                assert!(typed.is_some() && typed < gone);
                assert!(matches!(steps.last(), Some(Step::Wait(ms)) if *ms > FINAL_WAIT));
            }
            motif::Motif::JumpBack => {
                let back = at(&|s| matches!(s, Step::Jump(j) if *j < 0));
                let resolve = at(&|s| {
                    matches!(
                        s,
                        Step::Hook {
                            ev: Ev::Resolve,
                            ..
                        }
                    )
                });
                assert!(back.is_some() && back < resolve);
            }
            motif::Motif::Crowd => {
                let start = |s: &&Step| matches!(s, Step::Start { .. });
                let starts = steps.iter().filter(start).count();
                assert_eq!(starts, 13);
                let gone = |s: &&Step| matches!(s, Step::Gone { .. });
                assert!((2..=3).contains(&steps.iter().filter(gone).count()));
            }
            motif::Motif::Walk => {
                let moved = steps.iter().filter(|s| !matches!(s, Step::Wait(_))).count();
                assert!((7..=10).contains(&moved), "{moved}");
            }
        }
    }
}

#[test]
fn about_one_run_in_seven_plans_a_motif_inside_its_room() {
    let planned = (0..1_000)
        .filter(|s| motif::plan(&mut Rng::new(*s), 20).is_some())
        .count();
    assert!((100..220).contains(&planned), "{planned}");
    assert!(motif::plan(&mut Rng::new(1), 0).is_none());
    let found = (0..1_000).find_map(|s| motif::plan(&mut Rng::new(s), 20));
    assert!(found.is_some_and(|(at, _)| at < 20));
}

#[test]
fn a_motif_in_a_run_is_played_as_plain_steps() {
    let big = Profile {
        steps: 40,
        wait: 4_000,
        huge: 8,
    };
    let crowded = (0..600)
        .filter(|s| {
            let starts = generate(*s, big)
                .iter()
                .filter(|st| matches!(st, Step::Start { .. }))
                .count();
            starts >= 9
        })
        .count();
    assert!(crowded > 0, "no run played the crowd");
}

#[test]
fn the_themes_shape_names_sizes_and_jumps() {
    let mut cfg = flat();
    cfg.names = swarm::Names::Cjk;
    cfg.sizes = swarm::Sizes::Fixed;
    cfg.clock = swarm::Clock::Steady;
    let mut g = r#gen::Generator::new(Rng::new(4), P);
    g.set_config(cfg);
    let mut ctx = r#gen::Ctx::new(8);
    ctx.record(&Step::Start { slot: 0, name: 0 });
    let (mut starts, mut resizes, mut jumps) = (0, 0, 0);
    for _ in 0..2_000 {
        let step = g.next(&ctx);
        match step {
            Step::Start { name, .. } => {
                starts += 1;
                assert!(corpus::CJK_NAMES.contains(&name), "{name}");
            }
            Step::Resize(c, r) => {
                resizes += 1;
                assert_eq!((c, r), SIZE);
            }
            Step::Jump(j) => {
                jumps += 1;
                assert!(j.abs() <= 61, "{j}");
            }
            _ => {}
        }
        ctx.record(&step);
    }
    assert!(starts > 0 && resizes > 0 && jumps > 0);
}
