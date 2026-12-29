//! What the rules judged over a thread's runs, and the entry that carries out one run on a
//! fresh world and records it.
//!
//! Must not know: how steps are drawn or shrunk, or what the rules mean.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use ccworld_term::Caps;

use super::super::cover::Cover;
use super::super::steps::{Fault, Step};
use super::Case;
use crate::rules::Tally;

/// What the rules judged over some runs, and the reasons the oracle gave up in them, with the
/// number of runs each ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Judged {
    /// Ticks judged by each rule.
    pub(crate) tally: Tally,
    /// Of the judged ticks, those with no ship under way, which were judged in full.
    pub(crate) at_rest: u64,
    /// Runs in which the oracle gave up, by reason.
    pub(crate) lost: BTreeMap<&'static str, u64>,
    /// What the runs reached.
    pub(crate) cover: Cover,
}

impl Judged {
    /// These runs and `more` together.
    pub(crate) fn plus(mut self, more: Judged) -> Judged {
        self.tally = self.tally.plus(more.tally);
        self.cover = self.cover.plus(more.cover);
        self.at_rest += more.at_rest;
        for (why, n) in more.lost {
            *self.lost.entry(why).or_insert(0) += n;
        }
        self
    }
}

thread_local! {
    /// What the rules judged in the runs this thread made since [`take_judged`].
    static JUDGED: RefCell<Judged> = RefCell::default();
}

/// Adds a run's tally, and the reason its oracle gave up if it did, to this thread's.
fn add_tally((tally, at_rest): (Tally, u64), lost: Option<&'static str>, cover: Cover) {
    let mut run = Judged {
        tally,
        at_rest,
        lost: BTreeMap::new(),
        cover,
    };
    if let Some(why) = lost {
        run.lost.insert(why, 1);
    }
    add_judged(run);
}

/// Adds what some runs judged to this thread's.
pub(crate) fn add_judged(run: Judged) {
    JUDGED.with(|j| {
        let before = j.take();
        *j.borrow_mut() = before.plus(run);
    });
}

thread_local! {
    /// Why the oracle of this thread's last run gave up, if it did.
    static LOST: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// Why the oracle of this thread's last run gave up, if it did.
pub(crate) fn last_lost() -> Option<&'static str> {
    LOST.with(std::cell::Cell::get)
}

/// What the rules judged in this thread's runs since the last call. A shrunk failure's
/// replays count too.
pub(crate) fn take_judged() -> Judged {
    JUDGED.with(RefCell::take)
}

/// Carries out `steps` on a fresh world; the first rule broken, panic or failure is the answer,
/// as one line starting `rule N:`, `panic:` or `tick:`. A run that quits stops there.
pub(crate) fn run_case(steps: &[Step]) -> Option<String> {
    LOST.with(|l| l.set(None));
    let scaled = steps.contains(&Step::Fault(Fault::TextScale));
    let caps = Caps { text_scale: scaled };
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let mut case = Case::with_caps(caps);
        let verdict = case.carry_out(steps);
        LOST.with(|l| l.set(case.oracle.lost_because()));
        add_tally(
            (case.watch.tally(), case.at_rest),
            case.oracle.lost_because(),
            std::mem::take(&mut case.cover),
        );
        verdict
    }));
    match outcome {
        Ok(Ok(())) => None,
        Ok(Err(line)) => Some(line),
        Err(payload) => {
            let said = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("not a string");
            Some(format!("panic: {said}"))
        }
    }
}
