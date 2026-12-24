//! `App`: the application state and what each input does to it: keys, renaming, notification
//! clicks, and the answers to queued window switches and focus checks. The tick and the loop
//! that drive it are `app::run`'s.
//!
//! Must not know: file formats, escape bytes.

mod keeper;
mod logbook;
#[cfg(test)]
mod tests;
mod tokens;
mod trace;
mod watch;

pub use keeper::{StartKeeper, keeper_line};

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use ccworld_term::{Input, Key, Terminal};

use crate::app::marks::Marks;
use crate::app::recorder::Recorder;
use crate::app::sight::Sight;
use crate::clock::{DateFn, Offsets};
use crate::keeper_launch::Answer;
use crate::logbook::Logbook;
use crate::model::fleet::Fleet;
use crate::model::notify::{Notice, Notifier};
use crate::model::types::Transition;
use crate::names_file::NamesFile;
use crate::prefs::{Prefs, PrefsFile};
use crate::tokens::worker::{Feed, Snapshot};
use crate::ui::compose::{Composer, Fit, fit};
use crate::ui::rename::{RenameOutcome, RenameState};
use crate::ui::select::{Dir, Selection};
use crate::ui::settings::{ScreenAction, SettingsScreen};

/// How long a flash message stays on screen, in milliseconds.
pub const FLASH_MS: u64 = 5_000;

/// What `App::new` is built from; everything here is made at the edge of the program.
pub struct AppParts {
    /// The sessions, with the persisted renames already loaded.
    pub fleet: Fleet,
    /// The renames on disk.
    pub names: NamesFile,
    /// Remembers which notices were sent and where a click on each goes.
    pub notifier: Notifier,
    /// When ccworld started, in milliseconds since the epoch.
    pub started_ms: u64,
    /// Runs `date` to learn the UTC offset.
    pub date: Box<DateFn>,
    /// ccworld's own settings file.
    pub prefs: PrefsFile,
    /// The user id that must own the settings directory.
    pub uid: u32,
    /// The home directory, shown as `~` in the settings path; empty for none.
    pub home: String,
}

/// What becomes of a snow frame still owed when a tick falls due (docs/decisions/0166).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LateSnow {
    /// It is dropped: the tick draws the snow itself.
    Drop,
    /// It is drawn first, at its own moment.
    Draw,
}

/// The whole application state. Fields are crate-visible so the tick (`app::run`) and tests can
/// reach them; only `handle` changes them in response to input.
pub struct App {
    /// The sessions.
    pub(crate) fleet: Fleet,
    /// The renames on disk.
    pub(crate) names: NamesFile,
    /// Notice decisions and click targets.
    pub(crate) notifier: Notifier,
    /// Builds frames and knows where each ship was drawn.
    pub(crate) composer: Composer,
    /// The selected ship, or the lighthouse.
    pub(crate) selection: Selection,
    /// The rename editor while one is open; keys go to it instead of the map.
    pub(crate) rename: Option<RenameState>,
    /// Cached UTC offsets.
    pub(crate) offsets: Offsets,
    /// Runs `date` to learn the UTC offset.
    pub(crate) date: Box<DateFn>,
    /// When ccworld started, in milliseconds since the epoch.
    pub(crate) started_ms: u64,
    /// Milliseconds the animation has run: the wall clock's forward steps only.
    pub(crate) anim_ms: u64,
    /// The wall-clock reading `anim_ms` was last advanced to; none before the first tick.
    pub(crate) anim_at_ms: Option<u64>,
    /// The last frame shown, as what a snow frame draws into; kept only while the snow is one
    /// that has such frames and no box (settings screen, token table) is in the frame.
    pub(crate) shown: Option<ccworld_term::Frame>,
    /// The moment of the snow in the last frame drawn, on the animation clock; it never goes back.
    pub(crate) snow_ms: u64,
    /// Set once the person asked to quit.
    pub(crate) quit: bool,
    /// A short message and when it was raised; shown for [`FLASH_MS`].
    pub(crate) flash: Option<(String, u64)>,
    /// Window switches asked for and not yet answered: pid to session id.
    pub(crate) pending_switch: BTreeMap<u32, String>,
    /// Pids reported focused since the last tick took them.
    pub(crate) focused: BTreeSet<u32>,
    /// Notices waiting for a focus answer, each with when it was held.
    pub(crate) held: Vec<(Notice, u64)>,
    /// Notices the terminal refused because it was not reading, oldest first.
    pub(crate) unsent: Vec<Notice>,
    /// When the terminal was last asked which windows have focus.
    pub(crate) last_focus_ask_ms: Option<u64>,
    /// Focus checks a coming answer may belong to, oldest first, each with its pids and when it
    /// was asked: the one in flight and those given up without an answer.
    pub(crate) asked: VecDeque<(Vec<u32>, u64)>,
    /// Pids of focus checks answered since the last tick took them.
    pub(crate) answered: BTreeSet<u32>,
    /// When the renames were last marked seen and saved; `None` until the first tick does it.
    pub(crate) names_saved_ms: Option<u64>,
    /// When the notifier last forgot the keys of ended sessions.
    pub(crate) pruned_ms: u64,
    /// Set once a notification failed to send; later failures are not shown.
    pub(crate) notify_failed: bool,
    /// The settings file.
    pub(crate) prefs_file: PrefsFile,
    /// The settings in force; they differ from the file when a save failed.
    pub(crate) prefs: Prefs,
    /// The user id that must own the settings directory.
    pub(crate) uid: u32,
    /// The home directory shown as `~` on the settings screen.
    pub(crate) home: String,
    /// The settings screen while it is open; keys go to it instead of the map.
    pub(crate) settings: Option<SettingsScreen>,
    /// When the settings file was last checked for a hand edit.
    pub(crate) prefs_checked_ms: u64,
    /// The transitions and focused pids of a poll made for a key ahead of its tick, which the
    /// tick then takes instead of polling again; none when the tick has to poll itself.
    pub(crate) polled: Option<(Vec<Transition>, BTreeSet<u32>)>,
    /// Starts an attempt to open the keeper.
    pub(crate) keeper_start: StartKeeper,
    /// Where the answer to the attempt under way arrives.
    pub(crate) keeper_wait: Option<Receiver<Answer>>,
    /// The line the last answer was raised as; a flash that equals it is the keeper's.
    pub(crate) keeper_said: Option<String>,
    /// Where each frame's timing is recorded for the profiler; `None` while it is off.
    pub(crate) profile: Option<Arc<dyn Recorder>>,
    /// What becomes of a snow frame still owed when a tick falls due.
    pub(crate) late_snow: LateSnow,
    /// Where each job's time is recorded; `None` unless somebody measures.
    pub(crate) marks: Option<Marks>,
    /// The worker that reads transcripts into the token history, if one was started.
    pub(crate) token_feed: Option<Feed>,
    /// The newest totals the worker sent.
    pub(crate) tokens: Option<Snapshot>,
    /// Whether the worker has said since this start that every transcript is up to date.
    pub(crate) tokens_caught_up: bool,
    /// The hour of the clock the fish rack was last given its figures in.
    pub(crate) catch_hour: u64,
    /// The live sessions' labels as last given to the worker.
    pub(crate) token_labels: crate::tokens::Labels,
    /// The live sessions and their transcripts as last given to the worker.
    pub(crate) token_live: Option<crate::tokens::ingest::LiveSessions>,
    /// The usage table while it is open; keys go to it instead of the map.
    pub(crate) usage: Option<tokens::UsageBox>,
    /// The watch while it is open; keys go to it instead of the map.
    pub(crate) watch: Option<watch::WatchBox>,
    /// Whether the picture is out of sight, and so not drawn.
    pub(crate) sight: Sight,
    /// Where each session's changes of state are logged, if anywhere.
    pub(crate) logbook: Option<Logbook>,
}

/// The direction a map key moves the selection: vim keys and arrows.
pub(crate) fn dir_of(key: Key) -> Option<Dir> {
    match key {
        Key::Char('h') | Key::Left => Some(Dir::Left),
        Key::Char('j') | Key::Down => Some(Dir::Down),
        Key::Char('k') | Key::Up => Some(Dir::Up),
        Key::Char('l') | Key::Right => Some(Dir::Right),
        _ => None,
    }
}

impl App {
    /// A fresh app over `parts`: nothing selected, no editor open, no flash.
    pub fn new(parts: AppParts) -> App {
        let mut composer = Composer::new().creeping();
        composer.set_snow(parts.prefs.prefs().snow);
        App {
            fleet: parts.fleet,
            names: parts.names,
            notifier: parts.notifier,
            composer,
            selection: Selection::default(),
            rename: None,
            offsets: Offsets::new(),
            date: parts.date,
            started_ms: parts.started_ms,
            anim_ms: 0,
            anim_at_ms: None,
            shown: None,
            snow_ms: 0,
            quit: false,
            flash: None,
            pending_switch: BTreeMap::new(),
            focused: BTreeSet::new(),
            held: Vec::new(),
            unsent: Vec::new(),
            last_focus_ask_ms: None,
            asked: VecDeque::new(),
            answered: BTreeSet::new(),
            names_saved_ms: None,
            pruned_ms: parts.started_ms,
            notify_failed: false,
            prefs: parts.prefs.prefs(),
            prefs_file: parts.prefs,
            uid: parts.uid,
            home: parts.home,
            settings: None,
            prefs_checked_ms: parts.started_ms,
            polled: None,
            keeper_start: keeper::unavailable(),
            keeper_wait: None,
            keeper_said: None,
            profile: None,
            late_snow: LateSnow::Drop,
            marks: None,
            token_feed: None,
            tokens: None,
            tokens_caught_up: false,
            catch_hour: 0,
            token_labels: crate::tokens::Labels::new(),
            token_live: None,
            usage: None,
            watch: None,
            sight: Sight::default(),
            logbook: None,
        }
    }

    /// This app telling `recorder` of each frame, for the profiler.
    #[must_use]
    pub fn with_profile<R: Recorder + 'static>(mut self, recorder: Arc<R>) -> App {
        self.profile = Some(recorder);
        self
    }

    /// This app drawing a snow frame that a late wake left owed before the tick that fell due, so
    /// that a benchmark pinned to slow timers does the work a window at full speed does
    /// (docs/decisions/0166).
    #[cfg(any(test, feature = "dev"))]
    #[must_use]
    pub fn with_snow_catch_up(mut self) -> App {
        self.late_snow = LateSnow::Draw;
        self
    }

    /// Records the time of each tick and of each of its jobs from now on in `marks`.
    pub fn mark_jobs(&mut self, marks: Marks) {
        self.marks = Some(marks);
    }

    /// Applies one input. Never fails and never quits on its own: a failed switch or save only
    /// raises a flash. While the window is too small for the picture no key reaches the map, the
    /// settings screen or the rename editor: `q` and Ctrl-C quit and the rest are ignored (R30).
    /// Window switches are asked of `term` and take effect when their `Input::Switched` answer
    /// arrives.
    pub fn handle(&mut self, input: &Input, term: &mut dyn Terminal, now_ms: u64) {
        self.log_input(input, term);
        match input {
            // R30: a window too small for the picture draws only the size message, so nothing
            // else is operable: no key reaches the map, the rename editor or the settings
            // screen, and nothing is saved. Only `q` and Ctrl-C act.
            Input::Key(key) if hidden(term) => {
                self.quit |= matches!(key, Key::Char('q') | Key::CtrlC);
            }
            Input::Key(key) => match self.rename.as_mut().map(|r| r.key(*key)) {
                Some(outcome) => self.handle_rename(outcome, now_ms),
                None if *key == Key::CtrlC => self.quit = true,
                None if self.settings.is_some() => self.handle_settings(*key, now_ms),
                None if self.usage.is_some() => self.handle_usage(*key, term, now_ms),
                None if self.watch.is_some() => self.handle_watch(*key, term, now_ms),
                None => self.handle_key(*key, term, now_ms),
            },
            // Only the rename editor takes pasted text; anywhere else it is dropped so that a
            // paste can never act as keys. A hidden editor (R30) takes none either.
            Input::Paste(text) => {
                if let Some(rename) = self.rename.as_mut().filter(|_| !hidden(term)) {
                    rename.paste(text);
                }
            }
            Input::Switched { pid, result } => {
                let id = self.pending_switch.remove(pid);
                match (result, id) {
                    (Ok(()), Some(id)) => self.fleet.visit(&id, now_ms),
                    (Ok(()), None) => {}
                    (Err(why), _) => self.raise(format!("could not switch: {why}"), now_ms),
                }
            }
            Input::NotificationClicked { id } => {
                if let Some((session, pid)) = self.notifier.target(id) {
                    // A pid outlives its session and may be reused by another program.
                    if self.fleet.pid_of(&session) == Some(pid) {
                        self.switch(session, pid, term);
                    } else {
                        self.raise("session ended".to_owned(), now_ms);
                    }
                }
            }
            Input::Focused { pids } => {
                self.focused.extend(pids);
                // An answer names no check, and the terminal drops a check asked while another
                // is in flight, so it may answer any of `asked`. Only the pids every one of
                // them covered are credited, so a late answer never stands for a newer check.
                if let Some((first, _)) = self.asked.pop_front() {
                    let covered = first
                        .into_iter()
                        .filter(|p| self.asked.iter().all(|(pids, _)| pids.contains(p)));
                    self.answered.extend(covered.collect::<Vec<u32>>());
                }
            }
            Input::FocusLost => self.sight.focus_lost(),
            Input::FocusGained => self.sight.focus_gained(),
            Input::Visibility { hidden } => self.sight.answer(*hidden, now_ms),
            _ => {}
        }
    }

    /// How much the app holds that must stay bounded: `(live sessions, held notices, focus checks
    /// remembered, ids with events waiting for a file, notifier keys)`, for the soak test.
    pub fn sizes(&self) -> (usize, usize, usize, usize, usize) {
        (
            self.fleet.live_ids().len(),
            self.held.len(),
            self.asked.len(),
            self.fleet.pending_ids(),
            self.notifier.keys_len(),
        )
    }

    /// The settings in force.
    pub fn prefs(&self) -> Prefs {
        self.prefs.clone()
    }

    /// Whether the settings screen is open.
    pub fn settings_open(&self) -> bool {
        self.settings.is_some()
    }

    /// Whether the person asked to quit.
    pub fn quit_requested(&self) -> bool {
        self.quit
    }

    /// The flash message, until [`FLASH_MS`] after it was raised.
    pub fn flash(&self, now_ms: u64) -> Option<&str> {
        self.flash
            .as_ref()
            .filter(|(_, at)| now_ms.saturating_sub(*at) < FLASH_MS)
            .map(|(text, _)| text.as_str())
    }

    /// The pids reported focused since the last call, for the next tick's snapshot.
    pub fn take_focused(&mut self) -> BTreeSet<u32> {
        std::mem::take(&mut self.focused)
    }

    /// A key while no rename is open.
    fn handle_key(&mut self, key: Key, term: &mut dyn Terminal, now_ms: u64) {
        if let Some(dir) = dir_of(key) {
            let ships = self.composer.positions();
            let (ghost, lamp) = (self.composer.unberthed(), self.composer.lighthouse());
            self.selection.step_dir(dir, ships, ghost, lamp);
            return;
        }
        let selected = self.selection.get().map(str::to_owned);
        match key {
            Key::Char('q') | Key::CtrlC => self.quit = true,
            Key::Tab | Key::BackTab => {
                let view = self.fleet.view(now_ms);
                self.selection.step_queue(key == Key::Tab, &view);
            }
            Key::Char('L') => self.selection.toggle_lighthouse(),
            Key::Enter if self.selection.on_lighthouse() => self.open_keeper(now_ms),
            Key::Enter => {
                if let Some(id) = selected
                    && let Some(pid) = self.fleet.pid_of(&id)
                {
                    self.switch(id, pid, term);
                }
            }
            Key::Char('s') => self.settings = Some(SettingsScreen::open(&self.prefs)),
            Key::Char('u') => self.open_usage(now_ms),
            Key::Char('w') => self.open_watch(now_ms),
            Key::Char('r') => {
                if let Some(id) = selected
                    && let Some(name) = self.fleet.edit_name_of(&id)
                {
                    self.rename = Some(RenameState::new(&id, &name));
                }
            }
            _ => {}
        }
    }

    /// A key while the settings screen is open. A change is applied at once and saved. A save
    /// that fails is reported; sea ice, notifications and the clock stay as chosen until the file
    /// is next read, and the keeper's fields show what the file says.
    fn handle_settings(&mut self, key: Key, now_ms: u64) {
        let Some(screen) = self.settings.as_mut() else {
            return;
        };
        match screen.key(key) {
            ScreenAction::None => {}
            ScreenAction::Close => self.settings = None,
            ScreenAction::Changed(p) => {
                let seen = self.prefs_file.prefs();
                // Saving reads the file first, so afterwards, saved or not, the screen is
                // rebuilt on what the file holds: a value left over from before would be
                // written back by the next save as if the user had chosen it.
                let saved = self.prefs_file.set(&p, self.uid);
                let (read, was) = (self.prefs_file.prefs(), self.prefs.snow);
                self.prefs = match &saved {
                    Ok(()) => read,
                    Err(_) => read.with_unsaved(&seen, &p),
                };
                screen.set_prefs(&self.prefs);
                if self.prefs.snow != was {
                    self.composer.set_snow(self.prefs.snow);
                }
                if let Err(e) = saved {
                    self.raise(format!("could not save settings: {e}"), now_ms);
                }
            }
        }
    }

    /// What a key did in the open rename editor. The name is saved to disk first and shown only
    /// once saved, so the screen never shows a name that a restart would lose.
    fn handle_rename(&mut self, outcome: RenameOutcome, now_ms: u64) {
        // What Enter on the untouched editor gives: saving it would pin a derived name.
        let untouched = self.rename.as_ref().and_then(|r| {
            let name = self.fleet.edit_name_of(&r.id)?;
            Some(RenameState::new(&r.id, &name).key(Key::Enter))
        });
        let outcome = if untouched.as_ref() == Some(&outcome) {
            RenameOutcome::Cancel
        } else {
            outcome
        };
        match outcome {
            RenameOutcome::Editing => {}
            RenameOutcome::Cancel => self.rename = None,
            RenameOutcome::Save { id, name } => {
                self.rename = None;
                let saved = self.names.set(&id, name.as_deref(), now_ms);
                trace::log_rename(&id, name.as_deref(), saved.is_ok());
                match saved {
                    Ok(()) => {
                        let kept = self.names.get(&id).map(str::to_owned);
                        self.fleet.set_custom(&id, kept);
                    }
                    Err(e) => self.raise(format!("could not save the name: {e}"), now_ms),
                }
            }
        }
    }

    /// Closes the rename editor, saving nothing, when its session is no longer live.
    pub(crate) fn close_ended_rename(&mut self) {
        let ended = self
            .rename
            .as_ref()
            .is_some_and(|r| !self.fleet.live_ids().contains(&r.id));
        if ended {
            self.rename = None;
        }
    }

    /// Asks `term` to focus `pid`'s window and remembers which session it was for.
    fn switch(&mut self, id: String, pid: u32, term: &mut dyn Terminal) {
        self.pending_switch.insert(pid, id);
        term.focus_session(pid);
    }

    /// Shows `text` as the flash from `now_ms`.
    fn raise(&mut self, text: String, now_ms: u64) {
        self.flash = Some((text, now_ms));
    }
}

/// Whether the window is too small for the picture, so that only the size message is drawn.
fn hidden(term: &dyn Terminal) -> bool {
    let (cols, rows) = term.size();
    fit(cols, rows) == Fit::TooSmall
}
