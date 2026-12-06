//! A seeded random tester: it draws runs of sessions, files, hooks, keys, resizes and clock
//! jumps from a seed, plays each on the real app in a temp directory, and holds every tick to
//! the eight shared rules (`tests/rules`) and to not panicking. A failing run is shrunk to the
//! shortest list of steps that breaks the same rule and printed as one line plus a numbered
//! repro.
//!
//! `cargo test` runs a small fixed-seed smoke run. `make hunt` runs the long one, niced, on
//! two threads, and waits while other builds are running; see `Options` for its settings.
//!
//! Must not know: how the app works inside, or what the rules mean.

#[cfg(test)]
mod case;
#[cfg(test)]
mod cover;
#[cfg(test)]
mod entry;
#[cfg(test)]
mod oracle;
#[cfg(test)]
mod payload;
#[cfg(test)]
#[path = "../rules/mod.rs"]
mod rules;
#[cfg(test)]
mod run;
#[cfg(test)]
mod shrink;
#[cfg(test)]
mod steps;
#[cfg(test)]
mod term;

#[cfg(test)]
mod smoke {
    use super::run::{Options, Report, find_seed, hunt, no_pause, reduce_found};
    use super::steps::Profile;
    use std::time::Duration;

    /// The small profile the smoke run and the unit tests use.
    const SMALL: Profile = Profile {
        steps: 8,
        wait: 600,
        huge: 16,
    };

    /// The least share of ticks, in percent, that rules 2 and 3 (over ticks that draw a fleet)
    /// and rule 6 must judge in the smoke run; it measures about 86% and 46%.
    const FLOOR_PERCENT: u64 = 36;

    /// The fixed seeds of the smoke run: runs 3549 to 3568. Each case costs about 0.37 s (0.17 s of
    /// it the app's first frame), so 20 on two threads fit the 8 s that keep `make check-task`
    /// under its 90 s limit; 60 took 22 s. Most windows of 20 miss a kind of step, so this one starts
    /// where all twenty-four kinds of step are played.
    const SMOKE_FIRST: u64 = 3549;
    const SMOKE_CASES: u64 = 20;

    #[test]
    fn the_fixed_seeds_play_every_kind_of_step() {
        let kinds: std::collections::BTreeSet<String> = (SMOKE_FIRST..SMOKE_FIRST + SMOKE_CASES)
            .flat_map(|seed| super::steps::generate(seed, SMALL))
            .map(|s| {
                format!("{s:?}")
                    .split([' ', '('])
                    .next()
                    .unwrap_or("")
                    .to_owned()
            })
            .collect();
        let kinds: Vec<String> = kinds.into_iter().collect();
        assert_eq!(
            kinds,
            [
                "Age",
                "Bytes",
                "Clear",
                "Dir",
                "Events",
                "Fault",
                "File",
                "Focus",
                "FocusSession",
                "Gone",
                "Hook",
                "Hooks",
                "Jump",
                "Press",
                "Resize",
                "Restart",
                "Snapshot",
                "Start",
                "Storm",
                "Stray",
                "Tear",
                "Transcript",
                "Wait",
                "Zone"
            ]
        );
    }

    #[test]
    fn twenty_fixed_seeds_break_no_rule() {
        let opts = Options {
            seed: SMOKE_FIRST,
            cases: Some(SMOKE_CASES),
            secs: None,
            threads: 2,
            pause: Duration::ZERO,
            stop_first: false,
            shrink: true,
            shrink_secs: 60,
        };
        let report = hunt(
            &opts,
            &|seed| find_seed(seed, SMALL),
            &reduce_found,
            &no_pause,
        );
        assert_eq!(report.cases, SMOKE_CASES);
        let said = report.lines();
        let mut err = std::io::stderr();
        match std::io::Write::write_all(&mut err, said.as_bytes()) {
            Ok(()) | Err(_) => {}
        }
        assert!(report.failures.is_empty(), "{said}");
        // The rules must keep their reach: a good share of the ticks that draw a fleet are held to
        // the model, and the frame budget is judged on a good share of all ticks.
        let tally = report.judged.tally;
        assert!(tally.judged * 100 >= tally.fleet * FLOOR_PERCENT, "{said}");
        assert!(
            tally.budgeted * 100 >= tally.ticks * FLOOR_PERCENT,
            "{said}"
        );
    }

    /// Writes `said` to stderr, where `--nocapture` shows it.
    fn say(said: &str) {
        let mut err = std::io::stderr();
        match std::io::Write::write_all(&mut err, said.as_bytes()) {
            Ok(()) | Err(_) => {}
        }
    }

    /// Replays the seed `get` gives as `HUNT_REPLAY` on the full profile, with `run` for the
    /// app, and says what it found; `None` when no seed is named.
    fn replay_from(
        get: &dyn Fn(&str) -> Option<String>,
        run: &dyn Fn(&[super::steps::Step]) -> Option<String>,
    ) -> Option<String> {
        let seed = super::run::replay_seed(get)?;
        let full = Profile {
            steps: 40,
            wait: 20_000,
            huge: 3_072,
        };
        let secs = get("HUNT_SHRINK_SECS")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(60);
        Some(super::run::replay_with(
            seed,
            full,
            run,
            Duration::from_secs(secs),
        ))
    }

    /// [`replay_from`] on the real environment and app, printed.
    fn replay_from_env() -> Option<String> {
        let said = replay_from(&|k| std::env::var(k).ok(), &super::case::run_case)?;
        say(&said);
        Some(said)
    }

    #[test]
    fn a_seed_in_the_environment_is_replayed_and_none_is_not() {
        let env = |k: &str| (k == "HUNT_REPLAY").then(|| " 5 ".to_owned());
        let said = replay_from(&env, &|_| None);
        assert_eq!(said.as_deref(), Some("replay: seed=5 breaks no rule\n"));
        let fails = replay_from(&env, &|_| Some("rule 4: blank".to_owned()));
        let fails = fails.unwrap_or_default();
        assert!(
            fails.starts_with("replay: seed=5 rule=rule 4 steps="),
            "{fails}"
        );
        assert!(super::run::replay_broke(&fails));
        assert_eq!(replay_from(&|_| None, &|_| None), None);
    }

    /// `HUNT_REPLAY=<seed>` prints the shrunk repro of one seed.
    #[test]
    fn replay_from_the_environment() {
        replay_from_env();
    }

    /// The long run: does nothing unless `HUNT_CASES` or `HUNT_SECS` is set (`make hunt`).
    #[test]
    fn hunt_from_the_environment() {
        if let Some(said) = replay_from_env() {
            assert!(!super::run::replay_broke(&said), "the replay failed");
            return;
        }
        let Some(opts) = Options::from_env(&|k| std::env::var(k).ok()) else {
            return;
        };
        let full = Profile {
            steps: 40,
            wait: 20_000,
            huge: 3_072,
        };
        let report: Report = hunt(
            &opts,
            &|seed| find_seed(seed, full),
            &reduce_found,
            &super::run::others_are_building,
        );
        let said = report.lines();
        let mut err = std::io::stderr();
        match std::io::Write::write_all(&mut err, said.as_bytes()) {
            Ok(()) | Err(_) => {}
        }
        assert!(
            report.failures.is_empty(),
            "{} failures",
            report.failures.len()
        );
    }
}
