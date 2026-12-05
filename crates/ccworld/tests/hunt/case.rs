//! Carries out a list of steps against the real app in a temp directory, on a clock the run
//! sets, and keeps the shared rules (`tests/rules`) after every tick. A panic is caught and
//! reported like a broken rule.
//!
//! Must not know: how steps are drawn or shrunk, or what the rules mean.

use std::cell::RefCell;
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
use ccworld::app::slow::Slow;
use ccworld::app::sources::{Probe, Sources};
use ccworld::app::state::{App, AppParts};
use ccworld::claude::settings::install;
use ccworld::clock::parse_iso_ms;
use ccworld::hook::{HookDirs, run_hook};
use ccworld::model::fleet::Fleet;
use ccworld::model::notify::Notifier;
use ccworld::names_file::NamesFile;
use ccworld::paths::Paths;
use ccworld::prefs::PrefsFile;
use ccworld_term::{Input, Terminal};

use super::oracle::Oracle;
use super::payload;
use super::steps::{DirMode, Ev, FileKind, NAMES, SIZE, Step, may_notify};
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

/// One run's world.
struct Case {
    tmp: Tmp,
    paths: Paths,
    now: u64,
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
}

impl Case {
    fn new() -> Case {
        let tmp = Tmp::new();
        let home = tmp.0.clone();
        let paths = Paths {
            claude_dir: home.join(".claude"),
            state_dir: home.join("state"),
            config_dir: home.join("config"),
            home,
        };
        fs::create_dir_all(&paths.state_dir).unwrap();
        let born = start() - 60_000;
        let dead: Rc<RefCell<BTreeSet<u32>>> = Rc::default();
        let gone = Rc::clone(&dead);
        let probe: Probe = Box::new(move |pids, _| {
            let gone = gone.borrow();
            let alive = pids.iter().filter(|p| !gone.contains(p));
            alive.map(|&p| (p, born / 1000)).collect()
        });
        let sources = Sources::new(paths.clone(), probe, true, Slow::new(paths.clone()));
        let names = NamesFile::load(paths.names_file());
        let app = App::new(AppParts {
            fleet: Fleet::new(names.all(), start()),
            names,
            notifier: Notifier::new(start()),
            started_ms: start(),
            date: Box::new(|_| None),
            prefs: PrefsFile::load(paths.prefs_file()),
            uid: 0,
            home: String::new(),
        });
        let case = Case {
            tmp,
            paths,
            now: start(),
            app,
            sources,
            term: HuntTerm::new(SIZE.0, SIZE.1),
            watch: Watch::in_window(SIZE.0, SIZE.1, TICK_MS),
            fed: 0,
            oracle: Oracle::new(SIZE),
            dead,
            names: vec![None; 64],
            tool: vec!["Bash"; 64],
            asked: 0,
            asking: vec![0; 64],
            ticks: 0,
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
        let uid = fs::metadata(&self.tmp.0).map_or(0, |m| m.uid());
        let dirs = HookDirs {
            events: &events,
            statusline: &statusline,
            uid,
        };
        let mut input = bytes;
        run_hook(&mut input, &dirs, self.now);
    }

    /// One tick at `at`: hands the app its inputs, ticks it, keeps the rules.
    fn tick(&mut self, at: u64) -> Result<(), String> {
        let leapt = is_leap(at.saturating_sub(self.now));
        self.now = at;
        for input in self.term.poll_input(Duration::ZERO) {
            self.app.handle(&input, &mut self.term, at);
        }
        if !self.app.quit_requested() {
            let ticked = self.app.tick(&mut self.sources, &mut self.term, at);
            ticked.map_err(|e| format!("tick: the frame could not be presented: {e}"))?;
        }
        self.oracle.tick();
        self.ticks += 1;
        let known = self.oracle.known();
        self.watch.settings_open(self.app.settings_open());
        let verdict = self.watch.check(&Tick {
            writes: &self.term.writes[self.fed..],
            known: known.as_deref(),
            event: leapt,
            sizes: self.app.sizes(),
        });
        self.fed = self.term.writes.len();
        verdict
    }

    /// Carries out `step`, then one tick unless the step was itself a stretch of ticks.
    fn apply(&mut self, step: &Step) -> Result<(), String> {
        self.oracle.step(step);
        if may_notify(step) {
            self.watch.enter();
        }
        match *step {
            Step::Wait(ms) => {
                let end = self.now + u64::from(ms);
                while self.now + TICK_MS < end {
                    self.tick(self.now + TICK_MS)?;
                }
                return self.tick(end);
            }
            Step::Jump(secs) => {
                let at = i64::try_from(self.now).unwrap_or(0) + i64::from(secs) * 1_000;
                return self.tick(u64::try_from(at).unwrap_or(0).max(1_000));
            }
            Step::Start { slot, name } => self.start_session(slot, name),
            Step::Hook { slot, ev } => self.hook_event(slot, ev),
            Step::File { slot, kind } => self.rewrite_file(slot, kind),
            Step::Transcript { slot, line } => {
                let path = self
                    .paths
                    .projects_dir()
                    .join(payload::transcript_rel(slot, self.name_of(slot)));
                let bytes =
                    payload::transcript(slot, line, &payload::iso(self.now), self.name_of(slot));
                Case::put(&path, &bytes, true);
            }
            Step::Gone { slot, crash } => {
                if crash {
                    self.dead.borrow_mut().insert(payload::pid(slot));
                } else {
                    match fs::remove_file(self.session_path(slot)) {
                        Ok(()) | Err(_) => {}
                    }
                }
            }
            Step::Tear { slot } => {
                let file = self
                    .paths
                    .events_dir()
                    .join(format!("{}.jsonl", payload::sid(slot)));
                let torn = format!(
                    r#"{{"ts":{},"sid":"{}","ev":"Sto"#,
                    self.now,
                    payload::sid(slot)
                );
                Case::put(&file, torn.as_bytes(), true);
            }
            Step::Press(key) => self.term.inputs.push_back(Input::Key(key)),
            Step::Focus(on) => {
                let input = if on {
                    Input::FocusGained
                } else {
                    Input::FocusLost
                };
                self.term.inputs.push_back(input);
            }
            Step::Resize(cols, rows) => {
                if self.term.resize(cols, rows) {
                    self.watch = Watch::in_window(cols, rows, TICK_MS);
                    self.fed = 0;
                }
            }
            Step::Hooks(on) => self.set_hooks(on),
            Step::Dir(mode) => self.set_dir(mode),
        }
        self.tick(self.now + TICK_MS)
    }

    fn start_session(&mut self, slot: u8, name: u8) {
        self.names[usize::from(slot)] = Some(name);
        self.dead.borrow_mut().remove(&payload::pid(slot));
        let text = self.session_text(slot, "idle", self.now.saturating_sub(5_000));
        Case::put(&self.session_path(slot), text.as_bytes(), false);
        self.hook_event(slot, Ev::Start);
    }

    fn hook_event(&mut self, slot: u8, ev: Ev) {
        match ev {
            Ev::Permission => self.tool[usize::from(slot)] = "Bash",
            Ev::Question => {
                self.tool[usize::from(slot)] = "AskUserQuestion";
                self.asked += 1;
                self.asking[usize::from(slot)] = self.asked;
            }
            Ev::Plan => self.tool[usize::from(slot)] = "ExitPlanMode",
            _ => {}
        }
        if ev == Ev::Prompt && self.names[usize::from(slot)].is_some() {
            let text = self.session_text(slot, "busy", self.now);
            Case::put(&self.session_path(slot), text.as_bytes(), false);
        }
        let transcript = self
            .paths
            .projects_dir()
            .join(payload::transcript_rel(slot, self.name_of(slot)));
        let bytes = payload::hook(
            slot,
            ev,
            &transcript.display().to_string(),
            self.tool[usize::from(slot)],
            self.name_of(slot),
            &format!("toolu_{slot}_{}", self.asking[usize::from(slot)]),
        );
        self.hook(&bytes);
    }

    fn rewrite_file(&self, slot: u8, kind: FileKind) {
        let bytes = match kind {
            FileKind::Busy => self.session_text(slot, "busy", self.now).into_bytes(),
            FileKind::Idle => self.session_text(slot, "idle", self.now).into_bytes(),
            FileKind::Torn(seed) => {
                let text = self.session_text(slot, "busy", self.now);
                payload::torn(&text, seed).into_bytes()
            }
            FileKind::Garbage(seed) => payload::noise(seed, 120),
        };
        Case::put(&self.session_path(slot), &bytes, false);
    }

    fn set_dir(&self, mode: DirMode) {
        let state = &self.paths.state_dir;
        if state.is_file() {
            match fs::remove_file(state) {
                Ok(()) | Err(_) => {}
            }
        }
        match mode {
            DirMode::IsFile => {
                match fs::remove_dir_all(state) {
                    Ok(()) | Err(_) => {}
                }
                match fs::write(state, b"not a directory") {
                    Ok(()) | Err(_) => {}
                }
            }
            DirMode::Normal | DirMode::ReadOnly => {
                match fs::create_dir_all(state) {
                    Ok(()) | Err(_) => {}
                }
                let bits = if mode == DirMode::Normal {
                    0o700
                } else {
                    0o500
                };
                match fs::set_permissions(state, fs::Permissions::from_mode(bits)) {
                    Ok(()) | Err(_) => {}
                }
            }
        }
    }

    /// Every step, then the terminal given back; the first rule broken is the answer.
    fn carry_out(&mut self, steps: &[Step]) -> Result<(), String> {
        self.tick(start())?;
        for step in steps {
            self.apply(step)?;
            if self.app.quit_requested() {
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
}

impl Judged {
    /// These runs and `more` together.
    pub(crate) fn plus(mut self, more: Judged) -> Judged {
        self.tally = self.tally.plus(more.tally);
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
fn add_tally(tally: Tally, lost: Option<&'static str>) {
    let mut run = Judged {
        tally,
        lost: BTreeMap::new(),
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

/// What the rules judged in this thread's runs since the last call. A shrunk failure's
/// replays count too.
pub(crate) fn take_judged() -> Judged {
    JUDGED.with(RefCell::take)
}

/// Carries out `steps` on a fresh world; the first rule broken, panic or failure is the answer,
/// as one line starting `rule N:`, `panic:` or `tick:`. A run that quits stops there.
pub(crate) fn run_case(steps: &[Step]) -> Option<String> {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let mut case = Case::new();
        let verdict = case.carry_out(steps);
        add_tally(case.watch.tally(), case.oracle.lost_because());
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

#[cfg(test)]
mod tests;
