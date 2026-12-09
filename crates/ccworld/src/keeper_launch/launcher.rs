//! Opening the keeper away from the caller's thread, because opening waits for the terminal.
//!
//! Must not know: how the answer is shown, or which terminal this is.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use ccworld_term::{TabProgram, TabRequest};

use super::{Answer, Keeper};
use crate::claude::settings_gen::Profile;
use crate::paths::Paths;

#[cfg(test)]
mod tests;

/// [`OpenTab`](super::OpenTab) as a plain function, which a thread can take with it.
pub type TabFn = fn(&TabRequest, &mut dyn FnMut() -> Result<TabProgram, String>) -> Answer;

/// [`FocusTab`](super::FocusTab) as a plain function, which a thread can take with it.
pub type FocusFn = fn(&TabRequest) -> Answer;

/// [`Keeper`] owning everything it needs.
#[derive(Clone, Debug)]
pub struct Launcher {
    /// ccworld's directories.
    pub paths: Paths,
    /// The process environment.
    pub env: BTreeMap<String, String>,
    /// The user id this process runs as.
    pub uid: u32,
    /// Whether `/proc` answers process questions.
    pub proc_exists: bool,
    /// The running ccworld.
    pub exe: PathBuf,
    /// Focuses or opens the tab.
    pub open_tab: TabFn,
    /// Focuses the tab of a keeper that runs outside ccworld.
    pub focus_tab: FocusFn,
    /// When a profile command was last started, shared by every press this launcher answers.
    pub command_start: Arc<Mutex<Option<u64>>>,
}

impl Launcher {
    /// Runs [`Keeper::open_or_focus`] on a thread of its own and returns at once. The answer
    /// arrives on the channel, which closes without one if the attempt panics.
    pub fn start(&self, profile: &Profile, now_ms: u64) -> Receiver<Answer> {
        let (send, answer) = channel();
        let (own, profile) = (self.clone(), profile.clone());
        thread::spawn(move || {
            let keeper = Keeper {
                paths: &own.paths,
                env: &own.env,
                uid: own.uid,
                proc_exists: own.proc_exists,
                exe: &own.exe,
                open_tab: &own.open_tab,
                focus_tab: &own.focus_tab,
                command_start: &own.command_start,
            };
            // Nobody listening means ccworld is quitting.
            send.send(keeper.open_or_focus(&profile, now_ms)).ok();
        });
        answer
    }
}
