//! End-to-end stories in one process: hook payloads go in through `run_hook`, session files and
//! transcripts are written by hand, the real `App` and `Sources` tick on a clock the test
//! advances, and every byte ccworld writes to the terminal is played onto the strict
//! `testutil::Screen`. Each story then reads the words a person would see.
//!
//! Payloads and transcript lines use Claude Code's field names in its real key order, with
//! decoy keys before the real ones in transcript lines; every value is invented.

use ccworld::app::run::TICK_MS;
use ccworld_term::Key;
use ccworld_term::tty::LEAVE;
use world::{PANEL_ROW, SHIP_ROW, SID, World, iso, start};

/// The world each story runs in. `cfg(test)` marks it as test support, where the bar lets an
/// unwrap fail a story as it would fail a test.
#[cfg(test)]
mod world {
    use std::cell::Cell;
    use std::collections::VecDeque;
    use std::fs;
    use std::io::{self, Write};
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use ccworld::app::run::TICK_MS;
    use ccworld::app::slow::Slow;
    use ccworld::app::sources::{Probe, Sources};
    use ccworld::app::state::{App, AppParts};
    use ccworld::claude::settings::install;
    use ccworld::clock::parse_iso_ms;
    use ccworld::hook::{HookDirs, run_hook};
    use ccworld::model::fleet::Fleet;
    use ccworld::model::notify::Notifier;
    use ccworld::names_file::NamesFile;
    use ccworld::paths::Paths;
    use ccworld_term::diff::diff;
    use ccworld_term::notify::notification_bytes;
    use ccworld_term::testutil::Screen;
    use ccworld_term::tty::{ENTER, LEAVE};
    use ccworld_term::{Caps, Frame, Input, Key, Notification, Terminal};

    const COLS: u16 = 100;
    const ROWS: u16 = 12;
    /// The row of the first session line.
    pub(super) const SHIP_ROW: u16 = 2;
    /// The rows of the detail panel.
    pub(super) const PANEL_ROW: u16 = ROWS - 2;
    const PID: u32 = 41;
    pub(super) const SID: &str = "5e55a0a1-7c3b-4d2e-9f00-00000000c0de";
    const CWD: &str = "/srv/harbour";

    /// 2026-01-02 03:00:00 UTC, when ccworld starts in every story.
    pub(super) fn start() -> u64 {
        parse_iso_ms("2026-01-02T03:00:00.000Z").unwrap()
    }

    /// `start()` plus `sec` seconds, as a transcript timestamp.
    pub(super) fn iso(sec: u64) -> String {
        format!("2026-01-02T03:{:02}:{:02}.000Z", sec / 60, sec % 60)
    }

    /// Writes `text` to `path`, making its directory first.
    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A directory under the system temp dir, removed on drop.
    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Tmp {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("ccw-scn-{}-{n}", std::process::id()));
            match fs::remove_dir_all(&path) {
                Ok(()) | Err(_) => {}
            }
            fs::create_dir_all(&path).unwrap();
            Tmp(path)
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            match fs::remove_dir_all(&self.0) {
                Ok(()) | Err(_) => {}
            }
        }
    }

    /// The terminal as ccworld drives it, with a screen behind it: frames are diffed against the
    /// last one and played, notices are played as their OSC 99 bytes, and switches and focus
    /// checks are answered (switched, nothing focused) by the next poll.
    pub(super) struct Term {
        pub(super) screen: Screen,
        shown: Option<Frame>,
        replies: VecDeque<Input>,
        keys: VecDeque<Input>,
        pub(super) last: Vec<u8>,
    }

    impl Term {
        /// Opens the screen the way the real adapter does: `ENTER` first.
        pub(super) fn new() -> Term {
            let mut t = Term {
                screen: Screen::new(COLS, ROWS),
                shown: None,
                replies: VecDeque::new(),
                keys: VecDeque::new(),
                last: Vec::new(),
            };
            t.write(ENTER);
            t
        }

        pub(super) fn write(&mut self, bytes: &[u8]) {
            self.screen.play(bytes);
            self.last = bytes.to_vec();
        }

        /// Gives the screen back the way the real adapter does: `LEAVE` last.
        pub(super) fn close(&mut self) {
            self.write(LEAVE);
        }
    }

    impl Terminal for Term {
        fn size(&self) -> (u16, u16) {
            (COLS, ROWS)
        }

        fn caps(&self) -> Caps {
            Caps::default()
        }

        fn poll_input(&mut self, _timeout: Duration) -> Vec<Input> {
            self.replies.drain(..).chain(self.keys.drain(..)).collect()
        }

        fn present(&mut self, frame: &Frame) -> io::Result<()> {
            let mut out = Vec::new();
            diff(self.shown.as_ref(), frame, self.caps(), &mut out);
            if !out.is_empty() {
                self.write(&out);
            }
            self.shown = Some(frame.clone());
            Ok(())
        }

        fn notify(&mut self, n: &Notification) -> io::Result<()> {
            let bytes = notification_bytes(n)?;
            self.write(&bytes);
            Ok(())
        }

        fn focus_session(&mut self, pid: u32) {
            let result = Ok(());
            self.replies.push_back(Input::Switched { pid, result });
        }

        fn request_focused(&mut self, _pids: &[u32]) {
            self.replies.push_back(Input::Focused { pids: Vec::new() });
        }

        fn remote_status(&self) -> Option<String> {
            None
        }
    }

    /// One story's world: Claude Code's and ccworld's directories in a temp dir, the app, its
    /// sources, the terminal and the clock.
    pub(super) struct World {
        tmp: Tmp,
        paths: Paths,
        pub(super) now: Cell<u64>,
        pub(super) app: App,
        sources: Sources,
        pub(super) term: Term,
    }

    impl World {
        /// A world at `start()` with one session file, `status` since `updated_ms`, and ccworld's
        /// hooks in the settings when `hooks` is set. Nothing has ticked yet.
        pub(super) fn new(status: &str, updated_ms: u64, hooks: bool) -> World {
            let tmp = Tmp::new();
            let home = tmp.0.clone();
            let paths = Paths {
                claude_dir: home.join(".claude"),
                state_dir: home.join("state"),
                home,
            };
            fs::create_dir_all(&paths.state_dir).unwrap();
            let born = start() - 60_000;
            let probe: Probe =
                Box::new(move |pids, _| pids.iter().map(|&p| (p, born / 1000)).collect());
            let sources = Sources::new(paths.clone(), probe, true, Slow::new(paths.clone()));
            let names = NamesFile::load(paths.names_file());
            let app = App::new(AppParts {
                fleet: Fleet::new(names.all(), start()),
                names,
                notifier: Notifier::new(start()),
                started_ms: start(),
                date: Box::new(|_| None),
            });
            let w = World {
                tmp,
                paths,
                now: Cell::new(start()),
                app,
                sources,
                term: Term::new(),
            };
            if hooks {
                let edit = install(&ccworld_json::parse("{}").unwrap(), "/opt/ccworld", false);
                write(&w.paths.settings_file(), &edit.value.to_pretty());
            }
            w.session(status, updated_ms);
            w
        }

        /// Writes the session file in Claude Code's key order.
        pub(super) fn session(&self, status: &str, updated_ms: u64) {
            let born = start() - 60_000;
            let text = format!(
                r#"{{"pid":{PID},"sessionId":"{SID}","cwd":"{CWD}","startedAt":{born},"procStart":"Fri Jan  2 02:59:00 2026","version":"2.1.335","peerProtocol":1,"kind":"interactive","entrypoint":"cli","name":"harbour","nameSource":"derived","nameSince":{born},"status":"{status}","updatedAt":{updated_ms},"statusUpdatedAt":{updated_ms}}}"#
            );
            write(
                &self.paths.sessions_dir().join(format!("{PID}.json")),
                &text,
            );
        }

        /// The session's transcript path, where Claude Code would keep it.
        pub(super) fn transcript(&self) -> PathBuf {
            self.paths
                .projects_dir()
                .join("-srv-harbour")
                .join(format!("{SID}.jsonl"))
        }

        pub(super) fn append_transcript(&self, line: &str) {
            let path = self.transcript();
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut f = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            writeln!(f, "{line}").unwrap();
        }

        /// Runs the hook as Claude Code would, now, with `payload` on stdin.
        pub(super) fn hook(&self, payload: &str) {
            let (events, statusline) = (self.paths.events_dir(), self.paths.statusline_dir());
            let uid = fs::metadata(&self.tmp.0).unwrap().uid();
            let dirs = HookDirs {
                events: &events,
                statusline: &statusline,
                uid,
            };
            run_hook(&mut payload.as_bytes(), &dirs, self.now.get());
        }

        /// The fields every hook payload starts with.
        pub(super) fn common(&self, event: &str) -> String {
            let transcript = self.transcript();
            let transcript = transcript.display();
            format!(
                r#""session_id":"{SID}","prompt_id":"p-1","transcript_path":"{transcript}","cwd":"{CWD}","permission_mode":"default","effort":{{"level":"high"}},"hook_event_name":"{event}""#
            )
        }

        /// Hands the app what the terminal answered, then ticks at `at`.
        pub(super) fn tick_at(&mut self, at: u64) {
            self.now.set(at);
            for input in self.term.poll_input(Duration::ZERO) {
                self.app.handle(&input, &mut self.term, at);
            }
            self.app
                .tick(&mut self.sources, &mut self.term, at)
                .unwrap();
        }

        /// Ticks every `TICK_MS` until the clock reads `at`, which is ticked last.
        pub(super) fn advance_to(&mut self, at: u64) {
            while self.now.get() + TICK_MS < at {
                let next = self.now.get() + TICK_MS;
                self.tick_at(next);
            }
            self.tick_at(at);
        }

        pub(super) fn advance(&mut self, ms: u64) {
            self.advance_to(self.now.get() + ms);
        }

        /// Presses `key` and hands it to the app at the current time.
        pub(super) fn press(&mut self, key: Key) {
            self.term.keys.push_back(Input::Key(key));
            let at = self.now.get();
            for input in self.term.poll_input(Duration::ZERO) {
                self.app.handle(&input, &mut self.term, at);
            }
        }

        pub(super) fn row(&self, row: u16) -> String {
            self.term.screen.row_text(row)
        }

        /// The whole screen, for failure messages.
        pub(super) fn shown(&self) -> String {
            (0..ROWS).map(|r| self.row(r) + "\n").collect()
        }
    }
}

/// R12, R34, R36, R50: a question shows on the ship and the top bar and sends one notice, and
/// its answer clears both without another.
#[test]
fn a_question_is_shown_counted_and_notified_once_until_answered() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    w.advance(1_000);
    let asked = w.now.get();
    let ask = format!(
        r#"{{{},"tool_name":"AskUserQuestion","tool_input":{{"questions":[{{"question":"Paint the hull red?","header":"Hull","options":[{{"label":"Red","description":"warm"}},{{"label":"Blue","description":"cool"}}],"multiSelect":false}}]}},"tool_use_id":"toolu_01Q"}}"#,
        w.common("PreToolUse")
    );
    w.hook(&ask);
    w.advance_to(asked + 40_000);
    assert_eq!(w.row(SHIP_ROW), "> harbour question 40s", "{}", w.shown());
    assert_eq!(
        w.row(0),
        " usage unknown · 1 session · 0 t/s · 1 need you",
        "{}",
        w.shown()
    );
    let notices = w.term.screen.notices().to_vec();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].body, "question waiting");
    assert_eq!(notices[0].title, "harbour needs you");

    let answer = format!(
        r#"{{{},"tool_name":"AskUserQuestion","tool_input":{{"questions":[]}},"tool_response":{{"answers":{{"Paint the hull red?":"Red"}}}},"tool_use_id":"toolu_01Q"}}"#,
        w.common("PostToolUse")
    );
    w.hook(&answer);
    w.advance(1_000);
    assert_eq!(w.row(SHIP_ROW), "> harbour", "{}", w.shown());
    assert!(w.term.screen.find("question").is_none(), "{}", w.shown());
    assert_eq!(
        w.row(0),
        " usage unknown · 1 session · 0 t/s · 0 need you",
        "{}",
        w.shown()
    );
    assert_eq!(w.term.screen.notices(), notices);
}

/// R12, R50: a permission prompt is labelled at once, and its notice names the tool but never
/// the command, since it may show on a lock screen.
#[test]
fn a_permission_prompt_is_labelled_at_once_and_its_notice_hides_the_command() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = format!(
        r#"{{{},"prompt":"tidy the deck"}}"#,
        w.common("UserPromptSubmit")
    );
    w.hook(&prompt);
    w.advance(1_000);
    let command = "rm -rf /srv/harbour/old-nets";
    let ask = format!(
        r#"{{{},"tool_name":"Bash","tool_input":{{"command":"{command}","description":"Remove the old nets"}},"permission_suggestions":[{{"type":"addRules","rules":[{{"toolName":"Bash","ruleContent":"rm:*"}}],"behavior":"allow","destination":"localSettings"}}]}}"#,
        w.common("PermissionRequest")
    );
    w.hook(&ask);
    w.advance(TICK_MS);
    assert_eq!(w.row(SHIP_ROW), "> harbour permission 0s", "{}", w.shown());
    w.advance(2 * TICK_MS);
    let notices = w.term.screen.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].body, "permission: Bash");
    for n in notices {
        assert!(!n.title.contains("rm ") && !n.body.contains("rm "), "{n:?}");
        assert!(
            !n.title.contains("old-nets") && !n.body.contains("old-nets"),
            "{n:?}"
        );
    }
}

/// R13, R16: without hooks the session file drives the ship: busy is working, a busy to idle
/// change is done, and looking at it (Enter, then the switch answered) anchors it.
#[test]
fn without_hooks_the_session_file_drives_the_ship_and_a_visit_anchors_it() {
    let mut w = World::new("idle", start() - 5_000, false);
    w.tick_at(start());
    assert_eq!(w.row(PANEL_ROW), " harbour · idle 0s", "{}", w.shown());
    w.advance(1_000);
    w.session("busy", w.now.get());
    w.advance(1_000);
    assert_eq!(w.row(PANEL_ROW), " harbour · working", "{}", w.shown());
    assert_eq!(w.row(SHIP_ROW), "> harbour", "{}", w.shown());
    w.advance(3_000);
    w.session("idle", w.now.get());
    w.advance(1_000);
    assert_eq!(w.row(SHIP_ROW), "> harbour done 1s", "{}", w.shown());
    assert!(w.row(0).contains(" · 1 need you"), "{}", w.shown());
    w.press(Key::Enter);
    w.advance(TICK_MS);
    assert_eq!(w.row(SHIP_ROW), "> harbour", "{}", w.shown());
    assert_eq!(w.row(PANEL_ROW), " harbour · idle 0s", "{}", w.shown());
    assert!(w.row(0).contains(" · 0 need you"), "{}", w.shown());
}

/// R15: with hooks, a session the file shows idle with no event since is anchored after
/// 5 s, and not a millisecond before: an interrupt fires no `Stop`.
#[test]
fn with_hooks_an_idle_file_and_no_event_for_5_s_anchors_the_ship() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = format!(
        r#"{{{},"prompt":"coil the ropes"}}"#,
        w.common("UserPromptSubmit")
    );
    w.hook(&prompt);
    w.advance(2_000);
    assert_eq!(w.row(PANEL_ROW), " harbour · working", "{}", w.shown());
    let idle = w.now.get();
    w.session("idle", idle);
    w.advance(1_000);
    w.advance_to(idle + 4_999);
    assert_eq!(w.row(PANEL_ROW), " harbour · working", "{}", w.shown());
    w.advance_to(idle + 5_000);
    assert_eq!(w.row(PANEL_ROW), " harbour · idle 0s", "{}", w.shown());
    assert!(w.row(0).contains(" · 0 need you"), "{}", w.shown());
}

/// A transcript `assistant` error line in Claude Code's key order, decoys first.
fn rate_limit_line(sec: u64, resets_at_s: u64) -> String {
    let decoy = r#""parentUuid":"p \"type\":\"user\",\"timestamp\":\"2001-01-01T00:00:00Z\",\"error\":\"server_error\"""#;
    let nested =
        r#""decoy":{"type":"user","timestamp":"2001-01-01T00:00:00Z","isApiErrorMessage":false}"#;
    let quota = format!(
        r#""quotaLimits":{{"status":"rejected","rateLimitType":"five_hour","resetsAt":{resets_at_s},"overageStatus":"rejected","overageDisabledReason":"org_level_disabled","isUsingOverage":false}}"#
    );
    format!(
        r#"{{{decoy},"isSidechain":false,"message":{{"id":"msg_e1","type":"message","role":"assistant","model":"<synthetic>",{nested},"content":[{{"type":"text","text":"limit reached"}}],"stop_reason":"stop_sequence","usage":{{"input_tokens":0,"output_tokens":0}}}},"requestId":"req_1","type":"assistant","uuid":"e-1","timestamp":"{}","sessionId":"{SID}","error":"rate_limit","apiErrorStatus":429,{quota},"isApiErrorMessage":true,"gitBranch":"main"}}"#,
        iso(sec)
    )
}

/// R14, R36: a rejected quota is a plan limit, not an error: the ship and the top bar say when
/// it resets, it is not counted as needing the person, and it sends one notice in all.
#[test]
fn a_plan_limit_shows_its_reset_without_asking_for_attention_and_notifies_once() {
    let mut w = World::new("busy", start() - 5_000, true);
    let resets = start() / 1000 + 2 * 3600;
    w.tick_at(start());
    w.advance(2_000);
    let line = rate_limit_line(2, resets);
    w.append_transcript(&line);
    w.advance(2_000);
    assert_eq!(
        w.row(SHIP_ROW),
        "> harbour limit · resets 05:00",
        "{}",
        w.shown()
    );
    assert_eq!(
        w.row(0),
        " plan limit · resets 05:00 · 1 session · 0 t/s · 0 need you",
        "{}",
        w.shown()
    );
    w.append_transcript(&line);
    w.advance(3_000);
    let notices = w.term.screen.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].title, "Plan limit reached");
    assert_eq!(notices[0].body, "resets 05:00");
}

/// Quitting gives the terminal back: the last bytes written are `LEAVE`, and the alternate
/// screen is gone.
#[test]
fn q_quits_and_the_last_bytes_leave_the_alternate_screen() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    assert!(w.term.screen.alt_screen());
    assert!(!w.term.screen.cursor_visible());
    w.press(Key::Char('q'));
    assert!(w.app.quit_requested());
    w.term.close();
    assert_eq!(w.term.last, LEAVE);
    assert!(!w.term.screen.alt_screen());
    assert!(w.term.screen.cursor_visible());
}
