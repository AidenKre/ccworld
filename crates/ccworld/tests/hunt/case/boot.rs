//! Starts the app on a world's files: the first time, and again when a step restarts ccworld
//! mid-run (spec R17: it replays the event files and transcripts and finds the sessions as
//! they were).
//!
//! Must not know: how steps are drawn, or what the rules mean.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;

use ccworld::app::run::TICK_MS;
use ccworld::app::slow::Slow;
use ccworld::app::sources::{Probe, Sources};
use ccworld::app::state::{App, AppParts};
use ccworld::model::fleet::Fleet;
use ccworld::model::notify::Notifier;
use ccworld::names_file::NamesFile;
use ccworld::paths::Paths;
use ccworld::prefs::PrefsFile;
use ccworld_term::{Caps, Terminal};

use super::{Case, start, zone};
use crate::rules::Watch;
use crate::term::HuntTerm;

/// What the run changes while the app lives, and a new app must see the same of.
pub(super) struct Shared {
    /// Pids the probe no longer finds.
    pub(super) dead: Rc<RefCell<BTreeSet<u32>>>,
    /// Which script the `date` command follows.
    pub(super) zone: Rc<Cell<u8>>,
    /// The run's clock as the `date` script sees it.
    pub(super) clock: Rc<Cell<u64>>,
}

/// An app, its sources, the terminal it draws on and the watch over that terminal, started at
/// `now` on the files under `paths` in a window of `size`.
pub(super) fn world(
    paths: &Paths,
    shared: &Shared,
    caps: Caps,
    size: (u16, u16),
    now: u64,
) -> (Sources, App, HuntTerm, Watch) {
    let born = start() - 60_000;
    let gone = Rc::clone(&shared.dead);
    let probe: Probe = Box::new(move |pids, _| {
        let gone = gone.borrow();
        let alive = pids.iter().filter(|p| !gone.contains(p));
        Some(alive.map(|&p| (p, born / 1000)).collect())
    });
    let date = {
        let (zone, clock) = (Rc::clone(&shared.zone), Rc::clone(&shared.clock));
        Box::new(move |args: &[&str]| zone::answer(zone.get(), clock.get(), args))
    };
    let uid = fs::metadata(&paths.home).map_or(0, |m| m.uid());
    let sources = Sources::new(paths.clone(), probe, true, Slow::new(paths.clone(), uid));
    let names = NamesFile::load(paths.names_file());
    let app = App::new(AppParts {
        fleet: Fleet::new(names.all(), now),
        names,
        notifier: Notifier::new(now),
        started_ms: now,
        date,
        prefs: PrefsFile::load(paths.prefs_file()),
        uid,
        home: String::new(),
    });
    let mut term = HuntTerm::new(size.0, size.1);
    term.set_caps(caps);
    let mut watch = Watch::in_window(size.0, size.1, TICK_MS);
    watch.set_caps(caps);
    (sources, app, term, watch)
}

impl Case {
    /// ccworld ends and starts again over the same files: the terminal is given back first, which
    /// rule 8 checks, then a new app, sources, terminal and watch begin at the run's clock.
    pub(super) fn restart(&mut self) -> Result<(), String> {
        self.finish()?;
        let size = Terminal::size(&self.term);
        let shared = Shared {
            dead: Rc::clone(&self.dead),
            zone: Rc::clone(&self.zone),
            clock: Rc::clone(&self.clock),
        };
        (self.sources, self.app, self.term, self.watch) =
            world(&self.paths, &shared, self.caps, size, self.now);
        self.fed = 0;
        self.over = false;
        Ok(())
    }
}
