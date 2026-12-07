//! Opening the keeper: the built-in profile's directory, and what is done before a launch,
//! which is clearing saved approvals, writing the settings file and naming the program.
//!
//! Must not know: which terminal this is or how it is commanded, what the hook commands do,
//! or how the keeper is drawn.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::hash::{BuildHasher, Hasher};

use ccworld_term::{Outcome, Reason, TabProgram, TabRequest, find_program};

use crate::claude::settings_gen::run_record::prepare;
use crate::claude::settings_gen::{HookCommands, Profile, generate};
use crate::paths::Paths;
use crate::procs::probe_starts;
use crate::sys::{ensure_private_dir, write_atomic};

#[cfg(test)]
mod tests;

/// The user variable that marks the keeper's tab.
const MARK: &str = "ccworld_keeper";

/// The settings file the keeper is started with, in the state directory.
const SETTINGS: &str = "keeper-settings.json";

/// The variables of ccworld's own environment the keeper's tab is given, since a new tab
/// has the terminal's: where programs are, and where Claude Code and ccworld keep files.
const PASSED_ON: [&str; 6] = [
    "PATH",
    "CLAUDE_CONFIG_DIR",
    "CCWORLD_STATE_DIR",
    "CCWORLD_CONFIG_DIR",
    "XDG_STATE_HOME",
    "XDG_CONFIG_HOME",
];

/// The profile used for each field the settings file does not give: its directory is
/// `keeper` in ccworld's configuration directory (docs/decisions/0032).
pub fn builtin_profile(paths: &Paths) -> Profile {
    Profile::new(paths.config_dir.join("keeper"))
}

/// Focuses or opens a tab; [`ccworld_term::open_or_focus`] is the real one.
pub type OpenTab<'a> = &'a dyn Fn(
    &TabRequest,
    &mut dyn FnMut() -> Result<TabProgram, String>,
) -> Result<Outcome, Reason>;

/// What opening the keeper needs from the running ccworld.
pub struct Keeper<'a> {
    /// ccworld's directories.
    pub paths: &'a Paths,
    /// The process environment.
    pub env: &'a BTreeMap<String, String>,
    /// The user id this process runs as.
    pub uid: u32,
    /// Whether `/proc` answers process questions.
    pub proc_exists: bool,
    /// The commands of the keeper's hooks.
    pub hooks: &'a HookCommands,
    /// Focuses or opens the tab.
    pub open_tab: OpenTab<'a>,
}

impl Keeper<'_> {
    /// Focuses the keeper's tab if its session is alive, else starts `claude` as `profile`
    /// says in a new one.
    ///
    /// A launch first removes a saved approval this ccworld run has not cleared; with safety
    /// on, nothing is launched if that fails. Focusing does none of this, so a profile changed
    /// since the keeper started applies from its next start. `profile` comes from
    /// [`PrefsFile::keeper`](crate::prefs::PrefsFile::keeper) over [`builtin_profile`].
    pub fn open_or_focus(&self, profile: &Profile, now_ms: u64) -> Result<Outcome, Reason> {
        let state_dir = &self.paths.state_dir;
        ensure_private_dir(state_dir, self.uid)
            .map_err(|e| Reason::Refused(format!("will not use the state directory: {e}")))?;
        let request = TabRequest {
            env: self.env,
            own_uid: self.uid,
            state_dir,
            mark: MARK,
        };
        (self.open_tab)(&request, &mut || self.program(profile, now_ms))
    }

    /// What to start, with everything a launch needs done; `Err` in plain words.
    fn program(&self, profile: &Profile, now_ms: u64) -> Result<TabProgram, String> {
        let path = self.env.get("PATH").map(String::as_str);
        let program = |name| find_program(name, path, &|p| p.is_file());
        let claude = program("claude").ok_or("claude was not found on PATH")?;
        let directory = &profile.directory;
        if *directory == builtin_profile(self.paths).directory {
            ensure_private_dir(directory, self.uid)
                .map_err(|e| format!("cannot make the keeper's directory: {e}"))?;
        }
        // The terminal would start the tab somewhere else, and the approval would be saved
        // where nothing looks for it.
        if !(directory.is_absolute() && directory.is_dir()) {
            let shown = directory.display();
            return Err(format!("the keeper's directory does not exist: {shown}"));
        }
        let launch = generate(profile, self.hooks).map_err(|refused| refused.to_string())?;
        let (state_dir, ps) = (&self.paths.state_dir, program("ps"));
        let probe =
            |pids: &[u32], now_s| probe_starts(pids, now_s, self.proc_exists, ps.as_deref());
        let directories = std::slice::from_ref(directory);
        let prepared = prepare(state_dir, std::process::id(), directories, now_ms, &probe);
        if profile.safety {
            for rule in prepared.rules {
                rule.result.map_err(|e| {
                    let file = rule.file.display();
                    format!("cannot clear the saved approval in {file}: {e}")
                })?;
            }
        }
        let settings = state_dir.join(SETTINGS);
        write_atomic(&settings, launch.settings.as_bytes(), 0o600)
            .map_err(|e| format!("cannot write the keeper's settings: {e}"))?;
        let session = new_session_id();
        let mut args = launch.command_args(&settings);
        // Ahead of the profile's extra arguments, after which `--` would make it text.
        args.splice(2..2, ["--session-id", &session].map(OsString::from));
        let env = PASSED_ON
            .iter()
            .filter_map(|&name| Some((name.to_string(), self.env.get(name)?.clone())))
            .collect();
        Ok(TabProgram {
            session,
            program: claude,
            args,
            directory: directory.clone(),
            env,
        })
    }
}

/// A session id no other session has: a random UUID.
fn new_session_id() -> String {
    // Each `RandomState` has keys of its own, drawn from the system's randomness.
    let half = || RandomState::new().build_hasher().finish();
    uuid_v4(half(), half())
}

/// The version 4 UUID made of the bits of `high` and `low`, less the six that say what it is.
fn uuid_v4(high: u64, low: u64) -> String {
    let high = (high & 0xffff_ffff_ffff_0fff) + 0x4000;
    let low = (low & 0x3fff_ffff_ffff_ffff) + 0x8000_0000_0000_0000;
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        high >> 32,
        (high >> 16) & 0xffff,
        high & 0xffff,
        low >> 48,
        low & 0xffff_ffff_ffff
    )
}
