//! Runs a `Command` with `run_command(cmd, &mut Ctx)`. With `main.rs`, the only reader of the
//! real environment, arguments, clock, stdio, tty-ness and uid: `main.rs` gathers those into
//! a `Ctx`, and every branch below is tested in-process.
//!
//! Must not know: rendering.

use std::collections::BTreeMap;
use std::io::{self, BufReader, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use ccworld_term::{OpenArgs, Terminal, find_program};

use crate::app::run::run;
use crate::app::slow::Slow;
use crate::app::sources::{Probe, Sources};
use crate::app::state::{App, AppParts};
use crate::bench::live::{LiveSpec, run_live};
use crate::bench::run_bench;
use crate::claude::settings::valid_exe;
use crate::claude::settings_gen::rules::rule_file;
use crate::claude::settings_gen::run_record::{prepare, quit};
use crate::cli::{Command, KeeperHook, USAGE, keeper_hook, parse};
use crate::clock::system_date;
use crate::debug;
use crate::hook::{HookDirs, MAX_DRAIN, keeper, run_hook};
use crate::keeper_launch::Launcher;
use crate::keeper_profile::{builtin_profile, install};
use crate::model::fleet::Fleet;
use crate::model::notify::Notifier;
use crate::names_file::NamesFile;
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::procs::probe_starts;
use crate::setup::{SetupArgs, SetupEnv, run_setup};
use crate::statusline::{Original, run_statusline};
use crate::sys::ensure_private_dir;
use crate::tokens::worker::Worker;

/// Opens the terminal; `main.rs` passes `ccworld_term::open`, tests pass a fake.
pub type OpenFn<'a> = &'a dyn Fn(&OpenArgs) -> io::Result<Box<dyn Terminal>>;

/// The most bytes of a status line payload read from standard input and handed on. Bytes
/// past it are read and dropped, so the writer never meets a broken pipe; the original
/// command gets only the first `MAX_STATUSLINE_INPUT`.
const MAX_STATUSLINE_INPUT: u64 = MAX_DRAIN;

/// Everything a command needs from the real world, gathered by `main.rs`.
pub struct Ctx<'a> {
    /// The process environment.
    pub env: BTreeMap<String, String>,
    /// Standard input.
    pub stdin: &'a mut dyn Read,
    /// Standard output.
    pub stdout: &'a mut dyn Write,
    /// Standard error.
    pub stderr: &'a mut dyn Write,
    /// Milliseconds since the epoch.
    pub now_ms: &'a dyn Fn() -> u64,
    /// The running binary, written into Claude's settings by `setup`.
    pub exe: PathBuf,
    /// The user id this process runs as.
    pub uid: u32,
    /// Whether standard input is a terminal.
    pub stdin_tty: bool,
    /// Whether standard output is a terminal.
    pub stdout_tty: bool,
    /// Whether `/proc` answers process questions.
    pub proc_exists: bool,
    /// Opens the terminal for `Command::Run`.
    pub open: OpenFn<'a>,
    /// Ends the process as the given signal number would, once the terminal is back; it
    /// returns only if that fails. `main.rs` passes `ccworld_term::end_by_signal`.
    pub end_by_signal: &'a dyn Fn(i32),
}

/// Parses `args` (without the program name) and runs the command; returns the exit status.
/// A parse error goes to standard error with the usage text and gives 2. `hook` and
/// `keeper-hook` are the exceptions: whatever follows them, they give 0, because status 2
/// would block Claude Code.
pub fn run_args(args: &[String], ctx: &mut Ctx) -> u8 {
    if args.first().is_some_and(|a| a == "hook") {
        return run_command(Command::Hook, ctx);
    }
    if let Some((first, rest)) = args.split_first()
        && first == "keeper-hook"
    {
        return run_command(Command::KeeperHook(keeper_hook(rest)), ctx);
    }
    match parse(args) {
        Ok(cmd) => run_command(cmd, ctx),
        Err(reason) => {
            say(ctx.stderr, &format!("ccworld: {reason}\n{USAGE}"));
            2
        }
    }
}

/// Runs `cmd` against `ctx` and returns the exit status. `Hook` and `KeeperHook` always
/// return 0; `Run` ends as the signal that stopped it would, or with 128 plus its number if
/// that fails.
pub fn run_command(cmd: Command, ctx: &mut Ctx) -> u8 {
    match cmd {
        Command::Version => {
            say(ctx.stdout, &version_line());
            0
        }
        Command::Help => usage(ctx),
        Command::Run { .. } if !(ctx.stdin_tty && ctx.stdout_tty) => usage(ctx),
        Command::Run { debug, profile } => run_fleet(ctx, debug, profile),
        Command::DebugPath => debug_cmd::path(ctx),
        Command::DebugTail { lines } => debug_cmd::tail(ctx, lines),
        Command::Hook => hook(ctx, &run_hook),
        Command::KeeperHook(which) => run_keeper_hook(ctx, &which),
        Command::Statusline { original } => statusline(ctx, original.as_deref()),
        Command::Setup { remove, yes } => setup(ctx, SetupArgs { remove, yes }),
        Command::Status => session_status(ctx),
        Command::Usage => usage_cmd::plan_usage(ctx),
        Command::Bench { frames, live_secs } => bench(ctx, frames, live_secs),
    }
}

/// `ccworld <version>`.
fn version_line() -> String {
    format!("ccworld {}", env!("CARGO_PKG_VERSION"))
}

/// Writes `text` and a newline; a closed stream is not worth a second failure.
fn say(out: &mut dyn Write, text: &str) {
    match writeln!(out, "{text}") {
        Ok(()) | Err(_) => {}
    }
}

/// The version line and the usage text.
fn usage(ctx: &mut Ctx) -> u8 {
    say(ctx.stdout, &format!("{}\n{USAGE}", version_line()));
    0
}

/// Writes `message` to standard error and returns 1.
fn fail(ctx: &mut Ctx, message: &str) -> u8 {
    say(ctx.stderr, message);
    1
}

/// Reads standard input to its end, up to `limit` bytes, and drops it, so the writer never
/// meets a broken pipe.
fn drain(stdin: &mut dyn Read, limit: u64) {
    match io::copy(&mut stdin.take(limit), &mut io::sink()) {
        Ok(_) | Err(_) => {}
    }
}

/// A reader that counts the bytes taken from it, so the hook's drain cap covers the step's
/// reads and the final drain together.
struct Counted<'a> {
    /// The reader being counted.
    inner: &'a mut dyn Read,
    /// Bytes returned so far.
    taken: u64,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.taken += n as u64;
        Ok(n)
    }
}

/// An exit code from a subcommand as a status byte.
fn status(code: i32) -> u8 {
    u8::try_from(code).unwrap_or(1)
}

/// The absolute path of `name` in the absolute entries of the environment's PATH, found once
/// when a command starts; `None` means running it fails (docs/decisions/0023).
fn program(env: &BTreeMap<String, String>, name: &str) -> Option<PathBuf> {
    find_program(name, env.get("PATH").map(String::as_str), &|p| p.is_file())
}

/// The system temp directory as the environment names it.
fn temp_dir(env: &BTreeMap<String, String>) -> PathBuf {
    env.get("TMPDIR")
        .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}

/// Records that this ccworld is running, which approvals the keeper saved depend on. On its
/// own thread, because finding the start time asks `ps` and the first frame must not wait.
///
/// A saved approval is removed from the rule file of `directory`, the keeper's if that exists,
/// and so again when ccworld quits. A directory chosen later is cleared when the keeper is
/// launched.
fn mark_running(
    state_dir: &Path,
    directory: Option<PathBuf>,
    proc_exists: bool,
    ps: Option<PathBuf>,
    now_ms: u64,
) -> JoinHandle<()> {
    let state_dir = state_dir.to_path_buf();
    thread::spawn(move || {
        let probe = |pids: &[u32], now_s| probe_starts(pids, now_s, proc_exists, ps.as_deref());
        let directories: Vec<PathBuf> = directory.into_iter().collect();
        let pid = std::process::id();
        prepare(&state_dir, pid, &directories, now_ms, &probe);
    })
}

/// Shows the fleet until the person quits, a signal arrives or a frame cannot be shown, with a
/// debug log if `debug_flag` or `CCWORLD_DEBUG` asks for one, and a profile if `profile_flag`
/// or `CCWORLD_PROFILE` does.
fn run_fleet(ctx: &mut Ctx, debug_flag: bool, profile_flag: bool) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    if let Err(e) = ensure_private_dir(&paths.state_dir, ctx.uid) {
        return fail(
            ctx,
            &format!("ccworld: will not use its state directory: {e}"),
        );
    }
    let debug_log = match debug_cmd::start(ctx, &paths, debug_flag) {
        Ok(log) => log,
        Err(reason) => return fail(ctx, &reason),
    };
    let profiler = match profile_cmd::start(ctx, &paths, profile_flag, debug_log.as_ref()) {
        Ok(profiler) => profiler,
        Err(reason) => {
            debug_cmd::end(debug_log, "the profiler could not be started");
            return fail(ctx, &reason);
        }
    };
    let args = OpenArgs {
        env: &ctx.env,
        own_uid: ctx.uid,
        stdin_tty: ctx.stdin_tty,
        stdout_tty: ctx.stdout_tty,
    };
    let mut term = match (ctx.open)(&args) {
        Ok(term) => term,
        Err(e) => {
            profile_cmd::end(profiler);
            debug_cmd::end(debug_log, "the terminal could not be opened");
            return fail(ctx, &format!("ccworld: {e}"));
        }
    };
    if let Some(log) = &debug_log {
        // After the hook `ccworld_term::open` installed, so a panic is written first and then
        // passed on to that one, which puts the screen back.
        debug::install_panic_hook(log.logger());
        let level = log.logger().level();
        debug_cmd::startup(log, &paths, term.as_ref(), level);
    }
    let started = (ctx.now_ms)();
    let date = program(&ctx.env, "date");
    let proc_exists = ctx.proc_exists;
    let prefs = PrefsFile::load(paths.prefs_file()).with_builtin(builtin_profile(&paths));
    let profile = prefs.prefs().keeper;
    // Looked for before the files are written: a directory made only now holds no approval,
    // and looking for its rule file would climb into whatever holds it.
    // A profile with a command is left as it is: nothing of ccworld is written there or read.
    let own_command = profile.command.is_some();
    let saved_in = Some(profile.directory.clone()).filter(|d| !own_command && d.is_dir());
    let state_dir = paths.state_dir.clone();
    let names = NamesFile::load(paths.names_file());
    // Nothing can be said about a failure over the fleet. A launch of the keeper tries again
    // and gives the reason.
    if !own_command {
        install(&profile, &paths, ctx.uid).ok();
    }
    let launcher = Launcher {
        paths: paths.clone(),
        env: ctx.env.clone(),
        uid: ctx.uid,
        proc_exists,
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
    if let Some(profiler) = &profiler {
        app = app.with_profile(profiler.counters());
    }
    app = app.with_tokens(tokens);
    let probe = liveness(ctx);
    let exe = valid_exe(&ctx.exe).unwrap_or_default();
    let slow = Slow::new(paths.clone(), ctx.uid).with_exe(exe);
    let mut sources = Sources::new(paths, probe, proc_exists, slow);
    // Started after the keeper's files are written: syncing them can take longer than the
    // deadline `ps` has, and the first frame is not to be behind them while it runs.
    let ps = program(&ctx.env, "ps");
    let marking = mark_running(&state_dir, saved_in, proc_exists, ps, started);
    let result = run(&mut app, &mut sources, term.as_mut(), ctx.now_ms, None);
    let signalled = term.signalled();
    // The terminal goes back to the person before anything is written to standard error. The
    // signal handlers stay registered, so a second signal still ends the process.
    drop(term);
    // Before a signal is passed on, which ends the process. A mark still being made is waited
    // for, so that it is not left behind.
    marking.join().ok();
    // An attempt to open the keeper records this run too, so it ends before the record goes.
    app.finish_keeper();
    app.finish_tokens();
    // A command may have been named since the approval was cleared; its directory is not opened.
    let keeper = app.prefs().keeper;
    let spare: Vec<PathBuf> = keeper
        .command
        .iter()
        .map(|_| rule_file(&keeper.directory))
        .collect();
    quit(&state_dir, std::process::id(), &spare);
    // The profiler ends first, so its last summary can still read the log's busy time.
    profile_cmd::end(profiler);
    // Before a signal ends the process, which would lose what is still queued.
    debug_cmd::end(debug_log, &debug_cmd::quit_reason(&result, signalled));
    match result {
        Err(e) => fail(ctx, &format!("ccworld: {e}")),
        Ok(()) => signalled.map_or(0, |signo| {
            (ctx.end_by_signal)(signo);
            status(128 + signo)
        }),
    }
}

/// Asks `/proc`, or else the `ps` on the environment's PATH, which processes exist.
fn liveness(ctx: &Ctx) -> Probe {
    let (proc_exists, ps) = (ctx.proc_exists, program(&ctx.env, "ps"));
    Box::new(move |pids, now_s| probe_starts(pids, now_s, proc_exists, ps.as_deref()))
}

/// Prints the live sessions and their state as one line of JSON.
fn session_status(ctx: &mut Ctx) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    match crate::status::report(&paths, ctx.uid, liveness(ctx), (ctx.now_ms)()) {
        Ok(line) => {
            say(ctx.stdout, &line);
            0
        }
        Err(reason) => fail(ctx, &format!("ccworld: {reason}")),
    }
}

/// Runs a hook's `work` so that nothing of it but its answer can reach the Claude session: a
/// panic is caught and not reported, and what `work` left of standard input is then read, so
/// that Claude Code does not meet a broken pipe. The answer is `None` after a panic.
fn silenced(
    stdin: &mut dyn Read,
    work: impl FnOnce(&mut dyn Read) -> Option<String>,
) -> Option<String> {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let mut stdin = Counted {
        inner: stdin,
        taken: 0,
    };
    let caught = panic::catch_unwind(AssertUnwindSafe(|| work(&mut stdin)));
    panic::set_hook(previous);
    let left = MAX_DRAIN.saturating_sub(stdin.taken);
    drain(&mut stdin, left);
    caught.ok().flatten()
}

/// Records one hook event through `step`; always 0, because anything else would show up in
/// the user's Claude session. A panic in `step` is caught and not reported.
fn hook(ctx: &mut Ctx, step: &dyn Fn(&mut dyn Read, &HookDirs, u64)) -> u8 {
    let now_ms = (ctx.now_ms)();
    silenced(&mut *ctx.stdin, |stdin| {
        let paths = Paths::from_env(&ctx.env)
            .filter(|p| ensure_private_dir(&p.state_dir, ctx.uid).is_ok())?;
        let (events, statusline) = (paths.events_dir(), paths.statusline_dir());
        let sessions = paths.sessions_dir();
        let dirs = HookDirs {
            events: &events,
            statusline: &statusline,
            sessions: &sessions,
            uid: ctx.uid,
        };
        step(stdin, &dirs, now_ms);
        None
    });
    0
}

/// Runs one of the keeper's hooks; always 0. Its answer, if it has one, is written once, after
/// everything that decides it has been done.
fn run_keeper_hook(ctx: &mut Ctx, which: &KeeperHook) -> u8 {
    let now_ms = (ctx.now_ms)();
    let (proc_exists, ps) = (ctx.proc_exists, program(&ctx.env, "ps"));
    let starts = move |pids: &[u32], now_s| probe_starts(pids, now_s, proc_exists, ps.as_deref());
    let answer = silenced(&mut *ctx.stdin, |stdin| {
        let paths = Paths::from_env(&ctx.env)?;
        let state = &paths.state_dir;
        match which {
            KeeperHook::Approval { directory } => {
                keeper::approval(stdin, state, ctx.uid, directory, now_ms, &starts)
                    .map(str::to_string)
            }
            KeeperHook::Status { directory } => {
                let date_path = program(&ctx.env, "date");
                let date = move |args: &[&str]| system_date(date_path.as_deref(), args);
                Some(keeper::status(
                    &paths,
                    ctx.uid,
                    directory.as_deref(),
                    Box::new(starts),
                    now_ms,
                    &date,
                ))
            }
            KeeperHook::Sent => {
                keeper::record_send(stdin, state, ctx.uid, now_ms);
                None
            }
            KeeperHook::Unknown => None,
        }
    });
    if let Some(answer) = answer {
        say(ctx.stdout, &answer);
    }
    0
}

/// Saves the usage in the payload and runs the user's own status line command on it; the
/// command's exit status is ours, and with no `original` it is 0. A payload over
/// `MAX_STATUSLINE_INPUT` reaches the command cut there, and what follows is read and dropped.
fn statusline(ctx: &mut Ctx, original: Option<&str>) -> u8 {
    let mut payload = Vec::new();
    // A payload that cannot be read is the same as an empty one to the original command.
    ctx.stdin
        .take(MAX_STATUSLINE_INPUT)
        .read_to_end(&mut payload)
        .ok();
    drain(ctx.stdin, MAX_DRAIN);
    let dir = Paths::from_env(&ctx.env).map(|p| p.statusline_dir());
    let shell = program(&ctx.env, "sh");
    let original = original.map(|command| Original {
        command,
        shell: shell.as_deref(),
    });
    status(run_statusline(
        &payload,
        original,
        dir.as_deref(),
        ctx.uid,
        (ctx.now_ms)(),
        ctx.stdout,
    ))
}

/// Adds or removes ccworld's entries in Claude's settings, asking on standard input.
fn setup(ctx: &mut Ctx, args: SetupArgs) -> u8 {
    let Some(paths) = Paths::from_env(&ctx.env) else {
        return fail(ctx, "ccworld: HOME is not set to an absolute path");
    };
    let temp = temp_dir(&ctx.env);
    let env = SetupEnv {
        paths: &paths,
        uid: ctx.uid,
        exe: &ctx.exe,
        temp_dir: &temp,
    };
    let mut input = BufReader::new(&mut *ctx.stdin);
    match run_setup(args, &env, &mut input, ctx.stdout) {
        Ok(code) => status(code),
        Err(e) => fail(ctx, &format!("ccworld: setup failed: {e}")),
    }
}

/// Measures frame cost, then, if asked, runs the app live over synthetic state in a
/// directory of its own, removed afterwards.
fn bench(ctx: &mut Ctx, frames: u32, live_secs: Option<u32>) -> u8 {
    if let Err(e) = run_bench(frames, ctx.stdout) {
        return fail(ctx, &format!("ccworld: bench failed: {e}"));
    }
    let Some(secs) = live_secs else {
        return 0;
    };
    let root = temp_dir(&ctx.env).join(format!("ccworld-bench-{}", std::process::id()));
    let spec = LiveSpec {
        secs,
        ..LiveSpec::default()
    };
    // `create` fails on a name that exists, so a directory or link another user planted at
    // the predictable name is never written through nor removed.
    if let Err(e) = std::fs::DirBuilder::new().mode(0o700).create(&root) {
        return fail(ctx, &format!("ccworld: live bench failed: {e}"));
    }
    let result = run_live(&root, &spec, ctx.stdout);
    remove_all(&root);
    match result {
        Ok(_) => 0,
        Err(e) => fail(ctx, &format!("ccworld: live bench failed: {e}")),
    }
}

/// Removes `dir` and what is in it; one that is already gone is fine.
fn remove_all(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) | Err(_) => {}
    }
}

mod debug_cmd;
mod profile_cmd;
#[cfg(test)]
mod tests;
mod usage_cmd;
