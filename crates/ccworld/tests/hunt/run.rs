//! The loop of a hunt: which seeds run, on how many threads, for how many cases or how long,
//! when to wait for other builds, and how a failure is shrunk and written.
//!
//! Must not know: what a step does or what the rules say; it is given a function from a seed to
//! the failure it finds.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::case::{Judged, rule_of, run_case, take_judged};
use super::shrink::{MAX_REPLAYS, shrink};
use super::steps::{Profile, Step, generate, simplify};

/// What a hunt is told, by `HUNT_*` variables (`make hunt` sets them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    /// The seed of the first case; case `n` uses `seed + n`.
    pub(crate) seed: u64,
    /// Stop after this many cases.
    pub(crate) cases: Option<u64>,
    /// Stop after this many seconds.
    pub(crate) secs: Option<u64>,
    /// Cases run at once.
    pub(crate) threads: usize,
    /// How long to wait before asking again whether other builds are running.
    pub(crate) pause: Duration,
}

impl Options {
    /// The options `get` (an environment) asks for, or `None` when it names neither a number of
    /// cases (`HUNT_CASES`) nor a time (`HUNT_SECS`): the long run is then not wanted.
    /// `HUNT_SEED` defaults to 1 and `HUNT_THREADS` to 2.
    pub(crate) fn from_env(get: &dyn Fn(&str) -> Option<String>) -> Option<Options> {
        let number = |k: &str| get(k).and_then(|v| v.trim().parse::<u64>().ok());
        let (cases, secs) = (number("HUNT_CASES"), number("HUNT_SECS"));
        if cases.is_none() && secs.is_none() {
            return None;
        }
        let threads = number("HUNT_THREADS").unwrap_or(2).clamp(1, 16);
        Some(Options {
            seed: number("HUNT_SEED").unwrap_or(1),
            cases,
            secs,
            threads: usize::try_from(threads).unwrap_or(2),
            pause: PAUSE,
        })
    }
}

/// A failing run, shrunk.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    /// The seed that drew the run.
    pub(crate) seed: u64,
    /// The failure the shrunk run ends with.
    pub(crate) line: String,
    /// The shortest steps that still break the same rule.
    pub(crate) steps: Vec<Step>,
}

impl Found {
    /// `seed=N rule=R steps=K`, the failure, and the numbered steps.
    pub(crate) fn describe(&self) -> String {
        let mut out = format!(
            "seed={} rule={} steps={}\n  {}\n",
            self.seed,
            rule_of(&self.line),
            self.steps.len(),
            self.line
        );
        for (i, step) in self.steps.iter().enumerate() {
            out.extend(format!("  {}. {step:?}\n", i + 1).chars());
        }
        out
    }
}

/// What a hunt did.
#[derive(Debug)]
pub(crate) struct Report {
    /// Cases run.
    pub(crate) cases: u64,
    /// Failures, one per distinct shrunk repro.
    pub(crate) failures: Vec<Found>,
    /// What the rules judged over all the cases.
    pub(crate) judged: Judged,
}

impl Report {
    /// The summary line and every failure, for a person to read.
    pub(crate) fn lines(&self) -> String {
        let mut out = format!(
            "hunt: cases={} failures={}\n",
            self.cases,
            self.failures.len()
        );
        for f in &self.failures {
            out.push_str(&f.describe());
        }
        if self.judged.tally.ticks > 0 {
            out.push_str(&self.judged.tally.line());
            out.push('\n');
        }
        for (why, n) in &self.judged.lost {
            out.extend(format!("oracle lost in {n} runs: {why}\n").chars());
        }
        out
    }
}

/// Runs the run `seed` draws on the real app and, if it fails, shrinks it.
pub(crate) fn check_seed(seed: u64, profile: Profile) -> Option<Found> {
    check_with(seed, profile, &run_case)
}

/// [`check_seed`] with `run` in place of the app: it says the failure a list of steps ends in.
pub(crate) fn check_with(
    seed: u64,
    profile: Profile,
    run: &dyn Fn(&[Step]) -> Option<String>,
) -> Option<Found> {
    let steps = generate(seed, profile);
    let line = run(&steps)?;
    let rule = rule_of(&line).to_string();
    let same = |list: &[Step]| run(list).is_some_and(|l| rule_of(&l) == rule);
    let steps = shrink(steps, simplify, same, MAX_REPLAYS);
    let line = run(&steps).unwrap_or(line);
    Some(Found { seed, line, steps })
}

/// Runs cases `opts.seed`, `opts.seed + 1`, ... on `opts.threads` threads until `opts.cases`
/// have run or `opts.secs` have passed, calling `check` for each. Before each case it waits,
/// a few seconds at a time, while `busy` says other work should come first.
pub(crate) fn hunt(
    opts: &Options,
    check: &(dyn Fn(u64) -> Option<Found> + Sync),
    busy: &(dyn Fn() -> bool + Sync),
) -> Report {
    let started = Instant::now();
    let next = AtomicU64::new(0);
    let done = AtomicU64::new(0);
    let found: Mutex<Vec<Found>> = Mutex::new(Vec::new());
    let judged = Mutex::new(Judged::default());
    let late = || {
        opts.secs
            .is_some_and(|s| started.elapsed() >= Duration::from_secs(s))
    };
    let over = |n: u64| opts.cases.is_some_and(|c| n >= c) || late();
    std::thread::scope(|scope| {
        for _ in 0..opts.threads.max(1) {
            scope.spawn(|| {
                loop {
                    // The time limit holds while waiting for a compiler too.
                    while busy() && !late() {
                        std::thread::sleep(opts.pause);
                    }
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if over(n) {
                        break;
                    }
                    let failure = check(opts.seed.wrapping_add(n));
                    let ran = take_judged();
                    let mut sum = judged
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    *sum = std::mem::take(&mut *sum).plus(ran);
                    drop(sum);
                    done.fetch_add(1, Ordering::Relaxed);
                    if let Some(f) = failure {
                        let mut all = found
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if !all.iter().any(|g| g.steps == f.steps && g.line == f.line) {
                            all.push(f);
                        }
                    }
                }
            });
        }
    });
    let mut failures = found
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    failures.sort_by_key(|f| f.seed);
    Report {
        cases: done.load(Ordering::Relaxed),
        failures,
        judged: judged
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    }
}

/// How long a long run waits between looks at whether other builds are running.
const PAUSE: Duration = Duration::from_secs(5);

/// For callers that never wait.
pub(crate) fn no_pause() -> bool {
    false
}

/// Whether a compiler is running that is not ours, so a build in another worktree comes first:
/// `ps` lists `pid ppid command` per line. Only compiler processes count, since an idle `cargo`
/// waiting on a test (ours, or another hunt's) is not building anything.
pub(crate) fn compilers_running(ps: &str) -> bool {
    ps.lines().any(|line| {
        let command = line.split_whitespace().nth(2).unwrap_or("");
        let name = command.rsplit('/').next().unwrap_or("");
        matches!(name, "rustc" | "rustdoc" | "clippy-driver")
    })
}

/// [`compilers_running`] over the processes of this machine now; false when `ps` cannot run.
pub(crate) fn others_are_building() -> bool {
    let listing = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,comm="])
        .output();
    listing.is_ok_and(|o| compilers_running(&String::from_utf8_lossy(&o.stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;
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
        }
    }

    fn found(seed: u64, line: &str, n: usize) -> Found {
        Found {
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
                pause: PAUSE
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
        let report = hunt(&opts(Some(17), None, 3), &check, &no_pause);
        assert_eq!(report.cases, 17);
        let mut seeds = seen.into_inner().unwrap();
        seeds.sort_unstable();
        assert_eq!(seeds, (100..117).collect::<Vec<u64>>());
    }

    #[test]
    fn a_time_limit_of_zero_runs_nothing() {
        let check = |_| panic!("no case should run");
        let report = hunt(&opts(None, Some(0), 2), &check, &no_pause);
        assert_eq!(report.cases, 0);
    }

    #[test]
    fn failures_are_kept_once_each_and_in_seed_order() {
        let check = |seed: u64| match seed % 3 {
            0 => Some(found(seed, "rule 7: a", 1)),
            1 => Some(found(seed, "rule 2: b", 2)),
            _ => None,
        };
        let report = hunt(&opts(Some(9), None, 2), &check, &no_pause);
        assert_eq!(report.cases, 9);
        let seeds: Vec<u64> = report.failures.iter().map(|f| f.seed).collect();
        // Seeds 100..109: the first of each distinct repro is kept.
        assert_eq!(seeds, [100, 102]);
    }

    #[test]
    fn the_time_limit_holds_while_waiting_for_a_compiler() {
        let started = Instant::now();
        let check = |_| panic!("no case should run while waiting");
        let report = hunt(&opts(None, Some(1), 2), &check, &|| {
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
        let report = hunt(&opts(Some(4), None, 2), &check, &no_pause);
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
        let report = hunt(&opts(Some(1), None, 1), &check, &busy);
        assert_eq!(report.cases, 1);
        assert_eq!(asks.load(Ordering::Relaxed), 4);
    }

    #[test]
    fn only_a_compiler_that_is_running_makes_the_hunt_wait() {
        let idle =
            "  1     0 /sbin/launchd\n 40    39 /opt/x/bin/cargo\n 41    40 /tmp/x/hunt-abc\n";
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
            let found = check_with(seed, profile, &fake).unwrap();
            assert_eq!(rule_of(&found.line), rule_of(&first), "seed {seed}");
            assert!(found.steps.len() < steps.len(), "seed {seed}");
            let need = if rule_of(&first) == "rule 4" { 2 } else { 1 };
            assert_eq!(found.steps.len(), need, "{:?}", found.steps);
            shrunk += 1;
        }
        assert!(shrunk > 100, "{shrunk}");
        assert!(
            check_with(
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
}
