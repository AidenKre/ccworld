//! The loop of a hunt: which seeds run, on how many threads, for how many cases or how long,
//! when to wait for other builds, and how a failure is shrunk and written.
//!
//! Must not know: what a step does or what the rules say; it is given a function from a seed to
//! the failure it finds.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::case::{Judged, add_judged, class_of, last_lost, rule_of, run_case, take_judged};
use super::cover::{Cover, step_kind};
use super::shrink::shrink;
use super::steps::{Profile, Step, drawn, rewrites, simplify};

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
    /// Stop everything at the first failure found.
    pub(crate) stop_first: bool,
    /// Shrink the failures found (`HUNT_SHRINK=0` prints them as drawn).
    pub(crate) shrink: bool,
    /// The most time one failure's shrink may take, in seconds.
    pub(crate) shrink_secs: u64,
}

impl Options {
    /// The options `get` (an environment) asks for, or `None` when it names neither a number of
    /// cases (`HUNT_CASES`) nor a time (`HUNT_SECS`): the long run is then not wanted.
    /// `HUNT_SEED` defaults to 1 and `HUNT_THREADS` to 2. `HUNT_STOP_FIRST=1` ends the run at the
    /// first failure, `HUNT_SHRINK=0` skips shrinking and `HUNT_SHRINK_SECS` (default 60) caps
    /// the time of each shrink.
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
            stop_first: get("HUNT_STOP_FIRST").is_some_and(|v| truthy(&v)),
            shrink: get("HUNT_SHRINK").is_none_or(|v| truthy(&v)),
            shrink_secs: number("HUNT_SHRINK_SECS").unwrap_or(SHRINK_SECS),
        })
    }
}

/// The default time cap of one shrink, in seconds; a release replay costs about 0.1 s.
const SHRINK_SECS: u64 = 60;

/// Whether a switch's value says yes: anything but empty, `0` and `false`.
fn truthy(value: &str) -> bool {
    !matches!(value.trim(), "" | "0" | "false")
}

/// A failing run, shrunk unless it was not asked to be.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    /// The seed that drew the run.
    pub(crate) seed: u64,
    /// The failure the shrunk run ends with.
    pub(crate) line: String,
    /// The shortest steps that still break the same rule.
    pub(crate) steps: Vec<Step>,
    /// Why the oracle had given up when the run ended, if it had.
    pub(crate) lost: Option<&'static str>,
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
        if let Some(id) = known::label(&self.line, self.lost, &self.steps) {
            out = out.replacen('\n', &format!("\n  known: {id}\n"), 1);
        }
        if let Some(why) = self.lost {
            out.extend(format!("  oracle lost: {why}\n").chars());
        }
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
    /// How many more failures each failure class had than the ones it reports, by class.
    pub(crate) more: BTreeMap<String, u64>,
    /// Cases begun, and seconds, when the first failure was found.
    pub(crate) first: Option<(u64, f64)>,
}

impl Report {
    /// The summary line and every failure, for a person to read.
    pub(crate) fn lines(&self) -> String {
        let mut out = format!(
            "hunt: cases={} failures={}\n",
            self.cases,
            self.failures.len()
        );
        if let Some((cases, secs)) = self.first {
            out.extend(format!("first failure after {cases} cases, {secs:.1} s\n").chars());
        }
        for f in &self.failures {
            out.push_str(&f.describe());
        }
        for (class, n) in &self.more {
            out.extend(format!("{class}: +{n} more seeds\n").chars());
        }
        if self.judged.tally.ticks > 0 {
            out.push_str(&self.judged.tally.line());
            out.push('\n');
        }
        for (why, n) in &self.judged.lost {
            out.extend(format!("oracle lost in {n} runs: {why}\n").chars());
        }
        out.push_str(&self.judged.cover.lines());
        out
    }
}

/// Runs the run `seed` draws on the real app; the failure it ends in, as drawn, if any.
pub(crate) fn find_seed(seed: u64, profile: Profile) -> Option<Found> {
    find_with(seed, profile, &run_case)
}

/// [`find_seed`] with `run` in place of the app: it says the failure a list of steps ends in.
pub(crate) fn find_with(
    seed: u64,
    profile: Profile,
    run: &dyn Fn(&[Step]) -> Option<String>,
) -> Option<Found> {
    let (steps, motif) = drawn(seed, profile);
    let mut cover = Cover::default();
    for step in &steps {
        cover.hit("step", step_kind(step));
    }
    if let Some(m) = motif {
        cover.hit("motif", &format!("{m:?}"));
    }
    add_judged(Judged {
        cover,
        ..Judged::default()
    });
    let line = run(&steps)?;
    let lost = last_lost();
    Some(Found {
        seed,
        line,
        steps,
        lost,
    })
}

/// [`reduce_with`] on the real app.
pub(crate) fn reduce_found(found: Found, limit: Duration) -> Found {
    reduce_with(found, &run_case, limit)
}

/// `found` cut down to the fewest steps that still fail in the same class (the rule and the
/// first words of its message), spending at most `limit`; what the shrink had when the time ran
/// out is kept.
pub(crate) fn reduce_with(
    found: Found,
    run: &dyn Fn(&[Step]) -> Option<String>,
    limit: Duration,
) -> Found {
    let Found {
        seed, line, steps, ..
    } = found;
    let class = class_of(&line);
    let deadline = Instant::now() + limit;
    let same = |list: &[Step]| {
        Instant::now() < deadline && run(list).is_some_and(|l| class_of(&l) == class)
    };
    let steps = shrink(steps, simplify, rewrites, same, usize::MAX);
    let line = run(&steps).unwrap_or(line);
    let lost = last_lost();
    Found {
        seed,
        line,
        steps,
        lost,
    }
}

/// The seed `HUNT_REPLAY` names (`get` is an environment), when it names one.
pub(crate) fn replay_seed(get: &dyn Fn(&str) -> Option<String>) -> Option<u64> {
    get("HUNT_REPLAY").and_then(|v| v.trim().parse().ok())
}

/// What replaying the run `seed` draws says: the shrunk steps of the failure it ends in, at
/// most `limit` spent shrinking, with at most ten lines of the failure's own message; or that
/// it breaks nothing.
pub(crate) fn replay_with(
    seed: u64,
    profile: Profile,
    run: &dyn Fn(&[Step]) -> Option<String>,
    limit: Duration,
) -> String {
    let Some(found) = find_with(seed, profile, run) else {
        return format!("replay: seed={seed} breaks no rule\n");
    };
    let mut found = reduce_with(found, run, limit);
    let message: Vec<&str> = found.line.lines().take(REPLAY_LINES).collect();
    found.line = message.join("\n  ");
    format!("replay: {}", found.describe())
}

/// Whether what [`replay_with`] said is a failure.
pub(crate) fn replay_broke(said: &str) -> bool {
    !said.ends_with(" breaks no rule\n")
}

/// The most lines of a failure's message a replay prints.
const REPLAY_LINES: usize = 10;

/// Runs cases `opts.seed`, `opts.seed + 1`, ... on `opts.threads` threads until `opts.cases`
/// have run or `opts.secs` have passed (or, with `opts.stop_first`, a failure was found),
/// calling `check` for each. Of each failure class the two lowest seeds are handed to `reduce`,
/// with `opts.shrink_secs` to spend, and reported; the rest are only counted. A seed that fails
/// after higher ones were shrunk is shrunk too and displaces them, so the report does not
/// depend on which thread was quicker. Before each case it waits, a few
/// seconds at a time, while `busy` says other work should come first.
pub(crate) fn hunt(
    opts: &Options,
    check: &(dyn Fn(u64) -> Option<Found> + Sync),
    reduce: &(dyn Fn(Found, Duration) -> Found + Sync),
    busy: &(dyn Fn() -> bool + Sync),
) -> Report {
    let started = Instant::now();
    let next = AtomicU64::new(0);
    let done = AtomicU64::new(0);
    let found: Mutex<Vec<Found>> = Mutex::new(Vec::new());
    let judged = Mutex::new(Judged::default());
    let stop = AtomicBool::new(false);
    let first: Mutex<Option<(u64, f64)>> = Mutex::new(None);
    // Per class: failures found, and the lowest seeds so far, which are the ones shrunk.
    let classes: Mutex<BTreeMap<String, (u64, Vec<u64>)>> = Mutex::new(BTreeMap::new());
    let late = || {
        opts.secs
            .is_some_and(|s| started.elapsed() >= Duration::from_secs(s))
    };
    let over =
        |n: u64| opts.cases.is_some_and(|c| n >= c) || late() || stop.load(Ordering::Relaxed);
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
                    let Some(f) = failure else { continue };
                    first
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .get_or_insert((n + 1, started.elapsed().as_secs_f64()));
                    stop.store(opts.stop_first, Ordering::Relaxed);
                    let class = class_of(&f.line);
                    let mut seen = classes
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let (count, lowest) = seen.entry(class).or_default();
                    *count += 1;
                    let shrunk = among_lowest(lowest, f.seed);
                    drop(seen);
                    if !shrunk {
                        continue;
                    }
                    let f = if opts.shrink {
                        reduce(f, Duration::from_secs(opts.shrink_secs))
                    } else {
                        f
                    };
                    found
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(f);
                }
            });
        }
    });
    let classes = classes
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let failures = lowest_of_each(
        found
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        &classes,
    );
    let more = classes
        .into_iter()
        .filter(|(_, (n, _))| *n > MAX_SHRUNK_PER_CLASS)
        .map(|(c, (n, _))| (c, n - MAX_SHRUNK_PER_CLASS))
        .collect();
    Report {
        more,
        first: first
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        cases: done.load(Ordering::Relaxed),
        failures,
        judged: judged
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    }
}

/// How many failures of one class are printed; one mutant makes dozens, and each shrink costs
/// more than the finding.
const MAX_SHRUNK_PER_CLASS: u64 = 2;

/// Puts `seed` into `lowest`, a class's lowest seeds so far (at most `MAX_SHRUNK_PER_CLASS`,
/// in order), and says whether it is one of them. A seed whose check ended late can still
/// take a slot from a higher one, so the slots go by seed, not by which thread was quicker.
fn among_lowest(lowest: &mut Vec<u64>, seed: u64) -> bool {
    let cap = usize::try_from(MAX_SHRUNK_PER_CLASS).unwrap_or(usize::MAX);
    let at = lowest.partition_point(|&s| s < seed);
    if at >= cap {
        return false;
    }
    lowest.insert(at, seed);
    lowest.truncate(cap);
    true
}

/// Of the shrunk failures, those whose seeds are still among their class's lowest, in seed
/// order, each distinct repro once under its lowest seed. Threads finish in any order, so a
/// report then depends only on which seeds failed.
fn lowest_of_each(mut all: Vec<Found>, classes: &BTreeMap<String, (u64, Vec<u64>)>) -> Vec<Found> {
    let kept = |seed: u64| classes.values().any(|(_, lowest)| lowest.contains(&seed));
    all.retain(|f| kept(f.seed));
    all.sort_by_key(|f| f.seed);
    let mut out: Vec<Found> = Vec::new();
    for f in all {
        if !out.iter().any(|g| g.steps == f.steps && g.line == f.line) {
            out.push(f);
        }
    }
    out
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

mod known;

#[cfg(test)]
mod tests;
