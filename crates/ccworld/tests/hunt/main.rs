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
    use super::run::{Options, Report, check_seed, hunt, no_pause};
    use super::steps::Profile;
    use std::time::Duration;

    /// The small profile the smoke run and the unit tests use.
    const SMALL: Profile = Profile {
        steps: 8,
        wait: 600,
        huge: 16,
    };

    /// The least share of ticks, in percent, that rules 2 and 3 (over ticks that draw a fleet)
    /// and rule 6 must judge in the smoke run; it measures about 37% and 41%.
    const FLOOR_PERCENT: u64 = 30;

    /// The fixed seeds of the smoke run; each case costs about 0.2 s, 0.17 s of it the app's first
    /// frame, so 60 on two threads fit in the smoke run's 10 s: runs 0 to 59.
    const SMOKE_CASES: u64 = 60;

    #[test]
    fn sixty_fixed_seeds_break_no_rule() {
        let opts = Options {
            seed: 0,
            cases: Some(SMOKE_CASES),
            secs: None,
            threads: 2,
            pause: Duration::ZERO,
        };
        let report = hunt(&opts, &|seed| check_seed(seed, SMALL), &no_pause);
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

    /// The long run: does nothing unless `HUNT_CASES` or `HUNT_SECS` is set (`make hunt`).
    #[test]
    fn hunt_from_the_environment() {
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
            &|seed| check_seed(seed, full),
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
