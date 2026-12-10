//! The `App` a fleet run drives, wired from the paths and the environment: preferences, names,
//! the keeper's launcher and the token worker. `run_fleet` calls it once, after the terminal is
//! open.
//!
//! Must not know: the terminal, the debug log, or how a run ends.

use std::path::PathBuf;
use std::sync::Arc;

use super::{Ctx, program};
use crate::app::state::{App, AppParts};
use crate::clock::system_date;
use crate::keeper_launch::Launcher;
use crate::keeper_profile::{builtin_profile, install};
use crate::model::fleet::Fleet;
use crate::model::notify::Notifier;
use crate::names_file::NamesFile;
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::profile::Guard;
use crate::tokens::worker::Worker;

/// What a run is made of: the app, and the keeper directory whose approval the run looks for
/// when it marks itself as running.
pub(super) struct Built {
    /// The app, with its keeper launcher, token worker and, when profiling, its counters.
    pub app: App,
    /// The keeper's own directory, when it exists and the profile names no command.
    pub saved_in: Option<PathBuf>,
}

/// Builds the app for a run that began at `started` (milliseconds since the epoch).
pub(super) fn build(ctx: &Ctx, paths: &Paths, profiler: Option<&Guard>, started: u64) -> Built {
    let date = program(&ctx.env, "date");
    let prefs = PrefsFile::load(paths.prefs_file()).with_builtin(builtin_profile(paths));
    let profile = prefs.prefs().keeper;
    // Looked for before the files are written: a directory made only now holds no approval,
    // and looking for its rule file would climb into whatever holds it.
    // A profile with a command is left as it is: nothing of ccworld is written there or read.
    let own_command = profile.command.is_some();
    let saved_in = Some(profile.directory.clone()).filter(|d| !own_command && d.is_dir());
    let names = NamesFile::load(paths.names_file());
    // Nothing can be said about a failure over the fleet. A launch of the keeper tries again
    // and gives the reason.
    if !own_command {
        install(&profile, paths, ctx.uid).ok();
    }
    let launcher = Launcher {
        paths: paths.clone(),
        env: ctx.env.clone(),
        uid: ctx.uid,
        proc_exists: ctx.proc_exists,
        exe: ctx.exe.clone(),
        open_tab: ccworld_term::open_or_focus,
        focus_tab: ccworld_term::focus_marked,
        command_start: Arc::default(),
    };
    let tokens = Worker::new(paths.clone(), ctx.uid, date.clone()).start();
    let app = App::new(AppParts {
        fleet: Fleet::new(names.all(), started),
        names,
        notifier: Notifier::new(started),
        started_ms: started,
        date: Box::new(move |args| system_date(date.as_deref(), args)),
        prefs,
        uid: ctx.uid,
        home: paths.home.to_string_lossy().into_owned(),
    });
    let mut app = app.with_keeper(Box::new(move |profile, now| launcher.start(profile, now)));
    if let Some(profiler) = profiler {
        app = app.with_profile(profiler.counters());
    }
    Built {
        app: app.with_tokens(tokens),
        saved_in,
    }
}
