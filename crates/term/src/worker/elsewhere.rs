//! What a switch answers when there is no way to the window: in a terminal that cannot switch at
//! all, where the session runs (docs/decisions/0212).
//!
//! Must not know: the socket protocol.

use crate::host::{NO_SWITCHING, runs_on};
use crate::locate::ProcessInfo;

/// `why` there is no route to `pid`'s window, or where `pid` runs when the reason is that this
/// terminal cannot switch.
pub(super) fn elsewhere(why: String, procs: &dyn ProcessInfo, pid: u32) -> String {
    if why != NO_SWITCHING {
        return why;
    }
    runs_on(procs.tty(pid).as_deref(), pid)
}
