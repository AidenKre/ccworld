//! One marked tab, opened once and focused after that. The window is marked with a user
//! variable holding its session's id, and a record in a state directory says which process
//! was started for that session (docs/decisions/0033).
//!
//! Must not know: the app's types, or what the program in the tab is.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::locate::{ProcessInfo, SystemProcesses};
use crate::ls::{OsWindow, Window};
use crate::rc::{NewTab, Remote, find_socket, refuse_unsendable};
use crate::tty::find_program;

#[cfg(test)]
mod tests;

/// The deadline of one remote call. Starting a program takes longer than a focus check, and
/// a person is waiting for this one answer.
const CALL: Duration = Duration::from_secs(5);

/// How long asking for a process's start time may take.
const PROCESS: Duration = Duration::from_secs(1);

/// Whose tab is wanted.
#[derive(Clone, Copy, Debug)]
pub struct TabRequest<'a> {
    /// The process environment, which says which terminal this is and how to reach it.
    pub env: &'a BTreeMap<String, String>,
    /// The user id this process runs as.
    pub own_uid: u32,
    /// An existing directory only this user can write, for the lock and the record.
    pub state_dir: &'a Path,
    /// The name of the window's user variable, one for each kind of tab; also names the file
    /// in `state_dir`.
    pub mark: &'a str,
}

/// What to start in a new tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabProgram {
    /// The id of the session being started, different at every launch.
    pub session: String,
    /// The program, by absolute path: the tab's own `PATH` is not searched.
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<OsString>,
    /// The directory it starts in, which must exist.
    pub directory: PathBuf,
    /// Environment variables laid over the terminal's own.
    pub env: Vec<(String, String)>,
}

/// What [`open_or_focus`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A new tab was opened.
    Opened,
    /// The live tab was given focus.
    Focused,
}

/// Why neither happened. `Display` gives plain words fit to show as one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// This terminal is not one ccworld can open tabs in.
    Unsupported,
    /// The terminal does not take remote commands.
    RemoteOff(String),
    /// The tab's process still runs, but in no window that can be reached from here.
    Elsewhere,
    /// A window carrying the mark may still be running something, and is not the one on record.
    Unrecorded,
    /// A remote command or the record failed.
    Failed(String),
    /// The caller would not give a program to start, or gave one the terminal cannot take.
    Refused(String),
    /// No window carries this mark, so there is none to focus.
    Unmarked(String),
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Unsupported => f.write_str("opening a tab works only in kitty"),
            Reason::RemoteOff(why) => write!(
                f,
                "kitty remote control is off ({why}): turn it on and restart kitty"
            ),
            Reason::Elsewhere => {
                f.write_str("it is already running in a window that cannot be reached from here")
            }
            Reason::Unrecorded => f.write_str(
                "a marked window that is not the one on record is still open: close it first",
            ),
            Reason::Failed(why) | Reason::Refused(why) => f.write_str(why),
            Reason::Unmarked(mark) => write!(f, "no tab carries the {mark} mark"),
        }
    }
}

/// Focuses the marked tab if its session is alive; otherwise closes any dead window carrying
/// the mark and opens a new tab running what `plan` gives. A marked window that is not on
/// record and cannot be shown to be dead is [`Reason::Unrecorded`], with nothing closed.
///
/// `plan` is called only when a tab is to be opened, and its error is [`Reason::Refused`] with
/// nothing closed or opened, as is a program the terminal would not start as given. An exclusive lock in `state_dir` is held from the check to the
/// launch, across processes, so two quick calls open one tab; a second call waits for the
/// first, and after 30 seconds gives up as [`Reason::Failed`]. Nothing is done or written for a terminal that cannot be commanded. It waits for
/// several remote calls, so it does not belong on the frame path.
pub fn open_or_focus(
    request: &TabRequest,
    plan: &mut dyn FnMut() -> Result<TabProgram, String>,
) -> Result<Outcome, Reason> {
    let path = request.env.get("PATH").map(String::as_str);
    let ps = find_program("ps", path, &|p| p.is_file());
    let procs = SystemProcesses::new(Path::new("/proc").is_dir(), ps.as_deref());
    run(request, &procs, plan)
}

/// Focuses a window carrying the mark, whoever started it, and nothing else: no tab is opened or
/// closed and neither the record nor its lock is touched. With several marked windows the
/// first the terminal lists is focused. [`Reason::Unmarked`] when none carries the mark. It
/// waits for two remote calls, so it does not belong on the frame path.
pub fn focus_marked(request: &TabRequest) -> Result<Outcome, Reason> {
    let remote = reach(request.env, request.own_uid)?;
    let windows = remote.ls(CALL).map_err(Reason::Failed)?;
    let first = marked(&windows, request.mark).into_iter().next();
    let window = first.ok_or_else(|| Reason::Unmarked(request.mark.to_string()))?;
    remote
        .focus_window(window.id, CALL)
        .map_err(Reason::Failed)?;
    Ok(Outcome::Focused)
}

/// What the last launch of a marked tab recorded, as [`last_launch`] reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launched {
    /// The id of the session started.
    pub session: String,
    /// The process started for it; `None` while not known.
    pub pid: Option<u32>,
    /// When the record was last written, in seconds since the epoch. The process was started
    /// before that, so a process with its pid that started later is another one.
    pub written_s: u64,
}

/// The record [`open_or_focus`] keeps for `mark` in `state_dir`, read without its lock;
/// `None` while there is none, or it cannot be read.
#[must_use]
pub fn last_launch(state_dir: &Path, mark: &str) -> Option<Launched> {
    let mut file = File::open(state_dir.join(format!("{mark}.tab"))).ok()?;
    let written = file.metadata().and_then(|m| m.modified()).ok()?;
    let written_s = written
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let record = Record::read(&mut file).ok()??;
    Some(Launched {
        session: record.session,
        pid: record.pid,
        written_s,
    })
}

/// [`open_or_focus`] with the process table given.
fn run(
    request: &TabRequest,
    procs: &dyn ProcessInfo,
    plan: &mut dyn FnMut() -> Result<TabProgram, String>,
) -> Result<Outcome, Reason> {
    let remote = reach(request.env, request.own_uid)?;
    let path = request.state_dir.join(format!("{}.tab", request.mark));
    let failed = |e: io::Error| Reason::Failed(format!("cannot use {}: {e}", path.display()));
    // Unlocked when it is dropped.
    let mut file = locked(&path, LOCK_WAIT).map_err(failed)?;
    held(request, &remote, procs, plan, &mut file)
}

/// The record's file, as far as this module uses one.
trait Store: Read + Write + Seek {
    /// Cuts the contents off after `len` bytes.
    fn set_len(&mut self, len: u64) -> io::Result<()>;
}

impl Store for File {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        File::set_len(self, len)
    }
}

/// [`run`] once the lock on the record in `file` is held.
fn held(
    request: &TabRequest,
    remote: &Remote,
    procs: &dyn ProcessInfo,
    plan: &mut dyn FnMut() -> Result<TabProgram, String>,
    file: &mut dyn Store,
) -> Result<Outcome, Reason> {
    let path = request.state_dir.join(format!("{}.tab", request.mark));
    let failed = |e: io::Error| Reason::Failed(format!("cannot use {}: {e}", path.display()));
    let record = Record::read(file).map_err(failed)?;
    let windows = remote.ls(CALL).map_err(Reason::Failed)?;
    let marked = marked(&windows, request.mark);
    if let Some(record) = record {
        let live = marked.iter().find(|window| {
            record.holds(window, request.mark) && (own_in_front(window) || record.running(procs))
        });
        if let Some(window) = live {
            remote
                .focus_window(window.id, CALL)
                .map_err(Reason::Failed)?;
            return Ok(Outcome::Focused);
        }
        if record.running(procs) {
            return Err(Reason::Elsewhere);
        }
    }
    // It may be another ccworld's, or one whose record was lost, with work in it.
    if !marked.iter().all(|window| dead(window, procs)) {
        return Err(Reason::Unrecorded);
    }
    let program = plan().map_err(Reason::Refused)?;
    let args = std::iter::once(program.program.into_os_string())
        .chain(program.args)
        .map(text)
        .collect::<Result<Vec<_>, _>>()?;
    let cwd = text(program.directory.into_os_string())?;
    let mut record = Record {
        session: program.session,
        pid: None,
        started: None,
    };
    let var = format!("{}={}", request.mark, record.session);
    let env: Vec<String> = program
        .env
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    let tab = NewTab {
        args: &args,
        cwd: &cwd,
        var: &var,
        env: &env,
    };
    // Asked again by the launch itself; here it is before anything is closed or written.
    refuse_unsendable(&tab).map_err(Reason::Refused)?;
    for window in marked {
        remote
            .close_window(window.id, CALL)
            .map_err(Reason::Failed)?;
    }
    // Before the launch: if its reply is lost, the next call still knows the session.
    record.write(file).map_err(failed)?;
    remote.launch_tab(&tab, CALL).map_err(Reason::Failed)?;
    // The tab is open whatever happens now; without the pid the record matches by the mark.
    if let Ok(windows) = remote.ls(CALL) {
        record.pid = self::marked(&windows, request.mark)
            .into_iter()
            .find(|window| record.holds(window, request.mark))
            .and_then(|window| window.pid);
        record.started = record.pid.and_then(|pid| start_of(pid, procs));
        // A failure leaves the session written before the launch, which is enough.
        record.write(file).ok();
    }
    Ok(Outcome::Opened)
}

/// A remote for the kitty this process runs in, and for no other: the search of the temp
/// directory for any listening instance is switched off.
fn reach(env: &BTreeMap<String, String>, own_uid: u32) -> Result<Remote, Reason> {
    let ours = ["CCWORLD_KITTY_SOCKET", "KITTY_WINDOW_ID", "KITTY_PID"]
        .iter()
        .any(|name| env.contains_key(*name))
        || env.get("TERM").is_some_and(|term| term == "xterm-kitty");
    if !ours {
        return Err(Reason::Unsupported);
    }
    find_socket(env, own_uid, &|_| false)
        .map(|path| Remote::new(path, own_uid))
        .map_err(Reason::RemoteOff)
}

/// How long a call waits for another's lock: longer than the holder's remote calls, of
/// [`CALL`] each, take together when every one is slow.
const LOCK_WAIT: Duration = Duration::from_secs(30);

/// Whether the process kitty started in `window` is known to be over: it is not in the
/// foreground, and a process table that could be read does not list it.
fn dead(window: &Window, procs: &dyn ProcessInfo) -> bool {
    let Some((pid, end)) = window.pid.zip(Instant::now().checked_add(PROCESS)) else {
        return false;
    };
    // A table that does not list this very process was not read, and says nothing.
    let own = std::process::id();
    let listed = procs.started(&[pid, own], end);
    !own_in_front(window) && listed.contains_key(&own) && !listed.contains_key(&pid)
}

/// The file at `path`, created if need be, under an exclusive lock held until it is dropped.
/// Gives up once another holder has kept it for `wait`.
fn locked(path: &Path, wait: Duration) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(TryLockError::WouldBlock) => {
                return Err(io::Error::other("another call has held the lock too long"));
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

/// Every window carrying the user variable `mark`, whatever its value.
fn marked<'a>(windows: &'a [OsWindow], mark: &str) -> Vec<&'a Window> {
    windows
        .iter()
        .flat_map(|os| &os.tabs)
        .flat_map(|tab| &tab.windows)
        .filter(|window| window.user_vars.contains_key(mark))
        .collect()
}

/// Whether the process kitty started in `window` is still in its foreground, so still runs.
fn own_in_front(window: &Window) -> bool {
    window
        .pid
        .is_some_and(|pid| window.foreground_pids.contains(&pid))
}

fn start_of(pid: u32, procs: &dyn ProcessInfo) -> Option<String> {
    let end = Instant::now().checked_add(PROCESS)?;
    procs.started(&[pid], end).remove(&pid)
}

fn text(value: OsString) -> Result<String, Reason> {
    value
        .into_string()
        .map_err(|value| Reason::Refused(format!("{} is not UTF-8", Path::new(&value).display())))
}

/// What was last launched: one line each for the session, the pid and its start time, the
/// last two empty while unknown.
struct Record {
    session: String,
    pid: Option<u32>,
    started: Option<String>,
}

impl Record {
    /// The record in `file`; `None` for an empty file or one that is not UTF-8.
    fn read(file: &mut dyn Store) -> io::Result<Option<Record>> {
        let mut bytes = Vec::new();
        // A record is under 200 bytes; the cap bounds a file that is not one.
        file.take(4096).read_to_end(&mut bytes)?;
        let text = String::from_utf8(bytes).unwrap_or_default();
        let mut lines = text.lines();
        let session = lines.next().filter(|session| !session.is_empty());
        Ok(session.map(|session| Record {
            session: session.to_string(),
            pid: lines.next().and_then(|pid| pid.parse().ok()),
            started: lines
                .next()
                .filter(|started| !started.is_empty())
                .map(str::to_string),
        }))
    }

    fn write(&self, file: &mut dyn Store) -> io::Result<()> {
        let pid = self.pid.map_or_else(String::new, |pid| pid.to_string());
        let started = self.started.as_deref().unwrap_or_default();
        let text = format!("{}\n{pid}\n{started}\n", self.session);
        // Cut only afterwards, so that a failed write does not leave the file empty.
        file.rewind()?;
        file.write_all(text.as_bytes())?;
        file.set_len(text.len() as u64)
    }

    /// Whether `window` is the one launched for this session: it carries the session in
    /// `mark` and, once the pid is known, was started as that process.
    fn holds(&self, window: &Window, mark: &str) -> bool {
        window.user_vars.get(mark) == Some(&self.session)
            && self.pid.is_none_or(|pid| window.pid == Some(pid))
    }

    /// Whether the process launched for this session is known to run, in a window or not. The
    /// start time tells it from a later process with the same pid.
    fn running(&self, procs: &dyn ProcessInfo) -> bool {
        self.pid
            .zip(self.started.as_ref())
            .is_some_and(|(pid, started)| start_of(pid, procs).as_ref() == Some(started))
    }
}
