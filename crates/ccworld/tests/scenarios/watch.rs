//! Stories for the watch: a night is played, `w` opens the box and its lines are read. It must
//! not know how the logbook is laid out.

use ccworld_term::Key;

use super::world::{PID, SID, World, sid, start};

const MIN: u64 = 60_000;
/// The column the box's left edge is in at 136 columns, and its width.
const LEFT: usize = 18;
const WIDE: usize = 100;

/// The lines of the open box, borders, padding and trailing blanks cut.
fn lines(w: &World) -> Vec<String> {
    let rows: Vec<String> = (2..38)
        .map(|r| w.row(r).chars().skip(LEFT).take(WIDE).collect())
        .collect();
    rows.iter()
        .map(|row| {
            let inner: String = row.chars().skip(2).take(WIDE - 4).collect();
            if row.starts_with('┌') {
                row.trim_matches(['┌', '┐', '─', ' ']).to_owned()
            } else {
                inner.trim_end().to_owned()
            }
        })
        .collect()
}

/// The lines of the box that say something, without the rules under and over the rows.
fn words(w: &World) -> Vec<String> {
    lines(w)
        .into_iter()
        .filter(|l| !l.is_empty() && !l.starts_with(['─', '└']))
        .collect()
}

/// A hook payload from session `id` for `event`, with `extra` fields.
fn hook(w: &World, id: &str, event: &str, extra: &str) {
    w.hook(&format!(
        r#"{{"session_id":"{id}","prompt_id":"p-1","transcript_path":"/srv/none.jsonl","cwd":"/srv/x","permission_mode":"default","effort":{{"level":"high"}},"hook_event_name":"{event}"{extra}}}"#
    ));
}

fn prompt(w: &World, id: &str) {
    hook(w, id, "UserPromptSubmit", r#","prompt":"mend the nets""#);
}

fn ask(w: &World, id: &str) {
    hook(
        w,
        id,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    );
}

/// Ticks once, `at` after the start: hours pass without a frame between.
fn jump(w: &mut World, at: u64) {
    w.tick_at(start() + at);
    w.advance(1_000);
}

/// A night: lantern waits for a permission from 03:05 on, harbour and anchorage finish, dinghy
/// fails, and ccworld is closed from 04:00 to 05:00.
fn night() -> World {
    let mut w = World::new("idle", start() - 5_000, true);
    for (pid, n, name) in [(42, 1, "lantern"), (43, 2, "anchorage"), (44, 3, "dinghy")] {
        w.other_session(pid, &sid(n), name, "idle", start() - 5_000);
    }
    w.tick_at(start());
    w.advance(2_000);
    jump(&mut w, 5 * MIN);
    ask(&w, &sid(1));
    w.advance(1_000);
    jump(&mut w, 10 * MIN);
    for id in [SID.to_owned(), sid(2), sid(3)] {
        prompt(&w, &id);
    }
    w.advance(1_000);
    jump(&mut w, 20 * MIN);
    hook(&w, SID, "Stop", "");
    w.advance(1_000);
    jump(&mut w, 30 * MIN);
    hook(&w, &sid(3), "StopFailure", r#","error":"server_error""#);
    w.advance(1_000);
    jump(&mut w, 40 * MIN);
    hook(&w, &sid(2), "Stop", "");
    w.advance(1_000);
    w.advance_to(start() + 40 * MIN + 5_000);
    jump(&mut w, 60 * MIN);
    w.away(60 * MIN);
    jump(&mut w, 185 * MIN);
    w
}

fn open(w: &mut World) {
    w.press(Key::Char('w'));
    w.advance(1_000);
}

#[test]
fn a_night_with_a_wait_a_failure_two_finished_sessions_and_a_gap() {
    let mut w = night();
    open(&mut w);
    assert_eq!(
        words(&w),
        [
            "watch · last 12 hours",
            "2 finished · 1 waited for you, 2h in all · 1 failed",
            "the logbook knows from 03:00",
            "not watching 04:00-05:00",
            "  Session                                        Now          Waited  Latest",
            "› lantern                                        permission       2h  waiting since 03:05",
            "  anchorage                                      done                 finished 03:40",
            "  dinghy                                         error                failed 03:30",
            "  harbour                                        done                 finished 03:20",
            "[ ] span · j k row · Enter go · w/q/Esc close",
        ],
        "{:#?}",
        lines(&w)
    );
}

/// Every key the box knows does what it says, and no key reaches the harbour under it.
#[test]
fn the_boxs_keys_work_and_no_key_reaches_the_harbour() {
    let mut w = night();
    let panel = w.row(super::world::PANEL_ROW);
    open(&mut w);
    let title = |w: &World| words(w).first().cloned().unwrap_or_default();
    let chosen = |w: &World| words(w).into_iter().find(|l| l.starts_with('›')).unwrap();
    for (key, want) in [
        (Key::Char('['), "watch · last 4 hours"),
        (Key::Char('['), "watch · last 1 hour"),
        (Key::Char(']'), "watch · last 4 hours"),
        (Key::Char(']'), "watch · last 12 hours"),
        (Key::Char(']'), "watch · last 24 hours"),
    ] {
        w.press(key);
        w.advance(1_000);
        assert_eq!(title(&w), want, "{key:?}");
    }
    for (key, want) in [
        (Key::Char('j'), "anchorage"),
        (Key::Down, "dinghy"),
        (Key::Char('k'), "anchorage"),
        (Key::Up, "lantern"),
    ] {
        w.press(key);
        w.advance(1_000);
        assert!(chosen(&w).contains(want), "{key:?}: {}", chosen(&w));
    }
    for key in [
        Key::Tab,
        Key::BackTab,
        Key::Char('h'),
        Key::Char('l'),
        Key::Left,
        Key::Right,
        Key::Char('L'),
        Key::Char('r'),
        Key::Char('s'),
        Key::Char('u'),
        Key::Backspace,
    ] {
        w.press(key);
    }
    w.advance(1_000);
    assert!(w.app.watch_open() && !w.app.usage_open() && !w.app.settings_open());
    assert!(!w.app.quit_requested());
    assert_eq!(w.term.switches, [0_u32; 0]);
    w.press(Key::Enter);
    w.advance(1_000);
    assert_eq!(w.term.switches, [42]);
    for key in [Key::Char('w'), Key::Char('q'), Key::Esc] {
        if !w.app.watch_open() {
            open(&mut w);
        }
        w.advance(5_000);
        w.press(key);
        w.advance(5_000);
        assert!(!w.app.watch_open() && !w.app.quit_requested(), "{key:?}");
    }
    assert_eq!(w.row(super::world::PANEL_ROW), panel, "the selection moved");
}

/// A session that ended keeps its row, says so, and has no window to go to.
#[test]
fn enter_on_a_session_that_has_ended_says_why_it_cannot() {
    let mut w = night();
    w.remove_session(PID);
    w.event();
    w.advance(3_000);
    open(&mut w);
    w.press(Key::Char('j'));
    w.press(Key::Enter);
    w.advance(1_000);
    let said = words(&w);
    assert!(
        said.iter()
            .any(|l| l.starts_with("› 5e55a0a1 ") && l.contains("ended") && l.contains("left")),
        "{said:#?}"
    );
    assert_eq!(
        said.last().map(String::as_str),
        Some("5e55a0a1 has ended: there is no window to go to")
    );
    assert_eq!(w.term.switches, [0_u32; 0]);
}

/// What is logged while the box is open shows at its next reading, and not before.
#[test]
fn a_logbook_that_grows_is_read_again_after_ten_seconds() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    open(&mut w);
    let read_at = w.now.get();
    let summary = |w: &World| words(w).get(1).cloned().unwrap_or_default();
    assert_eq!(summary(&w), "nothing happened");
    ask(&w, SID);
    w.advance_to(read_at + 8_000);
    assert_eq!(summary(&w), "nothing happened");
    w.advance_to(read_at + 11_000);
    assert_eq!(summary(&w), "1 waited for you, <1m in all");
}

#[test]
fn a_logbook_that_is_gone_is_said() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    w.remove_logbook();
    open(&mut w);
    assert_eq!(
        words(&w),
        [
            "watch · last 12 hours",
            "no logbook yet",
            "[ ] span · j k row · Enter go · w/q/Esc close",
        ]
    );
}
