//! The world each story runs in: Claude Code's and ccworld's directories in a temp dir, the app,
//! its sources, the terminal, the clock and the rules kept at every tick. It must not know what
//! any one story says.

use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ccworld::app::run::{TICK_MS, run};
use ccworld::app::slow::Slow;
use ccworld::app::sources::{Probe, Sources};
use ccworld::app::state::{App, AppParts};
use ccworld::claude::settings::install;
use ccworld::clock::parse_iso_ms;
use ccworld::hook::{HookDirs, run_hook};
use ccworld::logbook::{self, Entry, Logbook};
use ccworld::model::fleet::Fleet;
use ccworld::model::notify::Notifier;
use ccworld::names_file::NamesFile;
use ccworld::paths::Paths;
use ccworld::prefs::PrefsFile;
use ccworld_term::{Input, Key, Terminal};

pub(super) use super::rules::State;
use super::rules::{Known, Tick, Watch};

pub(super) const COLS: u16 = 136;
const ROWS: u16 = 40;
/// The panel's top border, which names the selected session and its state.
pub(super) const PANEL_ROW: u16 = ROWS - 3;
pub(super) const PID: u32 = 41;
pub(super) const SID: &str = "5e55a0a1-7c3b-4d2e-9f00-00000000c0de";
const CWD: &str = "/srv/harbour";

/// 2026-01-02 03:00:00 UTC, when ccworld starts in every story.
pub(super) fn start() -> u64 {
    parse_iso_ms("2026-01-02T03:00:00.000Z").unwrap()
}

/// Session id of extra session `n`, for stories that run more than one session.
pub(super) fn sid(n: u32) -> String {
    format!("5e55a0a1-0000-4000-8000-0000000{n:05}")
}

/// `start()` plus `sec` seconds, as a transcript timestamp.
pub(super) fn iso(sec: u64) -> String {
    format!("2026-01-02T03:{:02}:{:02}.000Z", sec / 60, sec % 60)
}

/// Writes `text` to `path`, making its directory first.
fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The app and its sources as ccworld starts them over `paths` at `now`, reading what is on
/// disk.
fn launch(paths: &Paths, now: u64) -> (App, Sources) {
    let born = start() - 60_000;
    let probe: Probe =
        Box::new(move |pids, _| Some(pids.iter().map(|&p| (p, born / 1000)).collect()));
    let uid = fs::metadata(&paths.home).unwrap().uid();
    let sources = Sources::new(paths.clone(), probe, true, Slow::new(paths.clone(), uid));
    let names = NamesFile::load(paths.names_file());
    let app = App::new(AppParts {
        fleet: Fleet::new(names.all(), start()),
        names,
        notifier: Notifier::new(start()),
        started_ms: start(),
        date: Box::new(|_| None),
        prefs: PrefsFile::load(paths.prefs_file()),
        // The owner of what the world wrote, as the settings file's owner check expects.
        uid,
        home: String::new(),
    });
    (app.with_logbook(Logbook::open(paths, now)), sources)
}

mod report;
mod term;
use report::report;
pub(super) use term::Term;

#[cfg(test)]
#[path = "../support/scratch.rs"]
mod scratch;

use scratch::Scratch;

/// One story's world: Claude Code's and ccworld's directories in a temp dir, the app, its
/// sources, the terminal and the clock.
pub(super) struct World {
    tmp: Scratch,
    paths: Paths,
    pub(super) now: Cell<u64>,
    pub(super) app: App,
    sources: Sources,
    pub(super) term: Term,
    /// Every tick's bytes and the rules kept over them.
    watch: Watch,
    /// The size of the screen and whether text can be scaled, kept for a restart.
    size: (u16, u16),
    text_scale: bool,
    /// How many of the terminal's writes the rules have seen.
    fed: usize,
    /// What the story knows the session is, when it knows.
    truth: Option<Vec<Known>>,
    /// Whether a one-shot event begins at the next tick.
    event_next: bool,
    /// What the story will know once the top bar says so, and the words it waits for.
    later: Option<(u16, String, Vec<Known>)>,
}

/// The columns, in chars, `needle` starts at in `row`: every one, as neighbouring labels can
/// each hold the same word.
fn columns_of(row: &str, needle: &str) -> Vec<usize> {
    row.match_indices(needle)
        .map(|(at, _)| row.char_indices().take_while(|&(i, _)| i < at).count())
        .collect()
}

impl World {
    /// A world at `start()` with one session file, `status` since `updated_ms`, and ccworld's
    /// hooks in the settings when `hooks` is set. Nothing has ticked yet.
    pub(super) fn new(status: &str, updated_ms: u64, hooks: bool) -> World {
        World::sized(status, updated_ms, hooks, (COLS, ROWS), false)
    }

    /// Like `new` in a window of `size` (columns, rows), with text sizing when `text_scale`.
    pub(super) fn sized(
        status: &str,
        updated_ms: u64,
        hooks: bool,
        size: (u16, u16),
        text_scale: bool,
    ) -> World {
        let tmp = Scratch::new("scn").unwrap();
        let home = tmp.path().to_path_buf();
        let paths = Paths {
            claude_dir: home.join(".claude"),
            state_dir: home.join("state"),
            config_dir: home.join("config"),
            home,
        };
        fs::create_dir_all(&paths.state_dir).unwrap();
        let (app, sources) = launch(&paths, start());
        let w = World {
            tmp,
            paths,
            now: Cell::new(start()),
            app,
            sources,
            term: Term::new(size.0, size.1, text_scale),
            watch: Watch::new(size.0, size.1, TICK_MS),
            size,
            text_scale,
            fed: 0,
            truth: None,
            event_next: false,
            later: None,
        };
        if hooks {
            let edit = install(&ccworld_json::parse("{}").unwrap(), "/opt/ccworld", false);
            write(&w.paths.settings_file(), &edit.value.to_pretty());
        }
        w.session(status, updated_ms);
        w
    }

    /// Writes the session file in Claude Code's key order.
    pub(super) fn session(&self, status: &str, updated_ms: u64) {
        self.other_session(PID, SID, "harbour", status, updated_ms);
    }

    /// Writes the session file of session `id` (process `pid`), as `session` does for the first.
    pub(super) fn other_session(
        &self,
        pid: u32,
        id: &str,
        name: &str,
        status: &str,
        updated_ms: u64,
    ) {
        let born = start() - 60_000;
        let text = format!(
            r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/srv/{name}","startedAt":{born},"procStart":"Fri Jan  2 02:59:00 2026","version":"2.1.335","peerProtocol":1,"kind":"interactive","entrypoint":"cli","name":"{name}","nameSource":"derived","nameSince":{born},"status":"{status}","updatedAt":{updated_ms},"statusUpdatedAt":{updated_ms}}}"#
        );
        let file = self.paths.sessions_dir().join(format!("{pid}.json"));
        write(&file, &text);
    }

    /// Quits and starts ccworld again over the same directories at the world's time, with a
    /// fresh terminal and watch; what it kept on disk is all it knows.
    pub(super) fn restart(&mut self) {
        self.away(0);
    }

    /// Quits, lets `ms` pass with no ccworld open, and starts it again as `restart` does.
    pub(super) fn away(&mut self, ms: u64) {
        self.close();
        self.app.finish_logbook(self.now.get());
        self.now.set(self.now.get() + ms);
        (self.app, self.sources) = launch(&self.paths, self.now.get());
        self.term = Term::new(self.size.0, self.size.1, self.text_scale);
        self.watch = Watch::new(self.size.0, self.size.1, TICK_MS);
        self.fed = 0;
    }

    /// The window becomes `cols` x `rows`: the terminal reports it, and the rules go on with
    /// their history over the new, blank screen.
    pub(super) fn resize(&mut self, cols: u16, rows: u16) {
        self.term.resize(cols, rows);
        self.watch.resize(cols, rows);
        self.fed = self.term.writes.len() - 1;
        self.size = (cols, rows);
    }

    /// Where ccworld keeps its own settings.
    pub(super) fn prefs_path(&self) -> PathBuf {
        self.paths.prefs_file()
    }

    /// The logbook's entries so far, and its file's text.
    pub(super) fn logbook(&self) -> (Vec<Entry>, String) {
        let reading = logbook::read(&self.paths, 0, u64::MAX).unwrap();
        let text = fs::read_to_string(self.paths.logbook_file()).unwrap();
        (reading.entries, text)
    }

    /// Takes the logbook from disk.
    pub(super) fn remove_logbook(&self) {
        fs::remove_file(self.paths.logbook_file()).unwrap();
    }

    /// The renames on disk now, read as a restart reads them.
    pub(super) fn names_on_disk(&self) -> NamesFile {
        NamesFile::load(self.paths.names_file())
    }

    /// Removes a session's file, as Claude Code does when its process exits.
    pub(super) fn remove_session(&self, pid: u32) {
        fs::remove_file(self.paths.sessions_dir().join(format!("{pid}.json"))).unwrap();
    }

    /// The session's transcript path, where Claude Code would keep it.
    pub(super) fn transcript(&self) -> PathBuf {
        let file = format!("-srv-harbour/{SID}.jsonl");
        self.paths.projects_dir().join(file)
    }

    pub(super) fn append_transcript(&self, line: &str) {
        let path = self.transcript();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        writeln!(f, "{line}").unwrap();
    }

    /// Runs the hook as Claude Code would, now, with `payload` on stdin.
    pub(super) fn hook(&self, payload: &str) {
        let (events, statusline) = (self.paths.events_dir(), self.paths.statusline_dir());
        let sessions = self.paths.sessions_dir();
        let uid = fs::metadata(self.tmp.path()).unwrap().uid();
        let dirs = HookDirs {
            events: &events,
            statusline: &statusline,
            sessions: &sessions,
            uid,
        };
        run_hook(&mut payload.as_bytes(), &dirs, self.now.get());
    }

    /// The fields every hook payload starts with.
    pub(super) fn common(&self, event: &str) -> String {
        let transcript = self.transcript();
        let transcript = transcript.display();
        format!(
            r#""session_id":"{SID}","prompt_id":"p-1","transcript_path":"{transcript}","cwd":"{CWD}","permission_mode":"default","effort":{{"level":"high"}},"hook_event_name":"{event}""#
        )
    }

    /// Hands the app what the terminal answered and the keys pressed, then ticks at `at`
    /// unless the app quit, as the main loop does.
    pub(super) fn tick_at(&mut self, at: u64) {
        self.now.set(at);
        for input in self.term.poll_input(Duration::ZERO) {
            self.app
                .handle_polled(&input, &mut self.sources, &mut self.term, at);
        }
        if !self.app.quit_requested() {
            self.app
                .tick(&mut self.sources, &mut self.term, at)
                .unwrap();
        }
        self.keep_rules();
    }

    /// Fails the story, with the screen's words, when a rule broke at this tick.
    #[track_caller]
    fn keep_rules(&mut self) {
        if self
            .later
            .as_ref()
            .is_some_and(|(r, w, _)| self.row(*r).contains(w))
        {
            self.truth = self.later.take().map(|(_, _, known)| known);
        }
        // A story's terminal never says a window is focused.
        self.watch.all_focused(false);
        let tick = Tick {
            writes: &self.term.writes[self.fed..],
            known: self.truth.as_deref(),
            event: std::mem::take(&mut self.event_next),
            sizes: self.app.sizes(),
        };
        let verdict = self.watch.check(&tick);
        self.fed = self.term.writes.len();
        if let Err(line) = verdict {
            panic!("{}", self.brief(&line, &[]));
        }
    }

    /// Says what the session is from now on; the rules compare every view with it.
    pub(super) fn is(&mut self, state: State) {
        self.truth = Some(vec![Known::sure("harbour", state, true)]);
    }

    /// Like `know`, from the first tick whose `row` holds `words`: the app takes a moment
    /// to read a file or an event, so until then the rules keep the earlier picture.
    pub(super) fn know_when(&mut self, row: u16, words: &str, sessions: &[(&str, State, bool)]) {
        let before = self.truth.take();
        self.know(sessions);
        self.later = self
            .truth
            .take()
            .map(|known| (row, words.to_string(), known));
        self.truth = before;
    }

    /// Says what every session is from now on, as `(name, state, selected)`; an empty list is
    /// an empty fleet. The rules compare every view with it.
    pub(super) fn know(&mut self, sessions: &[(&str, State, bool)]) {
        let known =
            |&(name, state, selected): &(&str, State, bool)| Known::sure(name, state, selected);
        self.truth = Some(sessions.iter().map(known).collect());
    }

    /// A one-shot event (a ship sailing in or off) begins at the next tick.
    pub(super) fn event(&mut self) {
        self.event_next = true;
    }

    /// The story no longer knows what the session is, as when an event is about to land.
    pub(super) fn is_unknown(&mut self) {
        self.truth = None;
    }

    /// Gives the terminal back and fails unless the rules say it was left as found.
    #[track_caller]
    pub(super) fn close(&mut self) {
        self.term.close();
        let verdict = self.watch.finish(&self.term.writes[self.fed..]);
        self.fed = self.term.writes.len();
        if let Err(line) = verdict {
            panic!("{}", self.brief(&line, &[]));
        }
    }

    /// Runs the real main loop on a clock frozen at the world's time; it must return itself.
    pub(super) fn run_loop(&mut self) {
        let at = self.now.get();
        let (app, src, term) = (&mut self.app, &mut self.sources, &mut self.term);
        run(app, src, term, &move || at, Some(1_000)).unwrap();
    }

    /// Ticks every `TICK_MS` until the clock reads `at`, which is ticked last.
    pub(super) fn advance_to(&mut self, at: u64) {
        while self.now.get() + TICK_MS < at {
            let next = self.now.get() + TICK_MS;
            self.tick_at(next);
        }
        self.tick_at(at);
    }

    pub(super) fn advance(&mut self, ms: u64) {
        self.advance_to(self.now.get() + ms);
    }

    /// Presses `key`; the next tick hands it to the app.
    pub(super) fn press(&mut self, key: Key) {
        self.term.keys.push_back(Input::Key(key));
    }

    pub(super) fn row(&self, row: u16) -> String {
        self.term.screen.row_text(row)
    }

    /// Fails unless `row` holds `want`.
    #[track_caller]
    pub(super) fn sees(&self, row: u16, want: &str) {
        let got = self.row(row);
        let rows = [(row, format!("contains {want:?}"), got.clone())];
        let summary = format!("row {row} lacks {want:?}");
        assert!(got.contains(want), "{}", self.brief(&summary, &rows));
    }

    /// Fails unless a label row of the picture (between the bars) holds `want`, or a label's
    /// first line holds the words of `want` up to some space and the line under it starts, in
    /// the same column, with the rest: a label that does not fit its slot goes on two lines.
    #[track_caller]
    pub(super) fn shows(&self, want: &str) {
        let texts: Vec<String> = (0..ROWS).map(|r| self.row(r)).collect();
        let on_one = (1..ROWS - 3).any(|r| texts[usize::from(r)].contains(want));
        let on_two = want
            .char_indices()
            .filter(|&(_, c)| c == ' ')
            .any(|(i, _)| {
                let (head, tail) = want.split_at(i);
                (1..ROWS - 4).any(|r| {
                    let a = columns_of(&texts[usize::from(r)], head);
                    let b = columns_of(&texts[usize::from(r) + 1], tail.trim_start());
                    a.iter().any(|col| b.contains(col))
                })
            });
        let rows: Vec<_> = (1..ROWS - 3)
            .map(|r| (r, format!("contains {want:?}"), self.row(r)))
            .filter(|(_, _, got)| !got.is_empty())
            .collect();
        let summary = format!("no label row holds {want:?}");
        assert!(on_one || on_two, "{}", self.brief(&summary, &rows));
    }

    /// A failure message for the rows that differ at the current tick.
    pub(super) fn brief(&self, summary: &str, rows: &[(u16, String, String)]) -> String {
        let tick = (self.now.get() - start()) / TICK_MS;
        let verbose = std::env::var("E2E_VERBOSE").is_ok_and(|v| v == "1");
        report(summary, rows, tick, &self.shown(), verbose)
    }

    /// The whole screen, for `E2E_VERBOSE=1`.
    fn shown(&self) -> String {
        (0..self.size.1).map(|r| self.row(r) + "\n").collect()
    }
}
