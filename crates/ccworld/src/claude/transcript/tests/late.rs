//! A reply's line can reach the file long after the time it carries. The rate counts such a
//! reply from when it is first read, and a line already there when a file is first followed at
//! its time.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::claude::transcript::rate::{Counted, count};
use crate::testutil::TempDir;

/// A session's own transcript and one subagent's beside it, each holding a prompt.
struct Rig {
    _dir: TempDir,
    own: PathBuf,
    agent: PathBuf,
    reader: TranscriptReader,
}

fn rig() -> Rig {
    let dir = TempDir::new("late");
    let own = dir.path().join("s1.jsonl");
    let agent = dir.path().join("s1/subagents/agent-a.jsonl");
    fs::create_dir_all(agent.parent().unwrap()).unwrap();
    put(&own, &prompt(1, ""));
    put(&agent, &prompt(1, ""));
    Rig {
        reader: TranscriptReader::open(own.clone(), 1 << 20),
        _dir: dir,
        own,
        agent,
    }
}

fn put(path: &Path, line: &str) {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{line}").unwrap();
}

/// Sets the modification time of `path` to `ms` after the epoch.
fn written_at(path: &Path, ms: u64) {
    let at = UNIX_EPOCH + Duration::from_millis(ms);
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(at).unwrap();
}

/// A reply of `tokens` stamped `sec`, of the session's own thread or of a subagent.
fn said(side: bool, id: &str, tokens: u64, sec: u64) -> String {
    asst(side, id, "claude-test-1", &usage(1, 0, 0, tokens), sec, "")
}

impl Rig {
    /// The rate after a poll at `sec`.
    fn rate(&mut self, sec: u64) -> u32 {
        self.reader.poll(ms(sec));
        tokens_per_min(self.reader.facts(), ms(sec))
    }
}

#[test]
fn a_late_subagent_reply_counts_from_when_it_is_first_read() {
    let mut r = rig();
    assert_eq!(r.rate(100), 0);
    put(&r.agent, &said(true, "a1", 600, 61));
    assert_eq!(r.rate(101), 600);
    assert_eq!(r.rate(160), 600);
    assert_eq!(r.rate(161), 0);
}

#[test]
fn a_late_reply_of_the_session_counts_from_when_it_is_first_read() {
    let mut r = rig();
    assert_eq!(r.rate(100), 0);
    put(&r.own, &said(false, "m1", 900, 61));
    assert_eq!(r.rate(101), 900);
    assert_eq!(r.rate(160), 900);
    assert_eq!(r.rate(161), 0);
    // The reply's own time is what the rest of the session is judged by.
    assert_eq!(r.reader.facts().output, vec![(ms(61), 900)]);
}

#[test]
fn a_subagent_quiet_for_minutes_is_still_followed_when_its_reply_lands() {
    let mut r = rig();
    written_at(&r.agent, ms(100));
    assert_eq!(r.rate(100), 0);
    // Nothing is written while a long reply is generated.
    assert_eq!(r.rate(300), 0);
    put(&r.agent, &said(true, "a1", 600, 250));
    written_at(&r.agent, ms(340));
    assert_eq!(r.rate(345), 600);
}

#[test]
fn replies_already_there_when_a_file_is_first_followed_count_at_their_time() {
    let mut r = rig();
    put(&r.own, &said(false, "m1", 9000, 30));
    put(&r.own, &said(false, "m2", 300, 90));
    put(&r.agent, &said(true, "a1", 9000, 30));
    put(&r.agent, &said(true, "a2", 600, 90));
    assert_eq!(r.rate(100), 900);
    assert_eq!(r.rate(149), 900);
    assert_eq!(r.rate(150), 0);
}

#[test]
fn a_reply_written_again_is_not_counted_again() {
    let mut r = rig();
    assert_eq!(r.rate(100), 0);
    let lines = [said(false, "m1", 300, 99), said(true, "a1", 600, 99)];
    put(&r.own, &lines[0]);
    put(&r.agent, &lines[1]);
    assert_eq!(r.rate(101), 900);
    put(&r.own, &lines[0]);
    put(&r.agent, &lines[1]);
    assert_eq!(r.rate(102), 900);
    // A file put in the place of the old one is read again from its start.
    for (path, line) in [&r.own, &r.agent].into_iter().zip(&lines) {
        let new = path.with_extension("new");
        put(&new, line);
        fs::rename(&new, path).unwrap();
    }
    assert_eq!(r.rate(103), 900);
}

#[test]
fn a_reply_stamped_over_five_minutes_ago_is_not_new_however_it_arrives() {
    let mut r = rig();
    assert_eq!(r.rate(400), 0);
    put(&r.own, &said(false, "m1", 300, 100));
    put(&r.agent, &said(true, "a1", 600, 100));
    assert_eq!(r.rate(401), 0);
    // Five minutes old to the second is still a reply just finished.
    put(&r.own, &said(false, "m2", 300, 102));
    put(&r.agent, &said(true, "a2", 600, 102));
    assert_eq!(r.rate(402), 900);
}

#[test]
fn a_reply_too_old_to_ever_count_is_not_remembered() {
    let (mut counted, mut samples) = (Counted::new(), Vec::new());
    let now = 100_000_000;
    for (id, age) in [
        ("recent", 599_999),
        ("ten minutes", 600_000),
        ("old", 86_400_000),
    ] {
        let said = (Some(id.to_string()), now - age, 5);
        assert!(!count(&mut counted, &mut samples, said, true, now));
    }
    // A replayed file holds thousands of old replies, and the next poll would drop their ids.
    assert_eq!(counted.keys().collect::<Vec<_>>(), ["recent"]);
    assert_eq!(samples, []);
}

#[test]
fn what_was_written_while_nothing_polled_is_not_new() {
    let mut r = rig();
    written_at(&r.agent, ms(100));
    assert_eq!(r.rate(100), 0);
    // The app is stopped, or the machine sleeps, for four minutes.
    for (i, sec) in [(1, 130), (2, 200), (3, 330)] {
        put(&r.own, &said(false, &format!("m{i}"), 300, sec));
        put(&r.agent, &said(true, &format!("a{i}"), 600, sec));
    }
    written_at(&r.agent, ms(330));
    // Only the replies of the last minute are in the last minute.
    assert_eq!(r.rate(340), 900);
    // The next poll follows the files again.
    put(&r.own, &said(false, "m4", 100, 250));
    assert_eq!(r.rate(341), 1000);
}

#[test]
fn a_poll_a_minute_after_the_last_still_follows_the_files() {
    let mut r = rig();
    assert_eq!(r.rate(100), 0);
    put(&r.own, &said(false, "m1", 300, 90));
    assert_eq!(r.rate(160), 300);
}
