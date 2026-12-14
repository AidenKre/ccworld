//! What a focus check can tell from kitty's `ls` and the environments already kept, without
//! asking when each process started (record 0153), and the `ls` answers of one check.
//!
//! Must not know: the app's types.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use super::{State, left};
use crate::locate::{KittyEnv, window_for};
use crate::ls::{OsWindow, Window};
use crate::rc::Remote;

/// The `ls` of each kitty instance one focus check asks, each asked once.
pub(super) struct Lists {
    /// The check's deadline.
    end: Option<Instant>,
    /// By socket path; `None` where the call failed.
    answers: HashMap<PathBuf, Option<Vec<OsWindow>>>,
}

impl Lists {
    /// No answers yet; every call ends by `end`.
    pub(super) fn new(end: Option<Instant>) -> Lists {
        Lists {
            end,
            answers: HashMap::new(),
        }
    }

    /// The windows of `remote`'s instance, or `None` if it did not say.
    pub(super) fn of(&mut self, remote: &Remote) -> Option<&[OsWindow]> {
        self.answers
            .entry(remote.path().to_path_buf())
            .or_insert_with(|| remote.ls(left(self.end)).ok())
            .as_deref()
    }
}

/// Whether `pid`'s window has focus, if `windows` lists `pid` in the window `env` names, or
/// in any window when it names none. A process that has since taken over the pid and is
/// listed there gets the same answer, so it need not be told apart. `None` otherwise: `env`
/// may then be another process's.
fn listed_focus(pid: u32, env: &KittyEnv, windows: &[OsWindow]) -> Option<bool> {
    let holds = |w: &Window| {
        env.window_id.is_none_or(|id| w.id == id)
            && (w.pid == Some(pid) || w.foreground_pids.contains(&pid))
    };
    let mut all = windows.iter().flat_map(|os| &os.tabs);
    let listed = all.any(|tab| tab.windows.iter().any(holds));
    listed.then(|| window_for(pid, env, windows, None).is_some_and(|w| w.focused))
}

impl State {
    /// `listed_focus` of `pid` by its kept environment, asking that environment's instance;
    /// `None` also without one, without a route to it or without its answer.
    pub(super) fn listed(&self, pid: u32, lists: &mut Lists) -> Option<bool> {
        let (remote, env) = self.route(&self.envs.get(&pid)?.1).ok()?;
        listed_focus(pid, &env, lists.of(&remote)?)
    }
}
