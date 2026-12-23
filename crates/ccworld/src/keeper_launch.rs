//! Opening the keeper: what is done before a launch, which is writing the built-in files,
//! handing a safe keeper its instructions, clearing saved approvals, writing the settings file
//! and naming the program.
//!
//! Must not know: which terminal this is or how it is commanded, what the hook commands do,
//! or how the keeper is drawn.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::ffi::OsString;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use ccworld_term::{Outcome, Reason, TabProgram, TabRequest, find_program};

use crate::claude::compact::read_settings;
use crate::claude::sessions::read_sessions;
use crate::claude::settings_gen::run_record::prepare;
use crate::claude::settings_gen::{Profile, generate};
use crate::keeper_adopt;
use crate::keeper_profile::{SHIPPED_INSTRUCTIONS, builtin_profile, install};
use crate::paths::Paths;
use crate::procs::probe_starts;
use crate::sys::{ensure_private_dir, read_capped, spawn_detached, write_atomic};

mod hook_commands;
mod launcher;
#[cfg(test)]
mod tests;

pub use hook_commands::commands;
pub use launcher::{FocusFn, Launcher, TabFn};

/// The user variable that marks the keeper's tab, which also names its launch record in the
/// state directory.
pub const MARK: &str = "ccworld_keeper";

/// How long after a start of a profile's command another is refused. A press before the
/// command's keeper has written its session file would otherwise start it again, and a held key
/// would start it at every repeat; long enough for a command to open its tab, short enough to
/// try again at once when it failed (docs/decisions/0061).
pub const COMMAND_WINDOW_MS: u64 = 10_000;

/// The settings file the keeper is started with, in the state directory.
const SETTINGS: &str = "keeper-settings.json";

/// The variables of ccworld's own environment the keeper's tab is given as they are, since a
/// new tab has the terminal's: where programs are, and where Claude Code and ccworld keep
/// their configuration.
const PASSED_ON: [&str; 4] = [
    "PATH",
    "CLAUDE_CONFIG_DIR",
    "CCWORLD_CONFIG_DIR",
    "XDG_CONFIG_HOME",
];

/// Where the keeper's hooks look for ccworld's state. The tab is given the directory this
/// ccworld resolved, however it did: a hook that looked elsewhere would find no record of
/// this run and honour no saved approval.
const STATE_DIR: &str = "CCWORLD_STATE_DIR";

/// The file in the keeper's directory that holds its instructions.
const INSTRUCTIONS: &str = "CLAUDE.md";

/// The built-in keeper's skills, which a safe launch hands over with its instructions.
const SKILLS: [&str; 3] = [
    ".claude/skills/brief/SKILL.md",
    ".claude/skills/relay/SKILL.md",
    ".claude/skills/usage/SKILL.md",
];

/// The most bytes of one such file: it travels as an argument of the launch.
const MAX_TEXT: u64 = 32 << 10;

/// The most bytes of the joined addition, flag and all. A launch reaches the terminal as one
/// message of limited size, and this leaves room in it for escaping, the other arguments and
/// the environment.
const MAX_APPEND: usize = 48 << 10;

/// The flag that adds text to the system prompt.
const APPEND: &str = "--append-system-prompt";

/// What an attempt to open the keeper came to.
pub type Answer = Result<Outcome, Reason>;

/// Focuses or opens a tab; [`ccworld_term::open_or_focus`] is the real one.
pub type OpenTab<'a> = &'a dyn Fn(
    &TabRequest,
    &mut dyn FnMut() -> Result<TabProgram, String>,
) -> Result<Outcome, Reason>;

/// Focuses the tab that carries the mark and does nothing else;
/// [`ccworld_term::focus_marked`] is the real one.
pub type FocusTab<'a> = &'a dyn Fn(&TabRequest) -> Result<Outcome, Reason>;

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
    /// The running ccworld, which the keeper's hooks run.
    pub exe: &'a Path,
    /// Focuses or opens the tab.
    pub open_tab: OpenTab<'a>,
    /// Focuses the tab of a keeper that runs outside ccworld.
    pub focus_tab: FocusTab<'a>,
    /// When a profile command was last started, in milliseconds; shared by every press.
    pub command_start: &'a Mutex<Option<u64>>,
}

impl Keeper<'_> {
    /// Focuses the keeper's tab if its session is alive, else starts `claude` as `profile`
    /// says in a new one.
    ///
    /// A profile whose `session_file` names a live session (docs/decisions/0060) is the
    /// exception: that keeper runs outside ccworld, so only the tab that carries the mark is
    /// focused, with a plain refusal when none does, and nothing is started, written or read
    /// but the file and the session directory.
    ///
    /// A launch first removes a saved approval this ccworld run has not cleared; with safety
    /// on, nothing is launched if that fails. Focusing does none of this, so a profile changed
    /// since the keeper started applies from its next start. A safe launch gives the
    /// instructions in the profile's directory as appended system prompt (docs/decisions/0035),
    /// and takes the status line and voice settings from the user's Claude Code settings as they
    /// are at that moment (docs/decisions/0044).
    /// `profile` comes from [`PrefsFile::keeper`](crate::prefs::PrefsFile::keeper) over
    /// [`builtin_profile`].
    pub fn open_or_focus(&self, profile: &Profile, now_ms: u64) -> Result<Outcome, Reason> {
        let state_dir = &self.paths.state_dir;
        let adopted = self.adopted(profile, now_ms)?;
        let request = TabRequest {
            env: self.env,
            own_uid: self.uid,
            state_dir,
            mark: MARK,
        };
        if adopted {
            return (self.focus_tab)(&request).map_err(|why| match why {
                Reason::Unmarked(mark) => Reason::Refused(format!(
                    "the keeper runs outside ccworld, and no tab carries the {mark} mark"
                )),
                other => other,
            });
        }
        // Whatever the settings say about a command is final: a command that cannot be used is
        // refused here and never replaced by a launch of ccworld's own.
        if let Some(command) = &profile.command {
            let words = command.as_ref().map_err(|why| {
                Reason::Refused(format!("keeper command in settings is invalid: {why}"))
            })?;
            return self.run_command(&profile.directory, words, now_ms);
        }
        ensure_private_dir(state_dir, self.uid)
            .map_err(|e| Reason::Refused(format!("will not use the state directory: {e}")))?;
        (self.open_tab)(&request, &mut || self.program(profile, now_ms))
    }

    /// Runs the profile's `command` once, detached, in `directory`: an absolute program as it
    /// is, any other found as `claude` is, on PATH, and its arguments exactly as the profile
    /// gives them. Nothing else is read, written or started. A second run is refused for
    /// [`COMMAND_WINDOW_MS`] after a start, so a held key starts one process.
    fn run_command(
        &self,
        directory: &Path,
        command: &[String],
        now_ms: u64,
    ) -> Result<Outcome, Reason> {
        let refuse = |why: String| Reason::Refused(why);
        let (name, args) = command
            .split_first()
            .ok_or_else(|| refuse("the keeper's command is empty".to_string()))?;
        // The built-in directory is the profile's whenever no `dir` is set, and holds the
        // built-in keeper's files once that has run: a command is not to run in it.
        if same_directory(directory, &builtin_profile(self.paths).directory) {
            return Err(refuse(
                "the keeper's directory is ccworld's own: set \"dir\" in the settings".to_string(),
            ));
        }
        let mut started = self
            .command_start
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = started.filter(|at| now_ms.abs_diff(*at) < COMMAND_WINDOW_MS) {
            let wait = (COMMAND_WINDOW_MS - now_ms.abs_diff(at)).div_ceil(1000);
            return Err(refuse(format!(
                "keeper command already started: another start in {wait} s"
            )));
        }
        let program = if Path::new(name).is_absolute() {
            Some(PathBuf::from(name)).filter(|p| p.is_file())
        } else {
            let path = self.env.get("PATH").map(String::as_str);
            find_program(name, path, &|p| p.is_file())
        }
        .ok_or_else(|| refuse(format!("{name} was not found on PATH")))?;
        if !(directory.is_absolute() && directory.is_dir()) {
            let shown = directory.display();
            return Err(refuse(format!(
                "the keeper's directory does not exist: {shown}: set \"dir\" in the settings"
            )));
        }
        spawn_detached(&program, args, directory, self.env)
            .map_err(|e| refuse(format!("cannot run {name}: {e}")))?;
        *started = Some(now_ms);
        Ok(Outcome::Opened)
    }

    /// Whether the session `profile` names in its `session_file` is alive now; `Err` when that
    /// cannot be told, because starting another keeper or the command could then be a second.
    fn adopted(&self, profile: &Profile, now_ms: u64) -> Result<bool, Reason> {
        let Some(file) = profile.session_file.as_deref() else {
            return Ok(false);
        };
        let path = self.env.get("PATH").map(String::as_str);
        let ps = find_program("ps", path, &|p| p.is_file());
        let sessions = read_sessions(&self.paths.sessions_dir());
        let secs = now_ms / 1000;
        keeper_adopt::running(file, &sessions, secs, self.proc_exists, ps.as_deref())
            .map(|pid| pid.is_some())
            .map_err(|_| {
                Reason::Refused(
                    "cannot tell whether the keeper named by session_file runs: ps failed"
                        .to_string(),
                )
            })
    }

    /// What to start, with everything a launch needs done; `Err` in plain words.
    fn program(&self, profile: &Profile, now_ms: u64) -> Result<TabProgram, String> {
        let path = self.env.get("PATH").map(String::as_str);
        let program = |name| find_program(name, path, &|p| p.is_file());
        let claude = program("claude").ok_or("claude was not found on PATH")?;
        let directory = &profile.directory;
        install(profile, self.paths, self.uid)
            .map_err(|e| format!("cannot write the keeper's files: {e}"))?;
        // The terminal would start the tab somewhere else, and the approval would be saved
        // where nothing looks for it.
        if !(directory.is_absolute() && directory.is_dir()) {
            let shown = directory.display();
            return Err(format!("the keeper's directory does not exist: {shown}"));
        }
        let hooks = commands(self.exe, directory)?;
        let mut told = profile.clone();
        let mut user = None;
        if profile.safety {
            user = read_settings(&self.paths.settings_file());
            let builtin = *directory == builtin_profile(self.paths).directory;
            let text = instructions(directory, builtin)?;
            told.extra_args = appended(&profile.extra_args, text)?;
        }
        let launch =
            generate(&told, &hooks, user.as_ref()).map_err(|refused| refused.to_string())?;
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
        let mut env: Vec<(String, String)> = PASSED_ON
            .iter()
            .filter_map(|&name| Some((name.to_string(), self.env.get(name)?.clone())))
            .collect();
        let state = state_dir
            .to_str()
            .ok_or("the state directory's path is not UTF-8")?;
        env.push((STATE_DIR.to_string(), state.to_string()));
        Ok(TabProgram {
            session,
            program: claude,
            args,
            directory: directory.clone(),
            env,
        })
    }
}

/// What a safe keeper started in `directory` is told: its instructions, and for the built-in
/// one its skills. Instructions that are missing or blank are the shipped ones, and a missing
/// skill is left out. A file that is there and cannot be read is an `Err` in plain words.
fn instructions(directory: &Path, builtin: bool) -> Result<String, String> {
    let skills: &[&str] = if builtin { &SKILLS } else { &[] };
    let mut texts = Vec::new();
    for name in std::iter::once(&INSTRUCTIONS).chain(skills) {
        let file = directory.join(name);
        let unread = || format!("cannot read {}", file.display());
        let found = read_capped(&file, MAX_TEXT).map_err(|_| unread())?;
        if found.is_none() && file.symlink_metadata().is_ok() {
            return Err(unread());
        }
        if *name == INSTRUCTIONS {
            let own = found.filter(|text| !text.trim().is_empty());
            texts.push(own.unwrap_or_else(|| SHIPPED_INSTRUCTIONS.to_string()));
        } else {
            texts.extend(found);
        }
    }
    Ok(texts.join("\n\n"))
}

/// `args` with `text` and every system prompt addition of theirs joined into one, at the end:
/// of two flags Claude Code would keep only the last. A flag without a value stays, to be
/// refused. The `=` form takes a text that starts with `-`. `Err` in plain words if the joined
/// argument is over [`MAX_APPEND`].
fn appended(args: &[String], mut text: String) -> Result<Vec<String>, String> {
    let mut kept = Vec::new();
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.next() {
        let value = if arg == APPEND {
            rest.next_if(|next| !next.starts_with('-'))
                .map(String::as_str)
        } else {
            arg.strip_prefix(APPEND).and_then(|a| a.strip_prefix('='))
        };
        match value {
            Some(value) => {
                text.push_str("\n\n");
                text.push_str(value);
            }
            None => kept.push(arg.clone()),
        }
    }
    let joined = format!("{APPEND}={text}");
    if joined.len() > MAX_APPEND {
        let kib = MAX_APPEND >> 10;
        return Err(format!(
            "the keeper's instructions and {APPEND} come to over {kib} KiB"
        ));
    }
    kept.push(joined);
    Ok(kept)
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

/// Whether `a` and `b` are the same directory: the same path, or two spellings of one place on
/// disk (a symlink, or a `..`). Two that cannot both be resolved are the same only as written.
fn same_directory(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(x), Ok(y)) if x == y
        )
}
