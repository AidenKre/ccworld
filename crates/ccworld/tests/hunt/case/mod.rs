//! Carries out a list of steps against the real app in a temp directory, on a clock the run
//! sets, and keeps the shared rules (`tests/rules`) after every tick. A panic is caught and
//! reported like a broken rule.
//!
//! Must not know: how steps are drawn or shrunk, or what the rules mean.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use ccworld::app::run::TICK_MS;
use ccworld::app::sources::{FILES_MS, LIVENESS_MS_PROC, SLOW_MS, Sources};
use ccworld::app::state::App;
use ccworld::claude::settings::install;
use ccworld::clock::parse_iso_ms;
use ccworld::hook::{HookDirs, run_hook};
use ccworld::names_file::NamesFile;
use ccworld::paths::Paths;
use ccworld::prefs::PrefsFile;
use ccworld_term::{Caps, Terminal};

use super::cover::{Cover, Seen};
use super::oracle::Oracle;
use super::payload;
use super::steps::{DirMode, Ev, Fault, FileKind, FocusMode, NAMES, SIZE, Step};
use super::term::HuntTerm;
use crate::rules::{Tally, Tick, Watch, is_leap};

/// When ccworld starts in every run: 2026-01-02 03:00:00 UTC.
fn start() -> u64 {
    parse_iso_ms("2026-01-02T03:00:00.000Z").unwrap_or(0)
}

/// A directory under the system temp dir, made fresh and removed on drop, even when a step has
/// made parts of it unwritable.
struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Tmp {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ccw-hunt-{}-{n}", std::process::id()));
        match fs::remove_dir_all(&path) {
            Ok(()) | Err(_) => {}
        }
        fs::create_dir_all(&path).unwrap();
        Tmp(path)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        for dir in ["state", "config"] {
            match fs::set_permissions(self.0.join(dir), fs::Permissions::from_mode(0o700)) {
                Ok(()) | Err(_) => {}
            }
        }
        match fs::remove_dir_all(&self.0) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// Ticks the sources may take to let go of what ended: `ms` of the app's own schedule and two
/// ticks for the model and the screen to follow.
fn ticks_for(ms: u64) -> usize {
    usize::try_from(ms.div_ceil(TICK_MS))
        .unwrap_or(usize::MAX)
        .saturating_add(2)
}

/// Readers and hook paths are dropped at the next read of the files after the probe finds the
/// session gone.
fn reader_ticks() -> usize {
    ticks_for(FILES_MS + LIVENESS_MS_PROC)
}

/// A compaction point is also recomputed on the slow job first.
fn point_ticks() -> usize {
    ticks_for(SLOW_MS + FILES_MS + LIVENESS_MS_PROC)
}

/// One run's world.
struct Case {
    tmp: Tmp,
    paths: Paths,
    now: u64,
    /// What the terminal supports, which a restarted terminal supports too.
    caps: Caps,
    app: App,
    sources: Sources,
    term: HuntTerm,
    watch: Watch,
    /// How many of the terminal's writes the watch has seen.
    fed: usize,
    oracle: Oracle,
    /// Pids the probe no longer finds.
    dead: Rc<RefCell<BTreeSet<u32>>>,
    /// The name each started session carries.
    names: Vec<Option<u8>>,
    /// What each session last waited on, for the answer.
    tool: Vec<&'static str>,
    /// Questions asked so far, so that each has an id of its own.
    asked: u32,
    /// The number of the question each session last asked; its answer carries the same id.
    asking: Vec<u32>,
    ticks: u64,
    /// What the run reached, for the hunt's coverage report.
    cover: Cover,
    /// What the last tick showed, so that a row is counted when it is entered.
    seen: Seen,
    /// Whether the run is over because the terminal refused a frame.
    over: bool,
    /// Whether a crowd of ships sails at once, which is an event for the rule on changed cells.
    sailing: bool,
    /// Ships made to sail by the steps lately.
    moves: crowd::Sailing,
    /// How many sessions were live at each of the last ticks, as many as the longest span the
    /// sources take to let go.
    lately: std::collections::VecDeque<usize>,
    /// What the key of the step in hand must do to the app, as the model says (rule 10).
    expect_quit: Option<bool>,
    /// Which script the `date` command follows (`zone.rs`).
    zone: Rc<Cell<u8>>,
    /// The run's clock as the `date` script sees it.
    clock: Rc<Cell<u64>>,
}

impl Case {
    fn new() -> Case {
        Case::with_caps(Caps::default())
    }

    /// A world whose terminal reports `caps`.
    fn with_caps(caps: Caps) -> Case {
        payload::reset_ids();
        let tmp = Tmp::new();
        let home = tmp.0.clone();
        let paths = Paths {
            claude_dir: home.join(".claude"),
            state_dir: home.join("state"),
            config_dir: home.join("config"),
            home,
        };
        fs::create_dir_all(&paths.state_dir).unwrap();
        let dead: Rc<RefCell<BTreeSet<u32>>> = Rc::default();
        let (zone, clock) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(start())));
        let shared = boot::Shared {
            dead: Rc::clone(&dead),
            zone: Rc::clone(&zone),
            clock: Rc::clone(&clock),
        };
        let (sources, app, term, watch) = boot::world(&paths, &shared, caps, SIZE, start());
        let mut oracle = Oracle::new(SIZE);
        oracle.set_caps(caps);
        let case = Case {
            tmp,
            paths,
            now: start(),
            caps,
            app,
            sources,
            term,
            watch,
            fed: 0,
            oracle,
            dead,
            names: vec![None; 64],
            tool: vec!["Bash"; 64],
            asked: 0,
            asking: vec![0; 64],
            ticks: 0,
            cover: Cover::default(),
            seen: Seen::default(),
            over: false,
            sailing: false,
            moves: crowd::Sailing::default(),
            lately: std::collections::VecDeque::new(),
            expect_quit: None,
            zone,
            clock,
        };
        case.set_hooks(true);
        case
    }

    /// Writes `bytes` to `path`, making its directory first; a failure is the run's to ignore,
    /// as a full or read-only disk is the app's to survive.
    fn put(path: &Path, bytes: &[u8], append: bool) {
        if let Some(dir) = path.parent() {
            match fs::create_dir_all(dir) {
                Ok(()) | Err(_) => {}
            }
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(path);
        if let Ok(mut f) = file {
            match f.write_all(bytes) {
                Ok(()) | Err(_) => {}
            }
        }
    }

    fn set_hooks(&self, on: bool) {
        let file = self.paths.settings_file();
        if on {
            let edit = install(&ccworld_json::parse("{}").unwrap(), "/opt/ccworld", false);
            Case::put(&file, edit.value.to_pretty().as_bytes(), false);
        } else {
            match fs::remove_file(file) {
                Ok(()) | Err(_) => {}
            }
        }
    }

    fn session_path(&self, slot: u8) -> PathBuf {
        let pid = payload::pid(slot);
        self.paths.sessions_dir().join(format!("{pid}.json"))
    }

    fn name_of(&self, slot: u8) -> &'static str {
        let index = self.names[usize::from(slot)].map_or(0, usize::from);
        NAMES[index % NAMES.len()]
    }

    fn session_text(&self, slot: u8, status: &str, updated: u64) -> String {
        let born = start() - 60_000;
        let name = self.name_of(slot);
        payload::session_file(slot, name, status, born, updated)
    }

    /// Runs the hook as Claude Code would, now, with `bytes` on stdin.
    fn hook(&self, bytes: &[u8]) {
        let (events, statusline) = (self.paths.events_dir(), self.paths.statusline_dir());
        let sessions = self.paths.sessions_dir();
        let uid = fs::metadata(&self.tmp.0).map_or(0, |m| m.uid());
        let dirs = HookDirs {
            events: &events,
            statusline: &statusline,
            sessions: &sessions,
            uid,
        };
        let mut input = bytes;
        run_hook(&mut input, &dirs, self.now);
    }

    /// One tick at `at`: hands the app its inputs, ticks it, keeps the rules.
    fn tick(&mut self, at: u64) -> Result<(), String> {
        let gap = at.saturating_sub(self.now);
        if gap > TICK_MS {
            self.watch.clock_stepped();
        }
        let leapt = is_leap(gap);
        self.now = at;
        self.clock.set(at);
        for input in self.term.poll_input(Duration::ZERO) {
            self.app
                .handle_polled(&input, &mut self.sources, &mut self.term, at);
        }
        persist::quits_agree(self.expect_quit.take(), self.app.quit_requested())?;
        if self.app.quit_requested() {
            // The app has ended and paints no more: what a resize in the same poll blanked is
            // never redrawn, and the run's end checks the terminal was given back.
            self.over = true;
            return Ok(());
        }
        let ticked = self.app.tick(&mut self.sources, &mut self.term, at);
        if self.term.refused() {
            // The terminal refused the frame on purpose: the app ends, and gives the terminal back.
            self.over = true;
            return Ok(());
        }
        ticked.map_err(|e| format!("tick: the frame could not be presented: {e}"))?;
        if self.oracle.tick(at) {
            self.watch.enter();
        }
        self.ticks += 1;
        self.observe(at);
        let ice_moved = self.oracle.ice_moved();
        let known = self.oracle.known();
        self.watch.all_focused(self.term.focus == FocusMode::Own);
        let verdict = self.watch.check(&Tick {
            writes: &self.term.writes[self.fed..],
            known: known.as_deref(),
            event: ice_moved || leapt || std::mem::take(&mut self.sailing),
            sizes: self.app.sizes(),
        });
        self.fed = self.term.writes.len();
        verdict
            .and_then(|()| self.kept())
            .and_then(|()| self.bounded())
    }

    /// Rule 7 on what the sources hold, which the shared rules do not see.
    fn bounded(&mut self) -> Result<(), String> {
        let (live, ..) = self.app.sizes();
        self.lately.push_back(live);
        if self.lately.len() > point_ticks() {
            self.lately.pop_front();
        }
        // What ended a moment ago may still be held until the sources next look, so each bound
        // is the most sessions live over the span that structure takes to let go.
        let over = |ticks: usize| self.lately.iter().rev().take(ticks).copied().max();
        let most = persist::Most {
            readers: over(reader_ticks()).unwrap_or(live),
            points: over(point_ticks()).unwrap_or(live),
        };
        let (sizes, caches) = (self.sources.sizes(), self.sources.cache_sizes());
        persist::sources_bounded(most, sizes, caches)
    }

    /// Rule 9, when the oracle follows the dialogs: the files hold what the person saved.
    fn kept(&self) -> Result<(), String> {
        let Some((sea_ice, notifications)) = self.oracle.persisted() else {
            return Ok(());
        };
        let names = NamesFile::load(self.paths.names_file()).all();
        let prefs = PrefsFile::load(self.paths.prefs_file()).prefs();
        let want = persist::Expected {
            sea_ice,
            notifications,
        };
        persist::kept(&names, prefs.sea_ice, prefs.notifications, want)
    }

    /// Counts what this tick entered, for the coverage report.
    fn observe(&mut self, at: u64) {
        let states: Vec<_> = (0..64).map(|slot| self.oracle.state_of(slot)).collect();
        let overlays = (self.app.settings_open(), self.app.flash(at).is_some());
        let size = Terminal::size(&self.term);
        self.seen.observe(&mut self.cover, &states, overlays, size);
    }

    /// Every step, then the terminal given back; the first rule broken is the answer.
    fn carry_out(&mut self, steps: &[Step]) -> Result<(), String> {
        self.tick(start())?;
        for step in steps {
            self.apply(step)?;
            if self.app.quit_requested() || self.over {
                break;
            }
        }
        self.finish()
    }

    /// Gives the terminal back and checks it was left as found.
    fn finish(&mut self) -> Result<(), String> {
        self.term.close();
        let verdict = self.watch.finish(&self.term.writes[self.fed..]);
        self.fed = self.term.writes.len();
        verdict
    }
}

/// What the rules judged over some runs, and the reasons the oracle gave up in them, with the
/// number of runs each ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Judged {
    /// Ticks judged by each rule.
    pub(crate) tally: Tally,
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
fn add_tally(tally: Tally, lost: Option<&'static str>, cover: Cover) {
    let mut run = Judged {
        tally,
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
            case.watch.tally(),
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

/// What a failure line is about, so that a shrunk run is held to the same fault: `rule N`,
/// `panic` or `tick`.
pub(crate) fn rule_of(line: &str) -> &str {
    line.split(':').next().unwrap_or(line)
}

mod apply;
mod boot;
mod crowd;
mod files;
mod persist;
mod zone;

/// What a failure is, for holding a shrink to the same fault and counting repeats: the rule and
/// the first four words of its message, which keep one bug's failures apart from another's.
pub(crate) fn class_of(line: &str) -> String {
    let (rule, message) = line.split_once(':').unwrap_or((line, ""));
    let words: Vec<&str> = message.split_whitespace().take(4).collect();
    format!("{rule}: {}", words.join(" "))
}

#[cfg(test)]
mod agree;
#[cfg(test)]
mod agree_names;
#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod gap_tests;
#[cfg(test)]
mod oracle_tests;
#[cfg(test)]
mod resize_tests;
#[cfg(test)]
mod seeds;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unseen_tests;
