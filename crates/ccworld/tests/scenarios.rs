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
use world::{PANEL_ROW, SID, World, iso, start};

/// The world each story runs in. `cfg(test)` marks it as test support, where the bar lets an
/// unwrap fail a story as it would fail a test.
#[cfg(test)]
mod world {
    use std::cell::Cell;
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use ccworld::app::run::{TICK_MS, run};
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
    use ccworld::prefs::PrefsFile;
    use ccworld_term::{Input, Key, Terminal};

    const COLS: u16 = 136;
    const ROWS: u16 = 40;
    /// The panel's top border, which names the selected session and its state.
    pub(super) const PANEL_ROW: u16 = ROWS - 3;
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

    mod report;
    mod term;
    use report::report;
    pub(super) use term::Term;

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
                config_dir: home.join("config"),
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
                prefs: PrefsFile::load(paths.prefs_file()),
                uid: 0,
                home: String::new(),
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
            let file = self.paths.sessions_dir().join(format!("{PID}.json"));
            write(&file, &text);
        }

        /// The session's transcript path, where Claude Code would keep it.
        pub(super) fn transcript(&self) -> PathBuf {
            let file = format!("-srv-harbour/{SID}.jsonl");
            self.paths.projects_dir().join(file)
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

        /// Hands the app what the terminal answered and the keys pressed, then ticks at `at`
        /// unless the app quit, as the main loop does.
        pub(super) fn tick_at(&mut self, at: u64) {
            self.now.set(at);
            for input in self.term.poll_input(Duration::ZERO) {
                self.app.handle(&input, &mut self.term, at);
            }
            if self.app.quit_requested() {
                return;
            }
            self.app
                .tick(&mut self.sources, &mut self.term, at)
                .unwrap();
        }

        /// Runs the real main loop on a clock frozen at the world's time; it must return itself.
        pub(super) fn run_loop(&mut self) {
            let at = self.now.get();
            let (app, src, term) = (&mut self.app, &mut self.sources, &mut self.term);
            run(app, src, term, &move || at, Some(1_000)).unwrap();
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

        /// Presses `key`; the next tick hands it to the app.
        pub(super) fn press(&mut self, key: Key) {
            self.term.keys.push_back(Input::Key(key));
        }

        pub(super) fn row(&self, row: u16) -> String {
            self.term.screen.row_text(row)
        }

        /// Fails unless `row` holds `want`.
        #[track_caller]
        pub(super) fn sees(&self, row: u16, want: &str) {
            let got = self.row(row);
            let rows = [(row, format!("contains {want:?}"), got.clone())];
            let summary = format!("row {row} lacks {want:?}");
            assert!(got.contains(want), "{}", self.brief(&summary, &rows));
        }

        /// Fails unless a label row of the picture (between the bars) holds `want`.
        #[track_caller]
        pub(super) fn shows(&self, want: &str) {
            let found = (1..ROWS - 3).any(|r| self.row(r).contains(want));
            let rows: Vec<_> = (1..ROWS - 3)
                .map(|r| (r, format!("contains {want:?}"), self.row(r)))
                .collect();
            let summary = format!("no label row holds {want:?}");
            assert!(found, "{}", self.brief(&summary, &rows));
        }

        /// A failure message for the rows that differ at the current tick.
        pub(super) fn brief(&self, summary: &str, rows: &[(u16, String, String)]) -> String {
            let tick = (self.now.get() - start()) / TICK_MS;
            let verbose = std::env::var("E2E_VERBOSE").is_ok_and(|v| v == "1");
            report(summary, rows, tick, &self.shown(), verbose)
        }

        /// The whole screen, for `E2E_VERBOSE=1`.
        fn shown(&self) -> String {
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
    w.shows("harbour question 40s");
    w.sees(0, "usage unknown · 1 session · 0 t/s · 1 need you");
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
    w.shows("harbour");
    assert!(
        w.term.screen.find("question").is_none(),
        "{}",
        w.brief("question shown", &[])
    );
    w.sees(0, "usage unknown · 1 session · 0 t/s · 0 need you");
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
    w.shows("harbour permission 0s");
    w.advance(2 * TICK_MS);
    let notices = w.term.screen.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].body, "permission: Bash");
    for n in notices {
        let words = format!("{} {}", n.title, n.body);
        assert!(
            !words.contains("rm -rf") && !words.contains("old-nets"),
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
    w.sees(PANEL_ROW, "harbour ── idle 0s");
    w.advance(1_000);
    w.session("busy", w.now.get());
    w.advance(1_000);
    w.sees(PANEL_ROW, "harbour ── working");
    w.shows("harbour");
    w.advance(3_000);
    w.session("idle", w.now.get());
    w.advance(1_000);
    w.shows("harbour done 1s");
    let want = vec![(0, "need you 1".to_string(), w.row(0))];
    assert!(
        w.row(0).contains(" · 1 need you"),
        "{}",
        w.brief("count", &want)
    );
    w.press(Key::Enter);
    w.advance(TICK_MS);
    w.shows("harbour done 1s");
    w.advance(TICK_MS);
    w.shows("harbour");
    assert!(
        w.term.screen.find("done").is_none(),
        "{}",
        w.brief("done shown", &[])
    );
    w.sees(PANEL_ROW, "harbour ── idle 0s");
    let want = vec![(0, "need you 0".to_string(), w.row(0))];
    assert!(
        w.row(0).contains(" · 0 need you"),
        "{}",
        w.brief("count", &want)
    );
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
    w.sees(PANEL_ROW, "harbour ── working");
    let idle = w.now.get();
    w.session("idle", idle);
    w.advance(1_000);
    w.advance_to(idle + 4_999);
    w.sees(PANEL_ROW, "harbour ── working");
    w.advance_to(idle + 5_000);
    w.sees(PANEL_ROW, "harbour ── idle 0s");
    w.sees(0, "usage unknown · 1 session · 0 t/s · 0 need you");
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
    w.shows("harbour limit · resets 05:00");
    w.sees(
        0,
        "plan limit · resets 05:00 · 1 session · 0 t/s · 0 need you",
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
    // Idle, so the panel reads `idle Ns` and any frame drawn after `q` would differ.
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    assert!(w.term.screen.alt_screen());
    assert!(!w.term.screen.cursor_visible());
    let before = w.term.writes.len();
    w.press(Key::Char('q'));
    w.advance(2_000);
    assert!(w.app.quit_requested());
    assert_eq!(
        w.term.writes.len(),
        before,
        "nothing is drawn once q is read"
    );
    w.term.close();
    assert_eq!(w.term.writes[before..], [LEAVE.to_vec()]);
    assert!(!w.term.screen.alt_screen());
    assert!(w.term.screen.cursor_visible());
}

/// A termination signal ends the real loop at its first poll without drawing, and the terminal
/// is then given back with `LEAVE` last.
#[test]
fn a_termination_signal_ends_the_loop_and_the_screen_is_given_back() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    let before = w.term.writes.len();
    w.term.signalled = Some(15);
    w.run_loop();
    assert_eq!(
        w.term.writes.len(),
        before,
        "nothing is drawn after the signal"
    );
    w.term.close();
    assert_eq!(w.term.writes[before..], [LEAVE.to_vec()]);
    assert!(!w.term.screen.alt_screen());
}

/// A miss names its row and tick on a few lines, and the screen stays out of it.
#[test]
#[should_panic(
    expected = "row 0 lacks \"nonsense\" (tick 0, 1 differing rows)\nrow 0 want: contains"
)]
fn a_missed_row_check_panics_with_the_short_report() {
    let w = World::new("busy", start() - 5_000, true);
    w.sees(0, "nonsense");
}
