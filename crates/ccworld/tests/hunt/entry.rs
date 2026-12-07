//! Tells the rules when a step made a session enter an attention state, so that rule 5 can
//! tell a new event from a repeat.
//!
//! Must not know: the app, files or how steps are drawn.

use super::oracle::Oracle;
use super::steps::{Step, may_notify, slot_of};
use crate::rules::{State, Watch};

/// Gives `step` to the oracle and tells the watch when the step made a session enter a
/// state that sends a notice (Blocked or Error, R50), so that a notice for it is a new event
/// (rule 5). A step that leaves the session's known state as it was, such as a second
/// permission request while blocked, is no entry, and neither is a finished turn or a limit.
pub(crate) fn note_step(oracle: &mut Oracle, watch: &mut Watch, step: &Step) {
    let slot = slot_of(step);
    let before = slot.and_then(|s| oracle.state_of(s));
    oracle.step(step);
    if !may_notify(step) {
        return;
    }
    let after = slot.and_then(|s| oracle.state_of(s));
    let attention = after.is_some_and(State::is_event);
    // With the oracle lost the state is unknown, so the step counts by its kind: that errs
    // towards allowing a notice, which can hide a repeat but never reports one that is not.
    // An event for a session that is not there waits in the app's queue, and may send a notice
    // when the session comes.
    let queued = slot.is_some() && before.is_none() && after.is_none();
    if oracle.lost_because().is_some() || queued || (attention && after != before) {
        watch.enter();
    }
}
