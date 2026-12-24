//! Opening the keeper from the harbour: the action Enter runs on the selected lighthouse (the
//! `L` key only selects it), and the status line its answer becomes. The attempt runs elsewhere
//! and its answer is taken by a later tick, so no frame waits for the terminal.
//!
//! Must not know: how the keeper is launched, or which terminal this is.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use ccworld_term::{Outcome, Reason};

use super::App;
use crate::claude::settings_gen::Profile;
use crate::debug::{self, Level, field};
use crate::keeper_launch::Answer;

/// Starts an attempt to open the keeper with a profile at a time in milliseconds, and returns
/// at once with where its answer will arrive.
pub type StartKeeper = Box<dyn FnMut(&Profile, u64) -> Receiver<Answer>>;

/// The status line for an attempt's answer.
pub fn keeper_line(answer: &Answer) -> String {
    match answer {
        Ok(Outcome::Opened) => "keeper opened".to_owned(),
        Ok(Outcome::Focused) => "keeper focused".to_owned(),
        Err(why) => format!("keeper not opened: {why}"),
    }
}

/// What an app that was given no way to open the keeper does: it answers that it cannot.
pub(super) fn unavailable() -> StartKeeper {
    Box::new(|_, _| {
        let (send, answer) = channel();
        // The receiver is still here, so this cannot fail.
        send.send(Err(Reason::Unsupported)).ok();
        answer
    })
}

impl App {
    /// This app opening the keeper through `start`.
    #[must_use]
    pub fn with_keeper(mut self, start: StartKeeper) -> App {
        self.keeper_start = start;
        self
    }

    /// Starts opening the keeper as the settings file now says, and rings the lamp. While an
    /// attempt is under way another press starts nothing.
    pub(super) fn open_keeper(&mut self, now_ms: u64) {
        if self.keeper_wait.is_some() {
            return;
        }
        // The keeper's safety is in that file, so an edit counts at once.
        self.take_prefs_change();
        // What the file asks of the keeper is unknown, so none is opened on a guess.
        if self.prefs_file.problem().is_some() {
            let line = "keeper not opened: settings.json cannot be read".to_owned();
            self.keeper_said = Some(line.clone());
            self.raise(line, now_ms);
            return;
        }
        self.composer.press_lighthouse(self.anim_ms);
        self.keeper_wait = Some((self.keeper_start)(&self.prefs.keeper, now_ms));
    }

    /// Shows the answer to the attempt under way once it has arrived.
    pub(crate) fn poll_keeper(&mut self, now_ms: u64) {
        let Some(waiting) = &self.keeper_wait else {
            return;
        };
        let line = match waiting.try_recv() {
            Ok(answer) => keeper_line(&answer),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                debug::log(Level::Warn, "keeper", "answer", || {
                    vec![field("outcome", "lost")]
                });
                "keeper not opened: the attempt failed".to_owned()
            }
        };
        self.keeper_wait = None;
        self.keeper_said = Some(line.clone());
        self.raise(line, now_ms);
    }

    /// Waits for an attempt under way to end, so that nothing of it is left running.
    pub fn finish_keeper(&mut self) {
        if let Some(waiting) = self.keeper_wait.take() {
            // An attempt that failed without an answer has ended too.
            waiting.recv().ok();
        }
    }
}
