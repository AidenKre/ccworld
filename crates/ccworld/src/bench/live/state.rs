//! The synthetic state a live run reads: sessions, events and transcripts written once, and,
//! for a busy run, one more line of each every second.
//!
//! Must not know: what reads them, or the real home directory.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::LiveSpec;
use crate::claude::sessions::transcript_candidates;
use crate::events::{EventLine, encode};
use crate::paths::Paths;

/// Length of one synthetic transcript line, in bytes.
pub(super) const LINE_BYTES: usize = 512;
/// First pid of the synthetic sessions.
pub(super) const FIRST_PID: u32 = 40_000;

/// The paths of a synthetic home at `root`.
pub fn paths_of(root: &Path) -> Paths {
    Paths {
        home: root.to_path_buf(),
        claude_dir: root.join(".claude"),
        state_dir: root.join("state"),
        config_dir: root.join("config"),
    }
}

/// Assistant reply number `n` of session `session`, [`LINE_BYTES`] long with its newline.
fn transcript_line(session: &str, n: u64) -> String {
    let head = format!(
        "{{\"type\":\"assistant\",\"timestamp\":\"2026-12-01T12:00:00.000Z\",\"message\":{{\"id\":\"msg_{session}_{n:016}\",\"model\":\"opus\",\"usage\":{{\"input_tokens\":{n},\"output_tokens\":7}}}},\"pad\":\""
    );
    let pad = LINE_BYTES.saturating_sub(head.len() + 3);
    format!("{head}{}\"}}\n", "x".repeat(pad))
}

/// The lines a transcript of at least `bytes` bytes holds.
fn lines_in(bytes: u64) -> u64 {
    bytes.div_ceil(LINE_BYTES as u64)
}

/// A transcript of at least `bytes` bytes of session `session`.
#[cfg(test)]
pub(super) fn transcript_text(session: &str, bytes: u64) -> String {
    (0..lines_in(bytes))
        .map(|n| transcript_line(session, n))
        .collect()
}

/// The line of `event` of session `id` at `now_ms`.
fn event_line(event: &str, id: &str, now_ms: u64) -> String {
    encode(&EventLine {
        ts_ms: now_ms,
        event: event.to_string(),
        session_id: id.to_string(),
        ..EventLine::default()
    })
}

/// Where the transcript of session `id` is.
fn transcript_of(paths: &Paths, id: &str) -> PathBuf {
    let cwd = format!("/work/{id}");
    transcript_candidates(&paths.projects_dir(), Path::new(&cwd), id)[0].clone()
}

/// Makes the directory `path` is to be in.
fn make_parent(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)
}

/// Writes one synthetic session under `root`: its session file, an event file that says it
/// started a turn, and a transcript of `transcript_bytes`. The session is started at
/// `now_ms` and works in `/work/<id>`. Writing it again replaces the files with the same text.
pub fn write_session(
    root: &Path,
    id: &str,
    pid: u32,
    transcript_bytes: u64,
    now_ms: u64,
) -> io::Result<()> {
    let paths = paths_of(root);
    let file = format!(
        "{{\"pid\":{pid},\"sessionId\":\"{id}\",\"cwd\":\"/work/{id}\",\"startedAt\":{now_ms},\"status\":\"busy\"}}"
    );
    let events = ["SessionStart", "UserPromptSubmit"].map(|event| event_line(event, id, now_ms));
    for (path, text) in [
        (paths.sessions_dir().join(format!("{pid}.json")), file),
        (
            paths.events_dir().join(format!("{id}.jsonl")),
            events.concat(),
        ),
    ] {
        make_parent(&path)?;
        fs::write(path, text)?;
    }
    // A line at a time: the whole text in memory would show in the footprint of a live run.
    let transcript = transcript_of(&paths, id);
    make_parent(&transcript)?;
    let mut out = io::BufWriter::new(File::create(transcript)?);
    for n in 0..lines_in(transcript_bytes) {
        out.write_all(transcript_line(id, n).as_bytes())?;
    }
    out.flush()
}

/// The id of synthetic session `i`.
fn id_of(i: u32) -> String {
    format!("live-{i:03}")
}

/// Writes the synthetic state of `spec` under `root`: `spec.sessions` session files, event
/// files and transcripts, started at `now_ms`. Calling it twice leaves the same state.
pub fn build_state(root: &Path, spec: &LiveSpec, now_ms: u64) -> io::Result<()> {
    for i in 0..spec.sessions {
        write_session(
            root,
            &id_of(i),
            FIRST_PID + i,
            spec.transcript_bytes,
            now_ms,
        )?;
    }
    Ok(())
}

/// Keeps the sessions [`build_state`] wrote working.
pub(super) struct Busy {
    /// Where they are.
    paths: Paths,
    /// How many there are.
    sessions: u32,
    /// The number of the next reply of every transcript.
    next: u64,
}

impl Busy {
    /// The writer for the state of `spec` under `root`.
    pub(super) fn new(root: &Path, spec: &LiveSpec) -> Busy {
        Busy {
            paths: paths_of(root),
            sessions: spec.sessions,
            next: lines_in(spec.transcript_bytes),
        }
    }

    /// Appends one transcript line and one hook event, at `now_ms`, to every session.
    pub(super) fn write(&mut self, now_ms: u64) -> io::Result<()> {
        for i in 0..self.sessions {
            let id = id_of(i);
            let line = transcript_line(&id, self.next);
            append(&transcript_of(&self.paths, &id), &line)?;
            let events = self.paths.events_dir().join(format!("{id}.jsonl"));
            append(&events, &event_line("PreToolUse", &id, now_ms))?;
        }
        self.next += 1;
        Ok(())
    }
}

/// Adds `line` to the end of `path` in one write, so a reader never sees half of it.
fn append(path: &Path, line: &str) -> io::Result<()> {
    OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}
