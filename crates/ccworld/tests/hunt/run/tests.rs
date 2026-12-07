//! Tests of the hunt loop: options, dedupe by failure class, shrink caps, waiting.

use super::*;
use crate::steps::generate;
use std::sync::atomic::AtomicUsize;

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |k| {
        pairs
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| (*v).to_string())
    }
}

fn opts(cases: Option<u64>, secs: Option<u64>, threads: usize) -> Options {
    Options {
        seed: 100,
        cases,
        secs,
        threads,
        pause: Duration::from_millis(1),
        stop_first: false,
        shrink: true,
        shrink_secs: 60,
    }
}

/// A reduce that leaves the failure as found.
fn keep(f: Found, _limit: Duration) -> Found {
    f
}

fn found(seed: u64, line: &str, n: usize) -> Found {
    Found {
        lost: None,
        seed,
        line: line.to_string(),
        steps: vec![Step::Wait(200); n],
    }
}

#[test]
fn without_cases_or_seconds_there_is_no_long_run() {
    assert_eq!(Options::from_env(&env(&[])), None);
    assert_eq!(Options::from_env(&env(&[("HUNT_SEED", "5")])), None);
}

#[test]
fn the_environment_sets_the_options_and_the_defaults_are_two_threads() {
    assert_eq!(
        Options::from_env(&env(&[("HUNT_SECS", "600")])),
        Some(Options {
            seed: 1,
            pause: PAUSE,
            ..opts(None, Some(600), 2)
        })
    );
    let all = env(&[
        ("HUNT_CASES", "50"),
        ("HUNT_SECS", " 9 "),
        ("HUNT_SEED", "77"),
        ("HUNT_THREADS", "4"),
    ]);
    assert_eq!(
        Options::from_env(&all),
        Some(Options {
            seed: 77,
            cases: Some(50),
            secs: Some(9),
            threads: 4,
            pause: PAUSE,
            stop_first: false,
            shrink: true,
            shrink_secs: 60,
        })
    );
    let silly = env(&[("HUNT_CASES", "1"), ("HUNT_THREADS", "0")]);
    assert_eq!(Options::from_env(&silly).map(|o| o.threads), Some(1));
    let many = env(&[("HUNT_CASES", "1"), ("HUNT_THREADS", "500")]);
    assert_eq!(Options::from_env(&many).map(|o| o.threads), Some(16));
    let bad = env(&[("HUNT_CASES", "lots")]);
    assert_eq!(Options::from_env(&bad), None);
}

#[test]
fn a_failure_is_one_line_and_a_numbered_repro() {
    let f = found(9, "rule 3: top bar counts None", 2);
    assert_eq!(
        f.describe(),
        "seed=9 rule=rule 3 steps=2\n  rule 3: top bar counts None\n  1. Wait(200)\n  2. Wait(200)\n"
    );
    let report = Report {
        cases: 5,
        failures: vec![f],
        judged: Judged::default(),
        more: BTreeMap::new(),
        first: None,
    };
    assert!(
        report
            .lines()
            .starts_with("hunt: cases=5 failures=1\nseed=9 ")
    );
}

#[test]
fn it_runs_exactly_the_cases_asked_for_with_consecutive_seeds() {
    let seen = Mutex::new(Vec::new());
    let check = |seed| {
        seen.lock().unwrap().push(seed);
        None
    };
    let report = hunt(&opts(Some(17), None, 3), &check, &keep, &no_pause);
    assert_eq!(report.cases, 17);
    let mut seeds = seen.into_inner().unwrap();
    seeds.sort_unstable();
    assert_eq!(seeds, (100..117).collect::<Vec<u64>>());
}

#[test]
fn a_time_limit_of_zero_runs_nothing() {
    let check = |_| panic!("no case should run");
    let report = hunt(&opts(None, Some(0), 2), &check, &keep, &no_pause);
    assert_eq!(report.cases, 0);
}

#[test]
fn failures_are_kept_once_each_and_in_seed_order() {
    let check = |seed: u64| match seed % 3 {
        0 => Some(found(seed, "rule 7: a", 1)),
        1 => Some(found(seed, "rule 2: b", 2)),
        _ => None,
    };
    // Force the bad interleaving: seed 105 (same repro as 102) is shrunk and recorded before
    // 102 finishes its shrink, and 103 (same as 100) only starts once 100 holds its rank.
    // 102's shrink waits until seed 106 starts: the other thread only gets to 106 after it
    // has recorded 105.
    let reduced = Mutex::new(Vec::<u64>::new());
    let checked = Mutex::new(Vec::<u64>::new());
    let wait_for = |list: &Mutex<Vec<u64>>, seed: u64| {
        let start = Instant::now();
        while !list.lock().unwrap().contains(&seed) {
            assert!(start.elapsed() < Duration::from_secs(10), "stuck on {seed}");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let gated_check = |seed: u64| {
        checked.lock().unwrap().push(seed);
        if seed >= 103 {
            wait_for(&reduced, 100);
            wait_for(&reduced, 102);
        }
        check(seed)
    };
    let gated_reduce = |f: Found, _limit: Duration| {
        reduced.lock().unwrap().push(f.seed);
        if f.seed == 102 {
            wait_for(&checked, 106);
        }
        f
    };
    let report = hunt(
        &opts(Some(9), None, 2),
        &gated_check,
        &gated_reduce,
        &no_pause,
    );
    assert_eq!(report.cases, 9);
    let seeds: Vec<u64> = report.failures.iter().map(|f| f.seed).collect();
    // Seeds 100..109: each distinct repro is kept once, under its lowest shrunk seed.
    assert_eq!(seeds, vec![100, 102]);
}

#[test]
fn the_time_limit_holds_while_waiting_for_a_compiler() {
    let started = Instant::now();
    let check = |_| panic!("no case should run while waiting");
    let report = hunt(&opts(None, Some(1), 2), &check, &keep, &|| {
        started.elapsed().as_secs() < 3
    });
    assert_eq!(report.cases, 0);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn what_the_cases_judged_is_summed_and_reported() {
    let check = |_| {
        let mut judged = Judged::default();
        judged.tally.ticks = 10;
        judged.tally.fleet = 5;
        judged.lost.insert("because", 1);
        super::super::case::add_judged(judged);
        None
    };
    let report = hunt(&opts(Some(4), None, 2), &check, &keep, &no_pause);
    assert_eq!(report.judged.tally.ticks, 40);
    assert_eq!(report.judged.lost.get("because"), Some(&4));
    let said = report.lines();
    assert!(said.contains("of 40 ticks"), "{said}");
    assert!(said.contains("oracle lost in 4 runs: because\n"), "{said}");
}

#[test]
fn it_waits_while_told_to_and_then_goes_on() {
    let asks = AtomicUsize::new(0);
    let busy = || asks.fetch_add(1, Ordering::Relaxed) < 2;
    let check = |_| None;
    let report = hunt(&opts(Some(1), None, 1), &check, &keep, &busy);
    assert_eq!(report.cases, 1);
    assert_eq!(asks.load(Ordering::Relaxed), 4);
}

#[test]
fn only_a_compiler_that_is_running_makes_the_hunt_wait() {
    let idle = "  1     0 /sbin/launchd\n 40    39 /opt/x/bin/cargo\n 41    40 /tmp/x/hunt-abc\n";
    assert!(!compilers_running(idle));
    for name in [
        "/opt/x/toolchains/t/bin/rustc",
        "rustdoc",
        "/a/clippy-driver",
    ] {
        let ps = format!("{idle} 77    40 {name}\n");
        assert!(compilers_running(&ps), "{name}");
    }
    assert!(!compilers_running(""));
    assert!(!compilers_running(" 5 1 /bin/rustcish\n"));
}

#[test]
fn a_failure_is_shrunk_to_the_steps_that_cause_it_and_keeps_its_rule() {
    let profile = Profile {
        steps: 30,
        wait: 4_000,
        huge: 8,
    };
    // A stand-in app that breaks rule 4 when a session is hooked after a jump back, and
    // rule 5 whenever a key is pressed.
    let fake = |steps: &[Step]| {
        let jump = steps
            .iter()
            .position(|s| matches!(s, Step::Jump(j) if *j < 0));
        let hooked =
            jump.is_some_and(|j| steps[j..].iter().any(|s| matches!(s, Step::Hook { .. })));
        if hooked {
            Some("rule 4: text overdrawn".to_string())
        } else if steps.iter().any(|s| matches!(s, Step::Press(_))) {
            Some("rule 5: again".to_string())
        } else {
            None
        }
    };
    let mut shrunk = 0;
    for seed in 0..400 {
        let steps = generate(seed, profile);
        let Some(first) = fake(&steps) else { continue };
        let found = find_with(seed, profile, &fake).unwrap();
        let found = reduce_with(found, &fake, Duration::from_secs(60));
        assert_eq!(rule_of(&found.line), rule_of(&first), "seed {seed}");
        assert!(found.steps.len() < steps.len(), "seed {seed}");
        let need = if rule_of(&first) == "rule 4" { 2 } else { 1 };
        assert_eq!(found.steps.len(), need, "{:?}", found.steps);
        shrunk += 1;
    }
    assert!(shrunk > 100, "{shrunk}");
    assert!(
        find_with(
            0,
            Profile {
                steps: 4,
                wait: 400,
                huge: 8,
            },
            &|_| None
        )
        .is_none()
    );
}

#[test]
fn the_switches_come_from_the_environment() {
    let on = env(&[
        ("HUNT_CASES", "1"),
        ("HUNT_STOP_FIRST", "1"),
        ("HUNT_SHRINK", "0"),
        ("HUNT_SHRINK_SECS", "7"),
    ]);
    let got = Options::from_env(&on).unwrap();
    assert!(got.stop_first && !got.shrink);
    assert_eq!(got.shrink_secs, 7);
    for off in ["", "0", "false"] {
        let got = Options::from_env(&env(&[
            ("HUNT_CASES", "1"),
            ("HUNT_STOP_FIRST", off),
            ("HUNT_SHRINK", "1"),
        ]))
        .unwrap();
        assert!(!got.stop_first && got.shrink, "{off:?}");
    }
}

#[test]
fn a_failure_class_is_the_rule_and_the_first_four_words() {
    assert_eq!(class_of("rule 4: a b c d e f"), "rule 4: a b c d");
    assert_eq!(class_of("rule 4:  a   b"), "rule 4: a b");
    assert_eq!(class_of("panic: boom"), "panic: boom");
    assert_eq!(class_of("odd"), "odd: ");
}

#[test]
fn stop_first_ends_the_run_and_says_how_long_it_took() {
    let check = |seed: u64| (seed == 103).then(|| found(seed, "rule 3: x", 1));
    let stop = Options {
        stop_first: true,
        ..opts(Some(50), None, 1)
    };
    let report = hunt(&stop, &check, &keep, &no_pause);
    assert_eq!(report.cases, 4);
    assert_eq!(report.failures.len(), 1);
    let (cases, secs) = report.first.unwrap();
    assert_eq!(cases, 4);
    assert!(secs < 5.0, "{secs}");
    assert!(
        report.lines().contains("first failure after 4 cases, "),
        "{}",
        report.lines()
    );
    let all = hunt(&opts(Some(50), None, 1), &check, &keep, &no_pause);
    assert_eq!(all.cases, 50);
    assert_eq!(all.first.map(|f| f.0), Some(4));
}

#[test]
fn the_lowest_seeds_of_a_class_are_reported_whichever_check_ends_first() {
    // One class, each seed its own repro; 100's check ends only once 101 and 102 are shrunk.
    let check = |seed: u64| {
        Some(found(
            seed,
            "rule 7: a",
            usize::try_from(seed - 99).unwrap(),
        ))
    };
    let reduced = Mutex::new(Vec::<u64>::new());
    let wait_for = |seed: u64| {
        let start = Instant::now();
        while !reduced.lock().unwrap().contains(&seed) {
            assert!(start.elapsed() < Duration::from_secs(10), "stuck on {seed}");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let gated_check = |seed: u64| {
        if seed == 100 {
            wait_for(101);
            wait_for(102);
        }
        check(seed)
    };
    let gated_reduce = |f: Found, _limit: Duration| {
        reduced.lock().unwrap().push(f.seed);
        f
    };
    let report = hunt(
        &opts(Some(5), None, 2),
        &gated_check,
        &gated_reduce,
        &no_pause,
    );
    let seeds: Vec<u64> = report.failures.iter().map(|f| f.seed).collect();
    assert_eq!(seeds, vec![100, 101]);
    assert_eq!(report.more.values().copied().collect::<Vec<_>>(), vec![3]);
}

#[test]
fn only_two_failures_of_a_class_are_shrunk_and_the_rest_counted() {
    let check = |seed: u64| {
        let class = if seed.is_multiple_of(2) {
            "rule 4"
        } else {
            "rule 5"
        };
        Some(found(
            seed,
            &format!("{class}: text overdrawn at row {seed}"),
            3,
        ))
    };
    let shrinks = AtomicUsize::new(0);
    let reduce = |mut f: Found, limit: Duration| {
        assert_eq!(limit, Duration::from_secs(60));
        shrinks.fetch_add(1, Ordering::Relaxed);
        f.steps.truncate(1);
        f
    };
    let report = hunt(&opts(Some(20), None, 1), &check, &reduce, &no_pause);
    // Ten failures of each of two classes: two each are shrunk, eight each counted.
    assert_eq!(shrinks.load(Ordering::Relaxed), 4);
    assert_eq!(report.failures.len(), 4);
    assert!(report.failures.iter().all(|f| f.steps.len() == 1));
    assert_eq!(report.more.len(), 2);
    assert!(report.more.values().all(|&n| n == 8), "{:?}", report.more);
    let said = report.lines();
    assert!(
        said.contains("rule 4: text overdrawn at row: +8 more seeds\n"),
        "{said}"
    );
}

#[test]
fn a_run_told_not_to_shrink_prints_failures_as_drawn() {
    let check = |seed: u64| (seed == 101).then(|| found(seed, "rule 3: x", 5));
    let reduce = |_: Found, _: Duration| -> Found { panic!("no shrink wanted") };
    let no = Options {
        shrink: false,
        ..opts(Some(3), None, 1)
    };
    let report = hunt(&no, &check, &reduce, &no_pause);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].steps.len(), 5);
}

#[test]
fn a_shrink_stays_in_its_class_and_stops_at_its_time_limit() {
    // Without the press the failure is another rule-4 fault, which must not count.
    let fake = |steps: &[Step]| {
        let press = steps.iter().any(|s| matches!(s, Step::Press(_)));
        let wait = steps.iter().any(|s| matches!(s, Step::Wait(_)));
        match (press, wait) {
            (true, true) => Some("rule 4: text overdrawn at row 3".to_string()),
            (false, true) => Some("rule 4: another fault entirely here".to_string()),
            _ => None,
        }
    };
    let start = Found {
        lost: None,
        seed: 1,
        line: "rule 4: text overdrawn at row 3".to_string(),
        steps: vec![
            Step::Wait(1),
            Step::Wait(2),
            Step::Press(ccworld_term::Key::Tab),
            Step::Wait(3),
        ],
    };
    let got = reduce_with(start.clone(), &fake, Duration::from_secs(60));
    assert_eq!(got.steps.len(), 2, "{:?}", got.steps);
    assert!(got.steps.iter().any(|s| matches!(s, Step::Press(_))));
    assert_eq!(got.line, "rule 4: text overdrawn at row 3");
    let late = reduce_with(start.clone(), &fake, Duration::ZERO);
    assert_eq!(late.steps, start.steps);
}

#[test]
fn a_replay_names_the_seed_and_prints_the_shrunk_steps_and_ten_lines_of_message() {
    let profile = Profile {
        steps: 30,
        wait: 4_000,
        huge: 8,
    };
    let long = (1..=15)
        .map(|i| format!("row {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let fake = |steps: &[Step]| {
        steps
            .iter()
            .any(|s| matches!(s, Step::Wait(_)))
            .then(|| format!("rule 4: text overdrawn here\n{long}"))
    };
    let said = replay_with(5, profile, &fake, Duration::from_secs(60));
    assert!(
        said.starts_with("replay: seed=5 rule=rule 4 steps=1\n"),
        "{said}"
    );
    assert!(said.contains("  1. Wait(200)\n"), "{said}");
    assert!(said.contains("row 9") && !said.contains("row 10"), "{said}");
    assert_eq!(
        replay_with(5, profile, &|_| None, Duration::ZERO),
        "replay: seed=5 breaks no rule\n"
    );
}

#[test]
fn the_replay_seed_comes_from_the_environment() {
    assert_eq!(replay_seed(&env(&[("HUNT_REPLAY", " 42 ")])), Some(42));
    assert_eq!(replay_seed(&env(&[("HUNT_REPLAY", "x")])), None);
    assert_eq!(replay_seed(&env(&[])), None);
}
