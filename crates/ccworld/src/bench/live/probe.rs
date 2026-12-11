//! The liveness probes of a live run: every synthetic pid is alive, and the system is asked
//! all the same, for what asking costs and as the app asks it on this machine.
//!
//! Must not know: what the run measures.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::micros;
use crate::app::sources::{Ask, Probe};
use crate::procs::{ask_starts, probe_starts};

/// The step a blocking call looks for its child's end in. A child asked aside is counted in
/// whole steps too, so the CPU figure does not fall for a reason that saves nothing.
const STEP: Duration = Duration::from_millis(5);

/// Where asking starts a `ps`, the time it took is added to `children_us`: its CPU time is
/// not the process's, and cannot be more than that time.
///
/// The answer to every probe is that each pid started in second `start_s`. The first is the
/// probe that is waited for; the second, where there is no `/proc`, the one asked aside.
pub(super) fn probes(
    proc_exists: bool,
    ps: Option<PathBuf>,
    start_s: u64,
    children_us: Arc<AtomicU64>,
) -> (Probe, Option<Ask>) {
    let all =
        move |pids: &[u32]| -> BTreeMap<u32, u64> { pids.iter().map(|&p| (p, start_s)).collect() };
    let aside = (!proc_exists).then(|| -> Ask {
        let (ps, children_us) = (ps.clone(), Arc::clone(&children_us));
        Box::new(move |pids, now_s| {
            let mut asking = ask_starts(pids, now_s, ps.as_deref());
            let (found, spent_us) = (all(pids), Arc::clone(&children_us));
            Box::new(move || {
                asking.answer()?;
                let steps = asking.ran().as_micros().div_ceil(STEP.as_micros());
                let counted = STEP * u32::try_from(steps).unwrap_or(u32::MAX);
                spent_us.fetch_add(micros(counted), Ordering::Relaxed);
                Some(Some(found.clone()))
            })
        })
    });
    let waited: Probe = Box::new(move |pids, now_s| {
        let from = Instant::now();
        drop(probe_starts(pids, now_s, proc_exists, ps.as_deref()));
        if !proc_exists {
            children_us.fetch_add(micros(from.elapsed()), Ordering::Relaxed);
        }
        Some(all(pids))
    });
    (waited, aside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{TempDir, answered};

    #[test]
    fn a_probe_asked_aside_answers_for_every_pid_and_counts_the_ps_it_ran() {
        let dir = TempDir::new("bench-probe");
        let ps = dir.script("ps", "sleep 0.02");
        let children = Arc::new(AtomicU64::new(0));
        let (_, aside) = probes(false, Some(ps), 7, Arc::clone(&children));
        let mut pending = aside.unwrap()(&[3, 4], 100);
        let answer = answered(&mut pending);
        assert_eq!(answer, Some(BTreeMap::from([(3, 7), (4, 7)])));
        let counted = children.load(Ordering::Relaxed);
        assert!(counted >= 20_000, "the ps ran 20 ms: {counted}");
        assert_eq!(counted % 5_000, 0, "whole steps: {counted}");
    }

    #[test]
    fn where_proc_answers_nothing_is_asked_aside_or_counted() {
        let children = Arc::new(AtomicU64::new(0));
        let (mut waited, aside) = probes(true, None, 7, Arc::clone(&children));
        assert!(aside.is_none());
        assert_eq!(waited(&[3], 100), Some(BTreeMap::from([(3, 7)])));
        assert_eq!(children.load(Ordering::Relaxed), 0);
    }
}
