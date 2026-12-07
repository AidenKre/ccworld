//! Soak of the bounded structures: 1,000 sessions start, block, finish and end through the
//! hook and the real `App` tick (`Sources`, `Fleet`, `Notifier`, `NamesFile`), and after every
//! 100 each structure is sized by the live sessions (plus its stated cap), not by how many ever
//! lived. Hermetic: a directory under the target directory, fake processes, a terminal that
//! only counts. Public API only.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use ccworld::app::slow::Slow;
use ccworld::app::sources::{Probe, Sources};
use ccworld::app::state::{App, AppParts};
use ccworld::bench::live::{NullTerminal, write_session};
use ccworld::claude::sessions::transcript_candidates;
use ccworld::clock::now_ms;
use ccworld::hook::{HookDirs, run_hook};
use ccworld::model::fleet::{Fleet, PENDING_IDS};
use ccworld::model::notify::{KEEP_KEYS, Notifier};
use ccworld::names_file::{KEEP_MS, NamesFile};
use ccworld::paths::Paths;
use ccworld::prefs::PrefsFile;
use ccworld_term::Terminal;

const SESSIONS: u32 = 1_000;
/// Sessions alive at once.
const WINDOW: u32 = 5;
const DAY_MS: u64 = 86_400_000;
/// Sessions that share a day; each synced names save costs milliseconds, and the app makes one
/// at most once an hour, so a day per session would be a thousand of them.
const PER_DAY: u32 = 5;
/// Milliseconds between the sessions of one day: ten minutes.
const GAP_MS: u64 = 600_000;
const FIRST_PID: u32 = 50_000;
/// Held notices never pass this (the app's cap).
const HELD_MAX: usize = 64;
/// Every this many sessions one is renamed; each rename is a synced write.
const RENAME_EVERY: u32 = 10;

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

/// The app, its sources and a counting terminal over one synthetic home.
struct World {
    paths: Paths,
    uid: u32,
    alive: Rc<RefCell<BTreeMap<u32, u64>>>,
    sources: Sources,
    app: App,
    term: NullTerminal,
    renames: NamesFile,
    max_keys: usize,
    max_held: usize,
}

impl World {
    fn new(root: &Path, started_ms: u64) -> io::Result<World> {
        let paths = Paths {
            home: root.to_path_buf(),
            claude_dir: root.join(".claude"),
            state_dir: root.join("state"),
            config_dir: root.join("config"),
        };
        for dir in [paths.events_dir(), paths.statusline_dir()] {
            DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        }
        let uid = fs::metadata(paths.events_dir())?.uid();
        let alive: Rc<RefCell<BTreeMap<u32, u64>>> = Rc::default();
        let seen = Rc::clone(&alive);
        let probe: Probe = Box::new(move |pids, _| {
            let alive = seen.borrow();
            Some(
                pids.iter()
                    .filter_map(|p| alive.get(p).map(|s| (*p, *s)))
                    .collect(),
            )
        });
        let names = NamesFile::load(paths.names_file());
        let app = App::new(AppParts {
            fleet: Fleet::new(names.all(), started_ms),
            names,
            notifier: Notifier::new(started_ms),
            started_ms,
            date: Box::new(|_| None),
            prefs: PrefsFile::load(paths.prefs_file()),
            uid,
            home: String::new(),
        });
        Ok(World {
            sources: Sources::new(paths.clone(), probe, true, Slow::new(paths.clone(), uid)),
            renames: NamesFile::load(paths.names_file()),
            app,
            term: NullTerminal::new(40, 12),
            paths,
            uid,
            alive,
            max_keys: 0,
            max_held: 0,
        })
    }

    /// Feeds one hook payload to the real hook, stamped `at_ms`.
    fn hook(&self, id: &str, event: &str, extra: &str, at_ms: u64) {
        let json = format!("{{\"session_id\":\"{id}\",\"hook_event_name\":\"{event}\"{extra}}}");
        let events = self.paths.events_dir();
        let statusline = self.paths.statusline_dir();
        let sessions = self.paths.sessions_dir();
        let dirs = HookDirs {
            events: &events,
            statusline: &statusline,
            sessions: &sessions,
            uid: self.uid,
        };
        run_hook(&mut json.as_bytes(), &dirs, at_ms);
    }

    /// One tick of the real app, then the terminal's answers fed back to it.
    fn tick(&mut self, at_ms: u64) -> io::Result<()> {
        self.app.tick(&mut self.sources, &mut self.term, at_ms)?;
        for input in self.term.poll_input(Duration::ZERO) {
            self.app.handle(&input, &mut self.term, at_ms);
        }
        let (_, held, _, _, keys) = self.app.sizes();
        self.max_keys = self.max_keys.max(keys);
        self.max_held = self.max_held.max(held);
        Ok(())
    }

    fn start(&mut self, k: u32, at_ms: u64) -> io::Result<()> {
        let id = format!("soak-{k:04}");
        write_session(&self.paths.home, &id, FIRST_PID + k, 256, at_ms)?;
        self.alive.borrow_mut().insert(FIRST_PID + k, at_ms / 1000);
        if k.is_multiple_of(RENAME_EVERY) {
            self.renames.set(&id, Some("a name"), at_ms)?;
        }
        let cwd = format!("/work/{id}");
        let log = transcript_candidates(&self.paths.projects_dir(), Path::new(&cwd), &id);
        let extra = format!(
            ",\"notification_type\":\"permission_prompt\",\"transcript_path\":\"{}\"",
            log[0].display()
        );
        self.hook(&id, "Notification", &extra, at_ms + 500);
        Ok(())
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
        let note = format!("after {after} sessions");
        let (now_live, held, asked, pending, keys) = self.app.sizes();
        let (tails, readers) = self.sources.sizes();
        let (hook_paths, points) = self.sources.cache_sizes();
        let on_disk = fs::read_dir(self.paths.events_dir())?.count();
        assert_eq!(now_live, live, "{note}");
        assert!(readers <= live, "transcript readers {readers}, {note}");
        assert_eq!(hook_paths, live, "hook paths, {note}");
        // Recomputed on the first tick of a step, while the session about to end is still live.
        assert!(points <= live + 1, "points {points}, {note}");
        assert!(tails <= live + 3, "event tails {tails}, {note}");
        assert!(on_disk <= live + 3, "event files {on_disk}, {note}");
        assert!(held <= HELD_MAX, "held notices {held}, {note}");
        assert!(asked <= HELD_MAX, "focus checks remembered {asked}, {note}");
        assert!(pending <= PENDING_IDS, "pending ids {pending}, {note}");
        // The app prunes once a minute, so the keys of the step being run may not be pruned yet.
        assert!(keys <= live + KEEP_KEYS + 2, "notifier keys {keys}, {note}");
        let recent = usize::try_from(KEEP_MS / DAY_MS).unwrap_or(0) + 1;
        let names = NamesFile::load(self.paths.names_file()).all().len();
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
        // Days pass, so names and files age the way they would over years.
        let now = t0 + u64::from(k / PER_DAY) * DAY_MS + u64::from(k % PER_DAY) * GAP_MS;
        world.start(k, now)?;
        world.tick(now + 1_000)?;
        world.tick(now + 2_000)?;
        world.hook(&format!("soak-{k:04}"), "Stop", "", now + 3_000);
        world.tick(now + 3_500)?;
        if k >= WINDOW {
            world.end(k - WINDOW, now + 4_000)?;
        }
        world.tick(now + 5_000)?;
        if (k + 1).is_multiple_of(100) {
            world.assert_bounded(k + 1)?;
        }
    }
    assert_eq!(
        world.term.notices(),
        u64::from(SESSIONS),
        "one notice per blocked session"
    );
    assert!(
        world.max_keys >= KEEP_KEYS,
        "the notifier saw {} keys, too few to test its cap",
        world.max_keys
    );
    assert!(world.max_held > 0, "no notice was ever held");
    let names = NamesFile::load(world.paths.names_file()).all().len();
    assert!(names > 0, "names must have been kept");
    Ok(())
}
