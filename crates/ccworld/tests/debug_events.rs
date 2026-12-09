//! The events a whole run writes to the debug log from the input and the frame loop: key names,
//! pastes by length, resizes, polls and frame overruns, by level, and that nothing typed or
//! pasted, and no home path, reaches the file. In-process over a scripted terminal; the log is
//! process-wide, so the tests take turns.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ccworld::commands::{Ctx, run_args};
use ccworld_term::{Caps, Frame, Input, Key, Notification, Terminal};

static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A scratch home directory, removed on drop.
struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> io::Result<Home> {
        let dir = std::env::temp_dir().join(format!("ccw-dbe-{tag}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir)?;
        Ok(Home(dir))
    }

    fn lines(&self) -> io::Result<Vec<String>> {
        let dir = self.0.join(".local/state/ccworld/debug");
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            files.push(entry?.path());
        }
        files.sort();
        let mut lines = Vec::new();
        for file in files {
            lines.extend(fs::read_to_string(file)?.lines().map(str::to_string));
        }
        Ok(lines)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

/// A terminal that hands out one batch of input per poll and takes `present_ms` to show a
/// frame.
struct Scripted {
    batches: VecDeque<Vec<Input>>,
    present_ms: u64,
}

impl Terminal for Scripted {
    fn size(&self) -> (u16, u16) {
        (136, 40)
    }
    fn caps(&self) -> Caps {
        Caps::default()
    }
    fn poll_input(&mut self, _: Duration) -> Vec<Input> {
        self.batches
            .pop_front()
            .unwrap_or_else(|| vec![Input::Key(Key::Char('q'))])
    }
    fn present(&mut self, _: &Frame) -> io::Result<()> {
        std::thread::sleep(Duration::from_millis(self.present_ms));
        Ok(())
    }
    fn notify(&mut self, _: &Notification) -> io::Result<()> {
        Ok(())
    }
    fn focus_session(&mut self, _: u32) {}
    fn request_focused(&mut self, _: &[u32]) {}
    fn remote_status(&self) -> Option<String> {
        None
    }
    fn signalled(&self) -> Option<i32> {
        None
    }
}

/// Runs the app in `home` with `CCWORLD_DEBUG=level`, feeding `batches`, then quitting.
fn run(home: &Home, level: &str, batches: Vec<Vec<Input>>, present_ms: u64) -> io::Result<()> {
    let env = BTreeMap::from([
        ("HOME".to_string(), home.0.display().to_string()),
        ("CCWORLD_DEBUG".to_string(), level.to_string()),
    ]);
    let uid = fs::metadata(&home.0)?.uid();
    let scripted = Mutex::new(Some(Scripted {
        batches: batches.into(),
        present_ms,
    }));
    let open = |_: &ccworld_term::OpenArgs| -> io::Result<Box<dyn Terminal>> {
        let term = scripted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(|| io::Error::other("the terminal was opened twice"))?;
        Ok(Box::new(term))
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = || 1_700_000_000_000;
    let mut ctx = Ctx {
        env,
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
        end_by_signal: &|_| {},
    };
    let code = run_args(&[], &mut ctx);
    // The panic hook a debug run installs stays in the process; put the default back.
    drop(std::panic::take_hook());
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    Ok(())
}

fn with(lines: &[String], area: &str, event: &str) -> Vec<String> {
    let head = format!(r#""area":"{area}","event":"{event}""#);
    lines
        .iter()
        .filter(|l| l.contains(&head))
        .cloned()
        .collect()
}

/// The number after `"name":` in `line`.
fn number(line: &str, name: &str) -> u64 {
    let rest = line.split(&format!(r#""{name}":"#)).nth(1).unwrap_or("");
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(u64::MAX)
}

fn typed() -> Vec<Vec<Input>> {
    vec![
        vec![
            Input::Key(Key::Tab),
            Input::Key(Key::Char('x')),
            Input::Key(Key::Char('j')),
            Input::Resize {
                cols: 150,
                rows: 50,
            },
            Input::Paste("hunter2 is my password".to_string()),
        ],
        Vec::new(),
    ]
}

#[test]
fn keys_pastes_resizes_and_polls_are_written_at_trace_by_name_and_length() {
    let _turn = turn();
    let home = Home::new("trace").unwrap();
    run(&home, "trace", typed(), 0).unwrap();
    let lines = home.lines().unwrap();
    let keys: Vec<String> = with(&lines, "keys", "key")
        .iter()
        .map(|l| l.split(r#""fields":"#).nth(1).unwrap().to_string())
        .collect();
    assert_eq!(
        keys,
        [
            r#"{"key":"Tab","mode":"fleet"}}"#,
            r#"{"key":"char","mode":"fleet"}}"#,
            r#"{"key":"j","mode":"fleet"}}"#,
            r#"{"key":"q","mode":"fleet"}}"#,
        ]
    );
    let paste = with(&lines, "keys", "paste");
    assert_eq!(paste.len(), 1, "{paste:?}");
    assert!(paste[0].ends_with(r#""fields":{"mode":"fleet","text":"<22 chars>"}}"#));
    assert!(paste[0].contains(r#""level":"trace""#));
    let resize = with(&lines, "app", "resize");
    assert_eq!(resize.len(), 1, "{resize:?}");
    assert!(resize[0].ends_with(r#""fields":{"cols":150,"rows":50}}"#));
    assert!(resize[0].contains(r#""level":"info""#));
    let polls = with(&lines, "sessions", "poll");
    assert!(!polls.is_empty(), "{lines:?}");
    assert!(polls[0].ends_with(r#""fields":{"sessions":0,"alive":0,"events":0,"transcripts":0}}"#));
    let all = lines.join("\n");
    for private in ["hunter2", "password", &home.0.display().to_string()] {
        assert!(!all.contains(private), "{private}");
    }
}

#[test]
fn at_the_default_level_only_the_resize_is_written_of_all_of_them() {
    let _turn = turn();
    let home = Home::new("info").unwrap();
    run(&home, "1", typed(), 0).unwrap();
    let lines = home.lines().unwrap();
    assert_eq!(with(&lines, "keys", "key").len(), 0, "{lines:?}");
    assert_eq!(with(&lines, "keys", "paste").len(), 0);
    assert_eq!(with(&lines, "sessions", "poll").len(), 0);
    assert_eq!(with(&lines, "app", "resize").len(), 1);
    let events: Vec<&str> = lines
        .iter()
        .map(|l| {
            l.split(r#""event":""#)
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
        })
        .collect();
    assert_eq!(events, ["startup", "resize", "quit"]);
}

#[test]
fn a_frame_that_takes_over_ten_milliseconds_is_written_with_its_phases_at_trace() {
    let _turn = turn();
    let home = Home::new("overrun").unwrap();
    run(&home, "trace", vec![Vec::new(), Vec::new()], 14).unwrap();
    let lines = home.lines().unwrap();
    let overruns = with(&lines, "app", "frame_overrun");
    assert!(!overruns.is_empty(), "{lines:?}");
    let line = &overruns[0];
    assert!(line.contains(r#""level":"debug""#), "{line}");
    let present = number(line, "present_us");
    assert!((14_000..2_000_000).contains(&present), "{line}");
    let sum: u64 = ["poll_us", "notify_us", "compose_us", "present_us"]
        .iter()
        .map(|n| number(line, n))
        .sum();
    assert_eq!(number(line, "total_us"), sum, "{line}");
    assert!(number(line, "compose_us") > 0, "{line}");
}

#[test]
fn quick_frames_write_no_overrun_and_info_hides_it() {
    let _turn = turn();
    let quick = Home::new("quick").unwrap();
    run(&quick, "trace", vec![Vec::new()], 0).unwrap();
    let lines = quick.lines().unwrap();
    // A debug build can be slow; what must hold is that an overrun is only ever written over
    // the limit.
    for line in with(&lines, "app", "frame_overrun") {
        assert!(number(&line, "total_us") > 10_000, "{line}");
    }
    let info = Home::new("slow-info").unwrap();
    run(&info, "1", vec![Vec::new()], 14).unwrap();
    assert_eq!(
        with(&info.lines().unwrap(), "app", "frame_overrun").len(),
        0
    );
}
