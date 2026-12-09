//! The object `status --json` prints (docs/decisions/0027): ccworld's view of the live
//! sessions, read once without writing or removing any file.
//!
//! Must not know: rendering, the terminal. No title, question or transcript line may enter the
//! object; a session's name and folder are the only text of its own that does. The keeper's own
//! session is left out, unless it is one the user named in the settings file
//! (docs/decisions/0060): that one is listed, marked `keeper`.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::io::ErrorKind;

use ccworld_json::Value;

use crate::app::slow::Slow;
use crate::app::sources::{Probe, Sources};
use crate::claude::sessions::{SessionFile, SessionStatus};
use crate::keeper_profile::builtin_profile;
use crate::model::fleet::Fleet;
use crate::model::types::{Activity, Session};
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::sys::ensure_private_dir;
use crate::text::truncate;

/// The printed line, newline included, is at most this many characters: a hook's context is
/// cut at about 10,000 (docs/decisions/0025).
pub const MAX_STATUS_CHARS: usize = 8_000;

/// The most cells a name or a folder takes; no character takes less than one, so also the
/// most characters.
pub const MAX_LABEL: usize = 64;

/// What a session is doing, in the four words the object has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Working,
    Waiting,
    Idle,
    Unknown,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Working => "working",
            State::Waiting => "waiting",
            State::Idle => "idle",
            State::Unknown => "unknown",
        }
    }
}

/// One session as the object lists it, with when it changed in place of how long ago.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    id: String,
    name: String,
    folder: String,
    state: State,
    changed_ms: u64,
    keeper: bool,
}

/// The object for the sessions under `paths` at `now_ms`, as one line without its newline;
/// `probe` says which processes exist.
///
/// Sessions come most recently changed first, ties by id. When the line would pass
/// [`MAX_STATUS_CHARS`], the idle sessions that changed longest ago are left out first, then
/// the oldest of the rest, and `truncated` is true. The error is a plain reason: the state
/// directory is not private to `uid`, the session directory exists but cannot be listed, or
/// the processes cannot be listed.
pub fn report(paths: &Paths, uid: u32, probe: Probe, now_ms: u64) -> Result<String, String> {
    // The session reader takes a directory it cannot list for an empty one. Only a missing
    // directory means there are no sessions.
    if let Err(e) = std::fs::read_dir(paths.sessions_dir())
        && e.kind() != ErrorKind::NotFound
    {
        return Err(format!("cannot list the sessions: {e}"));
    }
    // Only a directory that exists is checked, because the check would make a missing one.
    if std::fs::symlink_metadata(&paths.state_dir).is_ok() {
        ensure_private_dir(&paths.state_dir, uid)
            .map_err(|e| format!("will not use its state directory: {e}"))?;
    }
    let slow = Slow::new(paths.clone(), uid);
    let mut sources = Sources::new(paths.clone(), probe, false, slow);
    let prefs = PrefsFile::load(paths.prefs_file()).with_builtin(builtin_profile(paths));
    sources.adopt_from(prefs.prefs().keeper.session_file.as_deref());
    let snapshot = sources.glance(now_ms);
    if sources.probe_failed() {
        return Err("cannot tell which sessions are running".to_string());
    }
    let mut fleet = Fleet::new(BTreeMap::new(), now_ms);
    fleet.update(&snapshot);
    // The last file of an id wins, as it does in the fleet.
    let files: BTreeMap<&str, &SessionFile> = snapshot
        .sessions
        .iter()
        .map(|f| (f.session_id.as_str(), f))
        .collect();
    let view = fleet.view(now_ms);
    let ships = view.ships.iter().map(|s| (s, false));
    let adopted = view.keeper.iter().filter(|_| snapshot.adopted);
    let entries = ships
        .chain(adopted.map(|s| (s, true)))
        .filter_map(|(s, keeper)| {
            let listed = entry(s, files.get(s.id.as_str())?, now_ms);
            Some(Entry { keeper, ..listed })
        })
        .collect();
    Ok(render(entries, now_ms))
}

/// What the object says about `session`, whose file is `file`.
fn entry(session: &Session, file: &SessionFile, now_ms: u64) -> Entry {
    // Claude Code's own name, not the fleet's, which renames and cuts it: a message to the
    // session is addressed by the name Claude Code lists.
    let name = file.name.as_deref().unwrap_or_default();
    let folder = session.cwd.file_name().unwrap_or_default();
    Entry {
        id: session.id.clone(),
        name: truncate(name, MAX_LABEL),
        folder: truncate(&folder.to_string_lossy(), MAX_LABEL),
        state: state_of(session, file),
        changed_ms: changed_ms(session, file, now_ms),
        keeper: false,
    }
}

/// `Error` is `Unknown`: the model gives it no zone, and none of the other three words is true
/// of it. So is a session that has sent no hook event and whose file has no status ccworld
/// reads, which the model rests only for want of anything else.
fn state_of(session: &Session, file: &SessionFile) -> State {
    let silent = !session.hooks_seen && matches!(file.status, None | Some(SessionStatus::Other));
    match session.activity {
        Activity::Working => State::Working,
        Activity::Blocked { .. } => State::Waiting,
        Activity::Error { .. } => State::Unknown,
        Activity::Anchored { .. } if silent => State::Unknown,
        Activity::Done { .. } | Activity::Anchored { .. } | Activity::Limited { .. } => State::Idle,
    }
}

/// When the session last changed, in milliseconds.
fn changed_ms(session: &Session, file: &SessionFile, now_ms: u64) -> u64 {
    let seen = match session.activity {
        Activity::Working => session.turn_started_ms,
        ref resting => resting.since_ms(),
    };
    // One read has no history, so the model stamps a state it did not see begin with the
    // read's own time; the session file knows better.
    seen.filter(|&ms| ms != now_ms)
        .or(file.status_updated_at_ms)
        .or(file.started_at_ms)
        .unwrap_or(now_ms)
}

/// Orders `entries` and writes the object, leaving sessions out until it fits.
fn render(mut entries: Vec<Entry>, now_ms: u64) -> String {
    entries.sort_by(|a, b| (Reverse(a.changed_ms), &a.id).cmp(&(Reverse(b.changed_ms), &b.id)));
    let mut truncated = false;
    loop {
        let line = object(&entries, truncated, now_ms);
        // Less than, because the newline it is printed with counts too. The object of no
        // sessions is far below, so there is always one to leave out.
        if line.chars().count() < MAX_STATUS_CHARS {
            return line;
        }
        let oldest_idle = entries.iter().rposition(|e| e.state == State::Idle);
        entries.remove(oldest_idle.unwrap_or(entries.len() - 1));
        truncated = true;
    }
}

/// The object of exactly these sessions.
fn object(entries: &[Entry], truncated: bool, now_ms: u64) -> String {
    let member = |key: &str, value: Value| (key.to_string(), value);
    let sessions = entries
        .iter()
        .map(|e| {
            let since_s = now_ms.saturating_sub(e.changed_ms) / 1000;
            let mut members = vec![
                member("id", e.id.as_str().into()),
                member("name", e.name.as_str().into()),
                member("folder", e.folder.as_str().into()),
                member("state", e.state.word().into()),
                member("since_s", since_s.into()),
            ];
            if e.keeper {
                members.push(member("keeper", true.into()));
            }
            Value::Object(members)
        })
        .collect();
    Value::Object(vec![
        member("sessions", Value::Array(sessions)),
        member("truncated", truncated.into()),
    ])
    .to_compact()
}

#[cfg(test)]
mod tests;
