//! The live bench: runs the real `App` and `Sources` for a number of seconds over a synthetic
//! state directory, painting into a terminal that only counts bytes, and reports what that cost.
//!
//! Must not know: terminal bytes beyond their count, the real home directory or a real terminal.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ccworld_term::diff::diff;
use ccworld_term::{Caps, Frame, Input, Notification, Terminal};

use super::budget;
use super::figure::{Figure, Unit};
use super::{COLS, ROWS, Stats, stats};
use crate::app::run::{TICK_MS, run};
use crate::app::slow::Slow;
use crate::app::sources::{Probe, Sources};
use crate::app::state::{App, AppParts};
use crate::claude::sessions::transcript_candidates;
use crate::clock::now_ms;
use crate::events::{EventLine, encode};
use crate::model::fleet::Fleet;
use crate::model::notify::Notifier;
use crate::names_file::NamesFile;
use crate::paths::Paths;
use crate::prefs::PrefsFile;
use crate::profile::Counters;

/// Length of one synthetic transcript line, in bytes.
const LINE_BYTES: usize = 512;
/// First pid of the synthetic sessions; the probe never asks the system about them.
const FIRST_PID: u32 = 40_000;
/// The longest run: the terminal keeps one count and one instant per frame, so a cap on the
/// seconds is a cap on its memory (18,000 frames, under 0.5 MB) and the report needs no sampling.
pub const MAX_SECS: u32 = 3600;
/// A gap between two frames longer than this many ticks counts as a late tick.
const LATE_TICKS: u64 = 2;

/// A terminal that diffs every frame into a counter and shows nothing. It reports a fine size
/// and text scaling, and answers every focus check with "no window is focused".
pub struct NullTerminal {
    /// Columns and rows reported.
    size: (u16, u16),
    /// Bytes the diffs would have written.
    bytes: u64,
    /// Notifications sent.
    notices: u64,
    /// Frames presented.
    frames: u64,
    /// The frame shown last, which the next diff starts from.
    prev: Option<Frame>,
    /// Bytes written per frame.
    per_frame: Vec<u64>,
    /// When each frame was presented.
    at: Vec<Instant>,
    /// When the terminal was made.
    born: Instant,
    /// Milliseconds from `born` to the first frame.
    first_ms: Option<u64>,
    /// True while a focus check waits for its answer.
    asked: bool,
}

impl NullTerminal {
    /// A terminal of `cols` by `rows` cells that has shown nothing yet.
    pub fn new(cols: u16, rows: u16) -> NullTerminal {
        NullTerminal {
            size: (cols, rows),
            bytes: 0,
            notices: 0,
            frames: 0,
            prev: None,
            per_frame: Vec::new(),
            at: Vec::new(),
            born: Instant::now(),
            first_ms: None,
            asked: false,
        }
    }

    /// Total bytes the frames presented so far would have written.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// How many notifications were sent.
    pub fn notices(&self) -> u64 {
        self.notices
    }

    /// How many frames were presented.
    pub fn frames(&self) -> u64 {
        self.frames
    }
}

impl Terminal for NullTerminal {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn caps(&self) -> Caps {
        Caps { text_scale: true }
    }

    /// Answers a pending focus check at once; otherwise sleeps the whole `timeout`, as a
    /// terminal with nothing to say would.
    fn poll_input(&mut self, timeout: Duration) -> Vec<Input> {
        if std::mem::take(&mut self.asked) {
            return vec![Input::Focused { pids: Vec::new() }];
        }
        std::thread::sleep(timeout);
        Vec::new()
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        let mut out = Vec::new();
        diff(self.prev.as_ref(), frame, self.caps(), &mut out);
        let written = out.len() as u64;
        self.bytes += written;
        self.frames += 1;
        self.per_frame.push(written);
        self.at.push(Instant::now());
        if self.first_ms.is_none() {
            self.first_ms = Some(u64::try_from(self.born.elapsed().as_millis()).unwrap_or(0));
        }
        self.prev = Some(frame.clone());
        Ok(())
    }

    fn notify(&mut self, _n: &Notification) -> io::Result<()> {
        self.notices += 1;
        Ok(())
    }

    fn focus_session(&mut self, _pid: u32) {}

    fn request_focused(&mut self, _pids: &[u32]) {
        self.asked = true;
    }

    fn remote_status(&self) -> Option<String> {
        None
    }

    fn signalled(&self) -> Option<i32> {
        None
    }
}

/// What a live run is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveSpec {
    /// Seconds to run, in the real clock.
    pub secs: u32,
    /// Synthetic sessions.
    pub sessions: u32,
    /// Size of each session's transcript, in bytes.
    pub transcript_bytes: u64,
}

impl Default for LiveSpec {
    /// 20 sessions of 2 MiB each for a minute, the case the first-frame budget is set for.
    fn default() -> LiveSpec {
        LiveSpec {
            secs: 60,
            sessions: 20,
            transcript_bytes: 2 << 20,
        }
    }
}

/// What one live run measured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LiveReport {
    /// Milliseconds from the start of the run to the first frame presented.
    pub first_frame_ms: u64,
    /// Frames presented.
    pub frames: u64,
    /// Bytes written per frame.
    pub bytes: Stats,
    /// Frames that came more than two ticks after the one before.
    pub ticks_late: u64,
    /// Bytes per second of the run.
    pub second_bytes: PerSecond,
    /// A figure for every number the report's line prints.
    pub figures: Vec<Figure>,
}

/// Bytes a second, over a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PerSecond {
    /// All the bytes over the time the frames cover.
    pub mean: u64,
    /// The bytes of the second that had the most.
    pub worst: u64,
}

/// The bytes per second of frames presented `at_ms` after the first, in rising order, that
/// wrote `bytes`. The last frame covers one tick.
fn per_second(at_ms: &[u64], bytes: &[u64]) -> PerSecond {
    let covered_ms = at_ms.last().map_or(TICK_MS, |&last| last + TICK_MS);
    let frames: Vec<(u64, u64)> = at_ms.iter().copied().zip(bytes.iter().copied()).collect();
    let worst = frames
        .chunk_by(|a, b| a.0 / 1000 == b.0 / 1000)
        .map(|second| second.iter().map(|f| f.1).sum())
        .max();
    PerSecond {
        mean: bytes.iter().sum::<u64>() * 1000 / covered_ms,
        worst: worst.unwrap_or(0),
    }
}

/// The paths of a synthetic home at `root`.
pub fn paths_of(root: &Path) -> Paths {
    Paths {
        home: root.to_path_buf(),
        claude_dir: root.join(".claude"),
        state_dir: root.join("state"),
        config_dir: root.join("config"),
    }
}

/// A transcript of at least `bytes` bytes: assistant lines of [`LINE_BYTES`] each.
fn transcript_text(bytes: u64) -> String {
    let mut text = String::new();
    let mut n = 0_u64;
    while (text.len() as u64) < bytes {
        let head = format!(
            "{{\"type\":\"assistant\",\"message\":{{\"id\":\"m-{n}\",\"model\":\"opus\",\"usage\":{{\"input_tokens\":5,\"output_tokens\":7}}}},\"pad\":\""
        );
        let pad = LINE_BYTES.saturating_sub(head.len() + 3);
        text.push_str(&head);
        text.push_str(&"x".repeat(pad));
        text.push_str("\"}\n");
        n += 1;
    }
    text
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
    let cwd = format!("/work/{id}");
    let file = format!(
        "{{\"pid\":{pid},\"sessionId\":\"{id}\",\"cwd\":\"{cwd}\",\"startedAt\":{now_ms},\"status\":\"busy\"}}"
    );
    let events = ["SessionStart", "UserPromptSubmit"].map(|event| {
        encode(&EventLine {
            ts_ms: now_ms,
            event: event.to_string(),
            session_id: id.to_string(),
            ..EventLine::default()
        })
    });
    let transcript = transcript_candidates(&paths.projects_dir(), Path::new(&cwd), id)[0].clone();
    let writes: [(PathBuf, String); 3] = [
        (paths.sessions_dir().join(format!("{pid}.json")), file),
        (
            paths.events_dir().join(format!("{id}.jsonl")),
            events.concat(),
        ),
        (transcript, transcript_text(transcript_bytes)),
    ];
    for (path, text) in writes {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, text)?;
    }
    Ok(())
}

/// Writes the synthetic state of `spec` under `root`: `spec.sessions` session files, event
/// files and transcripts, started at `now_ms`. Calling it twice leaves the same state.
pub fn build_state(root: &Path, spec: &LiveSpec, now_ms: u64) -> io::Result<()> {
    for i in 0..spec.sessions {
        let id = format!("live-{i:03}");
        write_session(root, &id, FIRST_PID + i, spec.transcript_bytes, now_ms)?;
    }
    Ok(())
}

/// The second a session started at `started_ms` is reported to have, as the probe answers it.
fn start_second(started_ms: u64) -> u64 {
    started_ms / 1000
}

/// Ticks in `secs` seconds.
fn ticks_for(secs: u32) -> u64 {
    u64::from(secs) * 1000 / TICK_MS
}

/// How many of `gaps_ms`, the times between frames, are longer than [`LATE_TICKS`] ticks.
fn late_ticks(gaps_ms: &[u64]) -> u64 {
    gaps_ms
        .iter()
        .filter(|&&g| g > LATE_TICKS * TICK_MS)
        .count() as u64
}

/// Runs the real app for `spec.secs` seconds on the real clock over the state `build_state`
/// writes under `root` (which must not be a real home), and writes one report line to `out`.
/// With `profile` the frame loop records each frame there, for a profiler the caller runs.
/// Fails with `InvalidInput` for more than [`MAX_SECS`] seconds.
pub fn run_live(
    root: &Path,
    spec: &LiveSpec,
    profile: Option<Arc<Counters>>,
    out: &mut dyn Write,
) -> io::Result<LiveReport> {
    if spec.secs > MAX_SECS {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let started = now_ms();
    build_state(root, spec, started)?;
    let paths = paths_of(root);
    let uid = fs::metadata(root)?.uid();
    let names = NamesFile::load(paths.names_file());
    let app = App::new(AppParts {
        fleet: Fleet::new(names.all(), started),
        names,
        notifier: Notifier::new(started),
        started_ms: started,
        date: Box::new(|_| None),
        prefs: PrefsFile::load(paths.prefs_file()),
        uid: 0,
        home: String::new(),
    });
    let mut app = match profile {
        Some(counters) => app.with_profile(counters),
        None => app,
    };
    // Every synthetic pid is alive and started when its file says.
    let start_s = start_second(started);
    let probe: Probe = Box::new(move |pids, _| Some(pids.iter().map(|&p| (p, start_s)).collect()));
    let mut sources = Sources::new(paths.clone(), probe, true, Slow::new(paths, uid));
    let mut term = NullTerminal::new(COLS, ROWS);
    let ticks = ticks_for(spec.secs);
    run(&mut app, &mut sources, &mut term, &now_ms, Some(ticks))?;

    let gaps: Vec<u64> = term
        .at
        .windows(2)
        .map(|w| u64::try_from(w[1].duration_since(w[0]).as_millis()).unwrap_or(u64::MAX))
        .collect();
    let ticks_late = late_ticks(&gaps);
    let at_ms: Vec<u64> = term
        .at
        .iter()
        .map(|at| u64::try_from(at.duration_since(term.at[0]).as_millis()).unwrap_or(u64::MAX))
        .collect();
    // Before `stats`, which sorts the bytes out of the order of their instants.
    let second_bytes = per_second(&at_ms, &term.per_frame);
    let mut report = LiveReport {
        first_frame_ms: term.first_ms.unwrap_or(0),
        frames: term.frames,
        bytes: stats(&mut term.per_frame),
        ticks_late,
        second_bytes,
        figures: Vec::new(),
    };
    report.figures = live_figures(&report, spec.sessions);
    writeln!(
        out,
        "live: first frame ms {} · frames {} · bytes {}/{}/{}/{} · late ticks {} · bytes per second {}/{}",
        report.first_frame_ms,
        report.frames,
        report.bytes.mean,
        report.bytes.p95,
        report.bytes.p99,
        report.bytes.max,
        report.ticks_late,
        report.second_bytes.mean,
        report.second_bytes.worst,
    )?;
    Ok(report)
}

/// The figures of a live run over `sessions` sessions.
fn live_figures(r: &LiveReport, sessions: u32) -> Vec<Figure> {
    let scenario = format!("live {sessions} sessions");
    let recorded = |key, value, unit| Figure::recorded(key, &scenario, value, unit);
    vec![
        Figure::judged(&budget::FIRST_FRAME, &scenario, r.first_frame_ms),
        recorded("frames", r.frames, Unit::Count),
        Figure::judged(&budget::BYTES_PER_FRAME, &scenario, r.bytes.mean),
        recorded("bytes_p95", r.bytes.p95, Unit::Bytes),
        recorded("bytes_p99", r.bytes.p99, Unit::Bytes),
        recorded("bytes_max", r.bytes.max, Unit::Bytes),
        recorded("late_ticks", r.ticks_late, Unit::Count),
        recorded("bytes_per_second", r.second_bytes.mean, Unit::Bytes),
        recorded("bytes_worst_second", r.second_bytes.worst, Unit::Bytes),
    ]
}

#[cfg(test)]
mod tests;
