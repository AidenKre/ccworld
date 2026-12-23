//! Tests for the tick and the loop: a `FakeTerminal` behind a fake clock that each poll advances by its timeout, with sessions written by hand inside a `TempDir`.

mod countdown;
mod debug_log;
mod hidden;
mod keep;
mod keeper;
mod late;
mod notices;
mod polled;
mod profile;
mod redraw;
mod settings;
mod signal;
mod snow;
mod snow_pref;
mod usage;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::rc::Rc;

use ccworld_term::{Caps, Frame, Input, Key, Notification};

use super::*;
use crate::app::fake::FakeTerminal;
use crate::app::slow::Slow;
use crate::app::sources::Probe;
use crate::app::state::{AppParts, FLASH_MS};
use crate::claude::settings::install;
use crate::events::{EventLine, encode};
use crate::model::fleet::Fleet;
use crate::model::notify::{NoticeKind, Notifier};
use crate::model::types::{BlockReason, PlanLimit, Transition};
use crate::names_file::NamesFile;
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::testutil::TempDir;
use crate::ui::text::{LocalTime, notice_text, top_bar};

const START: u64 = 1_700_000_000_000;
const BORN: u64 = START - 60_000;

/// A `FakeTerminal` whose polls move a shared clock: by the whole timeout when nothing comes,
/// by half of it when input arrives early, plus any `lag` queued for that poll. With `answer`
/// set, every focus check is answered "nothing focused" by the next poll.
struct Term {
    fake: FakeTerminal,
    now: Rc<Cell<u64>>,
    lag: Vec<i64>,
    waits: Vec<u64>,
    answer: bool,
    presented_at: Vec<u64>,
    fail_present: bool,
    fail_notify: bool,
}

impl Terminal for Term {
    fn size(&self) -> (u16, u16) {
        self.fake.size()
    }
    fn caps(&self) -> Caps {
        self.fake.caps()
    }
    fn poll_input(&mut self, timeout: Duration) -> Vec<Input> {
        let batch = self.fake.poll_input(timeout);
        let ms = u64::try_from(timeout.as_millis()).unwrap();
        // The longest test polls about 700 times; a loop that stops ticking would otherwise
        // spin until the runner runs out of memory recording its waits.
        assert!(self.waits.len() < 10_000, "the loop spins without ticking");
        self.waits.push(ms);
        let step = if batch.is_empty() { ms } else { ms / 2 };
        let lag = if self.lag.is_empty() {
            0
        } else {
            self.lag.remove(0)
        };
        self.now
            .set((self.now.get() + step).saturating_add_signed(lag));
        batch
    }
    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        self.presented_at.push(self.now.get());
        if self.fail_present {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.fake.present(frame)
    }
    fn present_touched(&mut self, frame: &Frame, cells: &[(u16, u16)]) -> io::Result<()> {
        self.presented_at.push(self.now.get());
        self.fake.present_touched(frame, cells)
    }
    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        if self.fail_notify {
            return Err(io::ErrorKind::NotConnected.into());
        }
        self.fake.notify(n)
    }
    fn focus_session(&mut self, pid: u32) {
        self.fake.focus_session(pid);
    }
    fn request_focused(&mut self, pids: &[u32]) {
        self.fake.request_focused(pids);
        if self.answer {
            self.fake
                .inputs
                .push_back(vec![Input::Focused { pids: vec![] }]);
        }
    }
    fn request_visibility(&mut self) {
        self.fake.request_visibility();
    }
    fn last_present(&self) -> ccworld_term::PresentStats {
        ccworld_term::PresentStats {
            bytes: 700,
            cells: 9,
        }
    }
    fn remote_status(&self) -> Option<String> {
        self.fake.remote_status()
    }
    fn signalled(&self) -> Option<i32> {
        self.fake.signalled
    }
}

struct Rig {
    dir: TempDir,
    paths: Paths,
    now: Rc<Cell<u64>>,
}

fn rig(name: &str) -> Rig {
    let dir = TempDir::new(name);
    let home = dir.path().to_path_buf();
    std::os::unix::fs::DirBuilderExt::mode(fs::DirBuilder::new().recursive(true), 0o700)
        .create(home.join("state"))
        .unwrap();
    let paths = Paths {
        claude_dir: home.join(".claude"),
        state_dir: home.join("state"),
        config_dir: home.join("config"),
        home,
    };
    Rig {
        dir,
        paths,
        now: Rc::new(Cell::new(START)),
    }
}

impl Rig {
    fn session(&self, pid: u32, id: &str) {
        let text = format!(
            r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/srv/{id}","startedAt":{BORN},"status":"busy"}}"#
        );
        self.dir
            .write(&format!(".claude/sessions/{pid}.json"), &text);
    }

    fn event(&self, e: &EventLine) {
        let path = self
            .paths
            .events_dir()
            .join(format!("{}.jsonl", e.session_id));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        writeln!(f, "{}", encode(e).trim_end()).unwrap();
    }

    fn ev(&self, id: &str, ts_ms: u64, event: &str) {
        self.event(&EventLine {
            ts_ms,
            event: event.to_owned(),
            session_id: id.to_owned(),
            tool: Some("Bash".to_owned()),
            ..EventLine::default()
        });
    }

    fn hooks(&self) {
        let text = install(&ccworld_json::parse("{}").unwrap(), "/opt/ccworld", false)
            .value
            .to_pretty();
        self.dir.write(".claude/settings.json", &text);
    }

    fn sources(&self) -> Sources {
        let probe: Probe =
            Box::new(|pids, _| Some(pids.iter().map(|&p| (p, BORN / 1000)).collect()));
        let uid = fs::metadata(&self.paths.home).unwrap().uid();
        let slow = Slow::new(self.paths.clone(), uid);
        Sources::new(self.paths.clone(), probe, true, slow)
    }

    fn app_at(names: PathBuf) -> App {
        let prefs = PrefsFile::load(names.with_file_name("settings.json"));
        let names = NamesFile::load(names);
        let mut app = App::new(AppParts {
            fleet: Fleet::new(names.all(), START),
            names,
            notifier: Notifier::new(START),
            started_ms: START,
            date: Box::new(|_| None),
            prefs,
            uid: 0,
            home: String::new(),
        });
        // A fast snow adds waits and frames; the stories of the snow itself pick theirs.
        app.composer.set_snow(crate::world::snowfall::Snow::Off);
        app
    }

    fn app(&self) -> App {
        Rig::app_at(self.paths.names_file())
    }

    fn term(&self) -> Term {
        Term {
            fake: FakeTerminal {
                size: (200, 40),
                ..FakeTerminal::default()
            },
            now: Rc::clone(&self.now),
            lag: Vec::new(),
            waits: Vec::new(),
            answer: false,
            presented_at: Vec::new(),
            fail_present: false,
            fail_notify: false,
        }
    }

    fn run(&self, app: &mut App, src: &mut Sources, term: &mut Term, ticks: u64) -> io::Result<()> {
        let now = Rc::clone(&self.now);
        run(app, src, term, &move || now.get(), Some(ticks))
    }
}

fn row0(frame: &Frame) -> String {
    let text: String = (0..frame.cols())
        .filter_map(|c| match frame.get(c, 0)? {
            // The picture's own cells (blocks and octants) read as blanks.
            ccworld_term::Cell::Glyph { ch, .. } | ccworld_term::Cell::Scaled { ch, .. } => {
                let picture = matches!(ch, '\u{2580}'..='\u{259F}' | '\u{1CD00}'..='\u{1CDE5}');
                Some(if picture { ' ' } else { ch })
            }
            ccworld_term::Cell::Covered => None,
        })
        .collect();
    text.trim().to_owned()
}

fn activity(app: &App, id: &str, now: u64) -> Activity {
    let ships = app.fleet.view(now).ships;
    ships.into_iter().find(|s| s.id == id).unwrap().activity
}

fn held(pid: Option<u32>, n: u32, at: u64) -> (Notice, u64) {
    let notice = Notice {
        id: format!("ccw-{n}"),
        kind: NoticeKind::Blocked(BlockReason::Question),
        session_id: None,
        pid,
        since_ms: at,
    };
    (notice, at)
}

#[test]
fn three_ticks_present_three_frames_with_the_top_bar_on_row_0() {
    let r = rig("run-three");
    r.session(11, "a");
    r.hooks();
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    r.run(&mut app, &mut src, &mut term, 3).unwrap();
    assert_eq!(term.fake.frames.len(), 3);
    let view = app.fleet.view(START + 400);
    let bar: String = top_bar(&view, START + 400, LocalTime::utc())
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert!(bar.contains("1 session"), "{bar}");
    assert_eq!(row0(&term.fake.frames[2]), bar);
    assert_eq!(app.selection.get(), Some("a"));
}

/// A busy session "a" (pid 41) that asked for permission after ccworld started, ticked once.
fn blocked() -> (Rig, App, Sources, Term) {
    let r = rig("run-notice");
    r.session(41, "a");
    r.ev("a", START + 100, "PermissionRequest");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    assert_eq!(term.fake.focus_asks, [vec![41]]);
    assert_eq!(app.held.len(), 1);
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
    (r, app, src, term)
}

#[test]
fn a_notice_whose_window_is_not_focused_is_sent_with_its_words() {
    let (_r, mut app, mut src, mut term) = blocked();
    let notice = app.held[0].0.clone();
    app.handle(&Input::Focused { pids: vec![] }, &mut term, START + 300);
    app.tick(&mut src, &mut term, START + 400).unwrap();
    let view = app.fleet.view(START + 400);
    let (title, body) = notice_text(&notice, &view, (START + 400) / 1000, LocalTime::utc());
    assert_eq!(body, "permission: Bash");
    let want = Notification {
        id: "ccw-1700000000000-1".to_owned(),
        title,
        body,
    };
    assert_eq!(term.fake.notes, [want]);
    assert_eq!(app.held, Vec::new());
    assert_eq!(term.fake.focus_asks.len(), 1);
}

#[test]
fn a_notice_whose_window_is_focused_is_dropped() {
    let (_r, mut app, mut src, mut term) = blocked();
    app.handle(&Input::Focused { pids: vec![41] }, &mut term, START + 300);
    app.tick(&mut src, &mut term, START + 400).unwrap();
    app.tick(&mut src, &mut term, START + 2_000).unwrap();
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
    assert_eq!(app.held, Vec::new());
}

#[test]
fn an_unanswered_notice_is_sent_at_hold_ms_and_not_before() {
    let (_r, mut app, mut src, mut term) = blocked();
    app.tick(&mut src, &mut term, START + 200 + HOLD_MS - 1)
        .unwrap();
    assert_eq!(term.fake.notes, Vec::<Notification>::new());
    app.tick(&mut src, &mut term, START + 200 + HOLD_MS)
        .unwrap();
    assert_eq!(term.fake.notes.len(), 1);
    assert_eq!(app.held, Vec::new());
    assert_eq!(term.fake.focus_asks.len(), 1);
}

#[test]
fn held_notices_are_capped_by_sending_the_oldest() {
    let r = rig("run-cap");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.held = (0..=64).map(|n| held(Some(999), n, START)).collect();
    app.tick(&mut src, &mut term, START).unwrap();
    assert_eq!(app.held.len(), 64);
    let ids: Vec<&str> = term.fake.notes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["ccw-0"]);
    assert_eq!(app.held[0].0.id, "ccw-1");
}

#[test]
fn hold_sends_windowless_notices_at_once_and_releases_answered_ones() {
    let r = rig("run-hold");
    let mut app = r.app();
    let (plan, _) = held(None, 1, START);
    assert_eq!(
        app.hold(vec![plan.clone()], &BTreeSet::new(), START),
        [plan]
    );
    app.held = vec![held(Some(5), 2, START), held(Some(6), 3, START)];
    app.held.push(held(Some(7), 4, START));
    app.answered = BTreeSet::from([5, 6]);
    let sent = app.hold(Vec::new(), &BTreeSet::from([6]), START + 1);
    assert_eq!(sent, [held(Some(5), 2, START).0]);
    assert_eq!(app.held, [held(Some(7), 4, START)]);
    assert!(app.answered.is_empty());
}

#[test]
fn working_and_anchored_ships_never_ask_about_focus() {
    let r = rig("run-quiet");
    r.session(51, "w");
    r.session(52, "z");
    r.ev("z", START - 2_000_000, "Stop");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    r.run(&mut app, &mut src, &mut term, 300).unwrap();
    assert_eq!(r.now.get(), START + 299 * TICK_MS);
    assert_eq!(activity(&app, "w", r.now.get()), Activity::Working);
    let z = activity(&app, "z", r.now.get());
    assert!(matches!(z, Activity::Anchored { .. }), "{z:?}");
    assert_eq!(term.fake.focus_asks, Vec::<Vec<u32>>::new());
}

#[test]
fn a_done_ship_is_checked_once_a_second_and_a_focus_answer_anchors_it() {
    let r = rig("run-done");
    r.session(61, "d");
    r.ev("d", START + 100, "Stop");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.answer = true;
    r.run(&mut app, &mut src, &mut term, 300).unwrap();
    assert_eq!(term.fake.focus_asks, vec![vec![61]; 60]);
    assert_eq!(app.asked, std::collections::VecDeque::new());
    let now = r.now.get();
    assert!(matches!(activity(&app, "d", now), Activity::Done { .. }));
    app.handle(&Input::Focused { pids: vec![61] }, &mut term, now + 1);
    assert!(matches!(
        activity(&app, "d", now + 1),
        Activity::Done { .. }
    ));
    app.tick(&mut src, &mut term, now + 200).unwrap();
    let anchored = Activity::Anchored {
        since_ms: now + 200,
    };
    assert_eq!(activity(&app, "d", now + 200), anchored);
}

#[test]
fn after_an_answer_the_next_done_check_waits_a_second() {
    let r = rig("run-wait");
    r.session(61, "d");
    r.ev("d", START + 100, "Stop");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    app.handle(&Input::Focused { pids: vec![] }, &mut term, START + 100);
    app.tick(&mut src, &mut term, START + 200).unwrap();
    app.tick(&mut src, &mut term, START + FOCUS_POLL_MS - 1)
        .unwrap();
    assert_eq!(term.fake.focus_asks.len(), 1);
    app.tick(&mut src, &mut term, START + FOCUS_POLL_MS)
        .unwrap();
    assert_eq!(term.fake.focus_asks.len(), 2);
    assert_eq!(app.last_focus_ask_ms, Some(START + FOCUS_POLL_MS));
}

#[test]
fn ticks_fall_200_ms_apart_even_when_input_arrives_between_them() {
    let r = rig("run-apart");
    r.session(11, "a");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    for _ in 0..4 {
        term.fake.inputs.push_back(vec![Input::Key(Key::Char('x'))]);
    }
    r.run(&mut app, &mut src, &mut term, 5).unwrap();
    // The keys at 100 and 150 are drawn at once and the one at 175 by the tick, which stays put.
    let want = [0, 100, 150, 200, 400, 600, 800].map(|t| START + t);
    assert_eq!(term.presented_at, want);
}

#[test]
fn a_tick_that_fell_behind_restarts_the_count_from_now() {
    let r = rig("run-behind");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.lag = vec![0, 450];
    r.run(&mut app, &mut src, &mut term, 3).unwrap();
    assert_eq!(term.presented_at, [START, START + 650, START + 850]);
}

#[test]
fn q_stops_the_loop_before_max_ticks() {
    let r = rig("run-q");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.fake
        .inputs
        .extend([vec![], vec![], vec![Input::Key(Key::Char('q'))]]);
    r.run(&mut app, &mut src, &mut term, 100).unwrap();
    assert_eq!(term.fake.frames.len(), 2);
    assert!(app.quit_requested());
}

#[test]
fn a_frame_that_cannot_be_presented_ends_the_loop_with_the_error() {
    let r = rig("run-gone");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.fail_present = true;
    let err = r.run(&mut app, &mut src, &mut term, 100).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(term.presented_at, [START]);
}

#[test]
fn row_0_names_missing_hooks_and_the_remote_status() {
    let r = rig("run-words");
    r.session(11, "a");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    term.fake.remote = Some("x".to_owned());
    app.tick(&mut src, &mut term, START).unwrap();
    let row = row0(&term.fake.frames[0]);
    assert!(row.ends_with(&format!("x · {NO_HOOKS}")), "{row}");
    r.hooks();
    app.tick(&mut src, &mut term, START + 5_000).unwrap();
    let row = row0(&term.fake.frames[1]);
    assert!(row.ends_with(" x"), "{row}");
    assert!(!row.contains("no hooks"), "{row}");
    term.fake.remote = None;
    app.tick(&mut src, &mut term, START + 5_200).unwrap();
    assert!(row0(&term.fake.frames[2]).ends_with("need you"));
}
