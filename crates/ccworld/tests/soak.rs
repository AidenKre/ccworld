//! Soak of the bounded structures: 1,000 sessions start, block, finish and end through the
//! hook, `Sources`, `Fleet`, `Notifier` and `NamesFile`, and after every 100 each structure is
//! sized by the live sessions (plus its stated cap), not by how many ever lived. Hermetic: a
//! directory under the target directory, fake processes, no terminal. Public API only.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ccworld::app::slow::Slow;
use ccworld::app::sources::{Probe, Sources};
use ccworld::bench::live::write_session;
use ccworld::clock::now_ms;
use ccworld::hook::{HookDirs, run_hook};
use ccworld::model::fleet::Fleet;
use ccworld::model::notify::{KEEP_KEYS, Notifier};
use ccworld::names_file::{KEEP_MS, NamesFile};
use ccworld::paths::Paths;

const SESSIONS: u32 = 1_000;
/// Sessions alive at once.
const WINDOW: u32 = 5;
const DAY_MS: u64 = 86_400_000;
const FIRST_PID: u32 = 50_000;

/// A scratch directory under the target directory, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> io::Result<Scratch> {
        let dir =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("soak-{}", std::process::id()));
        // A directory left by an earlier process with the same pid is stale.
        match fs::remove_dir_all(&dir) {
            Ok(()) | Err(_) => {}
        }
        fs::create_dir_all(&dir)?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        match fs::remove_dir_all(&self.0) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// Everything the loop of the app does between polls, over one synthetic home.
struct World {
    paths: Paths,
    uid: u32,
    alive: Rc<RefCell<BTreeMap<u32, u64>>>,
    sources: Sources,
    fleet: Fleet,
    notifier: Notifier,
    names: NamesFile,
    notices: usize,
    max_keys: usize,
}

impl World {
    fn new(root: &Path, started_ms: u64) -> io::Result<World> {
        let paths = Paths {
            home: root.to_path_buf(),
            claude_dir: root.join(".claude"),
            state_dir: root.join("state"),
        };
        for dir in [paths.events_dir(), paths.statusline_dir()] {
            DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        }
        let uid = fs::metadata(paths.events_dir())?.uid();
        let alive: Rc<RefCell<BTreeMap<u32, u64>>> = Rc::default();
        let seen = Rc::clone(&alive);
        let probe: Probe = Box::new(move |pids, _| {
            let alive = seen.borrow();
            pids.iter()
                .filter_map(|p| alive.get(p).map(|s| (*p, *s)))
                .collect()
        });
        let names = NamesFile::load(paths.names_file());
        Ok(World {
            sources: Sources::new(paths.clone(), probe, true, Slow::new(paths.clone())),
            fleet: Fleet::new(names.all(), started_ms),
            notifier: Notifier::new(started_ms),
            names,
            paths,
            uid,
            alive,
            notices: 0,
            max_keys: 0,
        })
    }

    /// Feeds one hook payload to the real hook, stamped `at_ms`.
    fn hook(&self, id: &str, event: &str, extra: &str, at_ms: u64) {
        let json = format!("{{\"session_id\":\"{id}\",\"hook_event_name\":\"{event}\"{extra}}}");
        let events = self.paths.events_dir();
        let statusline = self.paths.statusline_dir();
        let dirs = HookDirs {
            events: &events,
            statusline: &statusline,
            uid: self.uid,
        };
        run_hook(&mut json.as_bytes(), &dirs, at_ms);
    }

    /// One poll as `App::tick` makes it: sources, fleet, notifier, then the upkeep it does; names are saved once per hour in the app, here once per session.
    fn poll(&mut self, at_ms: u64, save: bool) -> io::Result<()> {
        let snap = self.sources.poll(at_ms);
        let transitions = self.fleet.update(&snap);
        let view = self.fleet.view(at_ms);
        self.notices += self.notifier.decide(&transitions, &view).len();
        let live = self.fleet.live_ids();
        self.notifier.prune(&live);
        self.max_keys = self.max_keys.max(self.notifier.keys_len());
        if save {
            self.names.touch_and_save(&live, at_ms)?;
        }
        Ok(())
    }

    fn start(&mut self, k: u32, at_ms: u64) -> io::Result<()> {
        let id = format!("soak-{k:04}");
        write_session(self.paths.home.as_path(), &id, FIRST_PID + k, 1024, at_ms)?;
        self.alive.borrow_mut().insert(FIRST_PID + k, at_ms / 1000);
        self.names.set(&id, Some("a name"), at_ms)
    }

    fn end(&mut self, k: u32, at_ms: u64) -> io::Result<()> {
        self.hook(&format!("soak-{k:04}"), "SessionEnd", "", at_ms);
        let file = self
            .paths
            .sessions_dir()
            .join(format!("{}.json", FIRST_PID + k));
        fs::remove_file(file)?;
        self.alive.borrow_mut().remove(&(FIRST_PID + k));
        Ok(())
    }

    /// Asserts every structure is sized by `WINDOW` live sessions and its own cap.
    fn assert_bounded(&self, after: u32) -> io::Result<()> {
        let live = WINDOW as usize;
        let (tails, readers) = self.sources.sizes();
        let on_disk = fs::read_dir(self.paths.events_dir())?.count();
        let note = format!("after {after} sessions");
        assert_eq!(self.fleet.live_ids().len(), live, "{note}");
        assert!(readers <= live, "transcript readers {readers}, {note}");
        assert!(tails <= live + 3, "event tails {tails}, {note}");
        assert!(on_disk <= live + 3, "event files {on_disk}, {note}");
        let keys = self.notifier.keys_len();
        assert!(keys <= live + KEEP_KEYS, "notifier keys {keys}, {note}");
        let recent = usize::try_from(KEEP_MS / DAY_MS).unwrap_or(0) + 1;
        let names = self.names.all().len();
        assert!(names <= live + recent, "names {names}, {note}");
        Ok(())
    }
}

#[test]
fn a_thousand_sessions_leave_every_structure_sized_by_the_live_ones() -> io::Result<()> {
    let scratch = Scratch::new()?;
    let t0 = now_ms();
    let mut world = World::new(&scratch.0, t0)?;
    for k in 0..SESSIONS {
        // A day passes per session, so names and files age the way they would over years.
        let now = t0 + u64::from(k) * DAY_MS;
        let id = format!("soak-{k:04}");
        world.start(k, now)?;
        world.hook(
            &id,
            "Notification",
            ",\"notification_type\":\"permission_prompt\"",
            now + 500,
        );
        world.poll(now + 1_000, false)?;
        world.poll(now + 2_000, false)?;
        world.hook(&id, "Stop", "", now + 3_000);
        world.poll(now + 3_500, false)?;
        if k >= WINDOW {
            world.end(k - WINDOW, now + 4_000)?;
        }
        world.poll(now + 5_000, true)?;
        if (k + 1) % 100 == 0 {
            world.assert_bounded(k + 1)?;
        }
    }
    assert_eq!(
        world.notices, SESSIONS as usize,
        "one notice per blocked session"
    );
    assert!(
        world.max_keys > KEEP_KEYS - 1,
        "the notifier saw {} keys, too few to test its cap",
        world.max_keys
    );
    assert!(
        world.names.all().len() > WINDOW as usize,
        "names must have been kept"
    );
    Ok(())
}
