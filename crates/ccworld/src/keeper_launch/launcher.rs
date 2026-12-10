//! Opening the keeper away from the caller's thread, because opening waits for the terminal.
//!
//! Must not know: how the answer is shown, or which terminal this is.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use ccworld_term::{Outcome, Reason, TabProgram, TabRequest};

use super::{Answer, Keeper};
use crate::claude::settings_gen::Profile;
use crate::debug::{self, Level, field};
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
        log_attempt(&profile);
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
            let answer = keeper.open_or_focus(&profile, now_ms);
            log_answer(&answer);
            // Nobody listening means ccworld is quitting.
            send.send(answer).ok();
        });
        answer
    }
}

/// The name of why an attempt did not open the keeper. The reason's own words are not written:
/// they can quote what a terminal or a file said.
fn reason_name(reason: &Reason) -> &'static str {
    match reason {
        Reason::Unsupported => "unsupported",
        Reason::RemoteOff(_) => "remote_off",
        Reason::Elsewhere => "elsewhere",
        Reason::Unrecorded => "unrecorded",
        Reason::Unmarked(_) => "unmarked",
        Reason::Failed(_) => "failed",
        Reason::Refused(_) => "refused",
    }
}

/// Writes that an attempt to open the keeper begins, with the name of the folder it opens in.
fn log_attempt(profile: &Profile) {
    debug::log(Level::Info, "keeper", "open", || {
        let folder = profile.directory.file_name().unwrap_or_default();
        vec![
            field("folder", folder.to_string_lossy().into_owned()),
            field("safe", profile.safety),
        ]
    });
}

/// Writes what an attempt came to: opened or focused at info, a reason at warn.
fn log_answer(answer: &Answer) {
    let (level, outcome) = match answer {
        Ok(Outcome::Opened) => (Level::Info, "opened"),
        Ok(Outcome::Focused) => (Level::Info, "focused"),
        Err(_) => (Level::Warn, "not_opened"),
    };
    debug::log(level, "keeper", "answer", || {
        let mut fields = vec![field("outcome", outcome)];
        if let Err(reason) = answer {
            fields.push(field("reason", reason_name(reason)));
        }
        fields
    });
}
