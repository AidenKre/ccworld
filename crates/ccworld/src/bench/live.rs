//! The live bench: runs the real `App` and `Sources` for a number of seconds over a synthetic
//! state directory, painting into a terminal that only counts bytes, and reports what that cost.
//!
//! Must not know: terminal bytes beyond their count, the real home directory or a real terminal.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ccworld_term::diff::diff;
use ccworld_term::{Caps, Frame, Input, Notification, Terminal};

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

/// Length of one synthetic transcript line, in bytes.
const LINE_BYTES: usize = 512;
/// First pid of the synthetic sessions; the probe never asks the system about them.
const FIRST_PID: u32 = 40_000;
/// A gap between two frames longer than this many ticks counts as a late tick.
const LATE_TICKS: u64 = 2;

/// A terminal that diffs every frame into a counter and shows nothing. It reports a fine size
/// and text scaling, and answers every focus check with "no window is focused".
pub struct NullTerminal {
    /// Columns and rows reported.
    size: (u16, u16),
    /// Bytes the diffs would have written.
    bytes: u64,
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
        Ok(())
    }

    fn focus_session(&mut self, _pid: u32) {}

    fn request_focused(&mut self, _pids: &[u32]) {
        self.asked = true;
    }

    fn remote_status(&self) -> Option<String> {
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveReport {
    /// Milliseconds from the start of the run to the first frame presented.
    pub first_frame_ms: u64,
    /// Frames presented.
    pub frames: u64,
    /// Bytes written per frame.
    pub bytes: Stats,
    /// Frames that came more than two ticks after the one before.
    pub ticks_late: u64,
}

/// The paths of a synthetic home at `root`.
fn paths_of(root: &Path) -> Paths {
    Paths {
        home: root.to_path_buf(),
        claude_dir: root.join(".claude"),
        state_dir: root.join("state"),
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
pub fn run_live(root: &Path, spec: &LiveSpec, out: &mut dyn Write) -> io::Result<LiveReport> {
    let started = now_ms();
    build_state(root, spec, started)?;
    let paths = paths_of(root);
    let names = NamesFile::load(paths.names_file());
    let mut app = App::new(AppParts {
        fleet: Fleet::new(names.all(), started),
        names,
        notifier: Notifier::new(started),
        started_ms: started,
        date: Box::new(|_| None),
    });
    // Every synthetic pid is alive and started when its file says.
    let start_s = started / 1000;
    let probe: Probe = Box::new(move |pids, _| pids.iter().map(|&p| (p, start_s)).collect());
    let mut sources = Sources::new(paths.clone(), probe, true, Slow::new(paths));
    let mut term = NullTerminal::new(COLS, ROWS);
    let ticks = ticks_for(spec.secs);
    run(&mut app, &mut sources, &mut term, &now_ms, Some(ticks))?;

    let gaps: Vec<u64> = term
        .at
        .windows(2)
        .map(|w| u64::try_from(w[1].duration_since(w[0]).as_millis()).unwrap_or(u64::MAX))
        .collect();
    let ticks_late = late_ticks(&gaps);
    let report = LiveReport {
        first_frame_ms: term.first_ms.unwrap_or(0),
        frames: term.frames,
        bytes: stats(&mut term.per_frame),
        ticks_late,
    };
    writeln!(
        out,
        "live: first frame ms {} · frames {} · bytes {}/{}/{}/{} · late ticks {}",
        report.first_frame_ms,
        report.frames,
        report.bytes.mean,
        report.bytes.p95,
        report.bytes.p99,
        report.bytes.max,
        report.ticks_late,
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::claude::sessions::read_sessions;
    use crate::testutil::TempDir;
    use ccworld_term::{Cell, Rgb, Style};

    fn frame(ch: char) -> Frame {
        let style = Style {
            fg: Rgb { r: 9, g: 9, b: 9 },
            bg: Rgb { r: 0, g: 0, b: 0 },
            bold: false,
        };
        let mut f = Frame::new(6, 3, Cell::Glyph { ch: ' ', style });
        f.set(2, 1, Cell::Glyph { ch, style });
        f
    }

    fn sizes(dir: &Path) -> Vec<u64> {
        let mut out = Vec::new();
        for e in fs::read_dir(dir).unwrap().flatten() {
            if e.path().is_dir() {
                out.extend(sizes(&e.path()));
            } else {
                out.push(e.metadata().unwrap().len());
            }
        }
        out.sort_unstable();
        out
    }

    #[test]
    fn build_state_writes_valid_sessions_events_and_transcripts() {
        let dir = TempDir::new("live-build");
        let spec = LiveSpec {
            secs: 1,
            sessions: 3,
            transcript_bytes: 4096,
        };
        build_state(dir.path(), &spec, 1_700_000_000_000).unwrap();
        let files = read_sessions(&paths_of(dir.path()).sessions_dir());
        let ids: Vec<&str> = files.iter().map(|f| f.session_id.as_str()).collect();
        assert_eq!(ids, ["live-000", "live-001", "live-002"]);
        assert_eq!(files[1].pid, FIRST_PID + 1);
        assert_eq!(files[0].started_at_ms, Some(1_700_000_000_000));
        let events = fs::read_to_string(dir.path().join("state/events/live-002.jsonl")).unwrap();
        assert_eq!(events.lines().count(), 2);
        let big: Vec<u64> = sizes(&dir.path().join(".claude/projects"));
        assert_eq!(big.len(), 3);
        assert!(
            big.iter().all(|&n| (4096..4096 + 512).contains(&n)),
            "{big:?}"
        );
    }

    #[test]
    fn a_transcript_is_whole_lines_of_numbered_replies() {
        let text = transcript_text(LINE_BYTES as u64 * 2 + 1);
        assert_eq!(text.len(), LINE_BYTES * 3);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        for (n, line) in lines.iter().enumerate() {
            assert_eq!(line.len() + 1, LINE_BYTES);
            assert!(line.contains(&format!("\"id\":\"m-{n}\"")), "{line}");
        }
    }

    #[test]
    fn a_session_starts_with_two_events_stamped_and_named() {
        let dir = TempDir::new("live-events");
        write_session(dir.path(), "s-1", 77, 10, 123_456).unwrap();
        let text = fs::read_to_string(dir.path().join("state/events/s-1.jsonl")).unwrap();
        let got: Vec<(u64, String, String)> = text
            .lines()
            .map(|l| crate::events::decode(l).unwrap())
            .map(|e| (e.ts_ms, e.event, e.session_id))
            .collect();
        let want = |event: &str| (123_456, event.to_string(), "s-1".to_string());
        assert_eq!(got, [want("SessionStart"), want("UserPromptSubmit")]);
    }

    #[test]
    fn ticks_follow_the_seconds_and_late_ones_exceed_two_ticks() {
        assert_eq!(ticks_for(0), 0);
        assert_eq!(ticks_for(3), 15);
        let two = LATE_TICKS * TICK_MS;
        assert_eq!(late_ticks(&[0, two - 1, two, two + 1, 10 * two]), 2);
    }

    #[test]
    fn build_state_twice_leaves_the_same_state() {
        let dir = TempDir::new("live-twice");
        let spec = LiveSpec {
            secs: 1,
            sessions: 2,
            transcript_bytes: 1024,
        };
        build_state(dir.path(), &spec, 5_000).unwrap();
        let first = sizes(dir.path());
        build_state(dir.path(), &spec, 5_000).unwrap();
        assert_eq!(sizes(dir.path()), first);
        assert_eq!(first.len(), 6);
    }

    #[test]
    fn null_terminal_counts_what_diff_writes() {
        let (a, b) = (frame('a'), frame('b'));
        let mut want = Vec::new();
        diff(None, &a, Caps { text_scale: true }, &mut want);
        let first = want.len() as u64;
        diff(Some(&a), &b, Caps { text_scale: true }, &mut want);
        let mut t = NullTerminal::new(6, 3);
        t.present(&a).unwrap();
        assert_eq!((t.bytes(), t.frames()), (first, 1));
        t.present(&b).unwrap();
        assert_eq!((t.bytes(), t.frames()), (want.len() as u64, 2));
        assert_eq!(t.per_frame, [first, want.len() as u64 - first]);
        assert!(t.first_ms.is_some());
        assert_eq!(t.size(), (6, 3));
        assert!(t.caps().text_scale);
        assert_eq!(t.remote_status(), None);
    }

    #[test]
    fn null_terminal_answers_a_focus_check_with_nothing_focused() {
        let mut t = NullTerminal::new(6, 3);
        assert_eq!(t.poll_input(Duration::ZERO), Vec::<Input>::new());
        t.request_focused(&[7]);
        assert_eq!(
            t.poll_input(Duration::ZERO),
            [Input::Focused { pids: vec![] }]
        );
        assert_eq!(t.poll_input(Duration::ZERO), Vec::<Input>::new());
    }

    #[test]
    fn run_live_writes_one_labelled_line_and_presents_frames() {
        let dir = TempDir::new("live-run");
        let spec = LiveSpec {
            secs: 1,
            sessions: 3,
            transcript_bytes: 64 << 10,
        };
        let mut out = Vec::new();
        let report = run_live(dir.path(), &spec, &mut out).unwrap();
        let line = String::from_utf8(out).unwrap();
        assert_eq!(line.lines().count(), 1);
        for label in ["first frame ms", "frames", "bytes", "late ticks"] {
            assert!(line.contains(label), "{label} missing from {line}");
        }
        assert_eq!(report.frames, 5);
        assert!(report.bytes.max > 0);
        assert!(line.contains(&format!("frames {}", report.frames)));
    }
}
