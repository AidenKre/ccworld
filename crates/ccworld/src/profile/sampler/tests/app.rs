//! Tests that a run file says what the running app's token table and token worker were doing:
//! a real `App` records its frames into the rig's counters, and the sample the sampler then
//! writes is read back.

use super::*;
use crate::app::fake::FakeTerminal;
use crate::app::slow::Slow;
use crate::app::sources::{Probe, Sources};
use crate::app::state::{App, AppParts};
use crate::model::fleet::Fleet;
use crate::model::notify::Notifier;
use crate::names_file::NamesFile;
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::tokens::History;
use crate::tokens::ingest::Progress;
use crate::tokens::worker::slot::SlotSender;
use crate::tokens::worker::{Feed, Snapshot};
use ccworld_term::{Input, Key};

const START: u64 = 1_700_000_000_000;

/// An app that records into `rig`'s counters, with what it needs to tick.
struct Running {
    _home: TempDir,
    app: App,
    sources: Sources,
    term: FakeTerminal,
}

fn running(rig: &Rig, feed: Option<Feed>) -> Running {
    let home = TempDir::new("profile-sampler-app");
    let root = home.path().to_path_buf();
    let paths = Paths {
        claude_dir: root.join(".claude"),
        state_dir: root.join("state"),
        config_dir: root.join("config"),
        home: root,
    };
    let probe: Probe = Box::new(|_, _| Some(std::collections::BTreeMap::new()));
    let sources = Sources::new(paths.clone(), probe, true, Slow::new(paths.clone(), 0));
    let names = NamesFile::load(paths.names_file());
    let mut app = App::new(AppParts {
        fleet: Fleet::new(names.all(), START),
        names,
        notifier: Notifier::new(START),
        started_ms: START,
        date: Box::new(|_| None),
        prefs: PrefsFile::load(paths.prefs_file()),
        uid: 0,
        home: String::new(),
    })
    .with_profile(Arc::clone(&rig.counters));
    if let Some(feed) = feed {
        app = app.with_tokens(feed);
    }
    let term = FakeTerminal {
        size: (200, 40),
        ..FakeTerminal::default()
    };
    Running {
        _home: home,
        app,
        sources,
        term,
    }
}

impl Running {
    fn tick(&mut self) {
        self.app
            .tick(&mut self.sources, &mut self.term, START)
            .unwrap();
    }

    fn press(&mut self, key: Key) {
        self.app.handle(&Input::Key(key), &mut self.term, START);
    }
}

/// The token flags of the sample of second `second`, taken after one frame of `app`.
fn flags(rig: &mut Rig, app: &mut Running, second: u64) -> (bool, bool) {
    app.tick();
    rig.step_at(second);
    let samples = rig.of_kind("sample");
    let last = samples.last().unwrap();
    let flag = |name| last.get(name).and_then(Value::as_bool).unwrap();
    (flag("token_table"), flag("token_worker_busy"))
}

fn snapshot(progress: Progress) -> Snapshot {
    Snapshot {
        history: Arc::new(History::default()),
        progress,
        earliest_s: None,
    }
}

#[test]
fn the_run_file_says_the_token_table_is_open_only_while_it_is() {
    let mut rig = rig(Options::default());
    let mut app = running(&rig, None);
    assert_eq!(flags(&mut rig, &mut app, 1), (false, false));
    app.press(Key::Char('u'));
    assert!(app.app.usage_open());
    assert_eq!(flags(&mut rig, &mut app, 2), (true, false));
    app.press(Key::Esc);
    assert!(!app.app.usage_open());
    assert_eq!(flags(&mut rig, &mut app, 3), (false, false));
}

#[test]
fn the_run_file_says_the_token_worker_is_busy_while_it_reads() {
    let mut rig = rig(Options::default());
    let (send, feed): (SlotSender<Snapshot>, Feed) = Feed::from_sender();
    let mut app = running(&rig, Some(feed));
    // Started and not yet heard from: it is reading.
    assert_eq!(flags(&mut rig, &mut app, 1), (false, true));
    send.send(snapshot(Progress::Reading { done: 2, found: 5 }))
        .unwrap();
    assert_eq!(flags(&mut rig, &mut app, 2), (false, true));
    send.send(snapshot(Progress::Ready)).unwrap();
    assert_eq!(flags(&mut rig, &mut app, 3), (false, false));
    send.send(snapshot(Progress::NoData)).unwrap();
    assert_eq!(flags(&mut rig, &mut app, 4), (false, false));
    send.send(snapshot(Progress::Reading { done: 0, found: 1 }))
        .unwrap();
    app.press(Key::Char('u'));
    assert_eq!(flags(&mut rig, &mut app, 5), (true, true));
}
