//! Stories for the keys: walking the fleet with Tab, renaming a session, and the settings
//! screen, each kept across a restart. It must not know how the world is built.

use ccworld_term::Key;

use super::world::{PANEL_ROW, PID, SID, State, World, sid, start};

/// A permission request from session `id` for the tool `tool`.
fn ask_permission(w: &World, id: &str, tool: &str) {
    let text = format!(
        r#"{{"session_id":"{id}","prompt_id":"p-2","transcript_path":"/srv/none.jsonl","cwd":"/srv/x","permission_mode":"default","effort":{{"level":"high"}},"hook_event_name":"PermissionRequest","tool_name":"{tool}","tool_input":{{}}}}"#
    );
    w.hook(&text);
}

/// R41: Tab walks the ships that need the person, oldest first, and Shift-Tab walks back; the
/// panel names the ship each lands on.
#[test]
fn tab_and_back_tab_walk_the_waiting_ships_oldest_first() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.other_session(42, &sid(1), "lantern", "idle", start() - 5_000);
    w.other_session(43, &sid(2), "anchorage", "idle", start() - 5_000);
    let fleet = |lantern, anchorage, chosen: &str| {
        [
            ("harbour", State::Idle, chosen == "harbour"),
            ("lantern", lantern, chosen == "lantern"),
            ("anchorage", anchorage, chosen == "anchorage"),
        ]
    };
    w.know(&fleet(State::Idle, State::Idle, ""));
    w.tick_at(start());
    w.advance(2_000);
    ask_permission(&w, &sid(2), "Bash");
    w.know_when(0, "1 need you", &fleet(State::Idle, State::Blocked, ""));
    w.advance(5_000);
    ask_permission(&w, &sid(1), "Edit");
    w.know_when(0, "2 need you", &fleet(State::Blocked, State::Blocked, ""));
    w.advance(3_000);
    w.sees(0, "3 sessions");
    w.sees(0, "2 need you");

    for (key, want) in [
        (Key::Tab, "anchorage"),
        (Key::Tab, "lantern"),
        (Key::Tab, "anchorage"),
        (Key::BackTab, "lantern"),
        (Key::BackTab, "anchorage"),
    ] {
        w.press(key);
        w.know(&fleet(State::Blocked, State::Blocked, want));
        w.advance(1_000);
        w.sees(PANEL_ROW, want);
    }
}

/// R42: Enter on a waiting ship asks for a switch to its window, and the panel keeps showing it.
#[test]
fn enter_on_a_waiting_ship_switches_without_leaving_the_fleet() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.other_session(42, &sid(1), "lantern", "idle", start() - 5_000);
    let fleet = |chosen| {
        [
            ("harbour", State::Idle, false),
            ("lantern", State::Blocked, chosen),
        ]
    };
    w.know(&[
        ("harbour", State::Idle, false),
        ("lantern", State::Idle, false),
    ]);
    w.tick_at(start());
    w.advance(2_000);
    ask_permission(&w, &sid(1), "Edit");
    w.know_when(0, "1 need you", &fleet(false));
    w.advance(3_000);
    w.press(Key::Tab);
    w.know(&fleet(true));
    w.advance(1_000);
    w.sees(PANEL_ROW, "lantern");
    w.press(Key::Enter);
    w.advance(2_000);
    w.sees(PANEL_ROW, "lantern");
    w.sees(0, "1 need you");
}

/// R43: renaming through the app takes wide and non-ASCII names, saves them, shows them on the
/// ship and panel, and a restarted ccworld still shows them.
#[test]
fn a_wide_non_ascii_rename_is_shown_and_kept_after_a_restart() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "rename harbour: ");
    for _ in 0.."harbour".len() {
        w.press(Key::Backspace);
    }
    for c in "港の船 café".chars() {
        w.press(Key::Char(c));
    }
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "港の船 café");
    w.press(Key::Enter);
    w.know(&[("港の船 café", State::Idle, true)]);
    w.advance(2_000);
    w.sees(PANEL_ROW, "港の船 café");
    w.shows("港の船 café");
    assert_eq!(w.names_on_disk().get(SID), Some("港の船 café"));

    w.restart();
    w.tick_at(start());
    w.advance(3_000);
    w.sees(PANEL_ROW, "港の船 café");
    w.shows("港の船 café");
    assert!(
        (1..PANEL_ROW).all(|r| !w.row(r).contains("harbour")),
        "{}",
        w.brief("the old name is back", &[])
    );
}

/// R43: Enter on an untouched name, Esc and Ctrl-C leave the name alone, and Ctrl-C inside
/// the editor does not quit.
#[test]
fn an_untouched_enter_esc_and_ctrl_c_leave_the_name_alone() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    for (close, typed) in [(Key::Enter, false), (Key::Esc, true), (Key::CtrlC, true)] {
        w.press(Key::Char('r'));
        w.advance(1_000);
        w.sees(PANEL_ROW + 1, "rename harbour: ");
        if typed {
            w.press(Key::Char('x'));
        }
        w.press(close);
        w.advance(1_000);
        w.sees(PANEL_ROW, "harbour ── idle");
        assert!(!w.app.quit_requested());
    }
    w.restart();
    w.tick_at(start());
    w.advance(3_000);
    w.sees(PANEL_ROW, "harbour ── idle");
}

/// R43: a session that ends while its name is being edited leaves no editor.
#[test]
fn a_session_that_ends_mid_rename_closes_the_editor_and_saves_nothing() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.press(Key::Char('z'));
    w.advance(1_000);
    w.remove_session(PID);
    w.know_when(0, "0 sessions", &[]);
    w.event();
    w.advance(3_000);
    w.press(Key::Enter);
    w.advance(1_000);
    w.sees(0, "0 sessions");
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    assert_eq!(
        w.names_on_disk().get(SID),
        None,
        "a name was saved for the ended session"
    );
    w.restart();
    w.tick_at(start());
    w.advance(2_000);
    w.sees(0, "0 sessions");
}

/// R43: Enter pressed in the very tick that first sees the session end saves nothing: the tick
/// polls the sessions before it handles the keys, so the editor is already closed.
#[test]
fn enter_in_the_tick_that_first_sees_the_session_end_saves_nothing() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    // The session files are read once a second: at start, +1 s and +2 s.
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.press(Key::Char('z'));
    w.advance(400);
    w.remove_session(PID);
    w.know_when(0, "0 sessions", &[]);
    w.event();
    // +2.6 s and +2.8 s still hold the session; +3 s is the tick that reads the files again.
    w.advance(400);
    w.sees(0, "1 session");
    w.press(Key::Enter);
    w.advance(200);
    w.sees(0, "0 sessions");
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    assert_eq!(
        w.names_on_disk().get(SID),
        None,
        "a name was saved for the ended session"
    );
}

/// R43: Enter in a tick that reads the session files, with the editor's session still there,
/// saves the rename: the poll ahead of the key does not close a live editor.
#[test]
fn enter_in_a_tick_that_reads_the_files_still_saves_a_live_rename() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    // The session files are read once a second: at start, +1 s and +2 s, and next at +3 s.
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.press(Key::Char('z'));
    w.advance(800);
    w.press(Key::Enter);
    w.advance(200);
    assert_eq!(w.names_on_disk().get(SID), Some("harbourz"));
    w.advance(1_000);
    w.sees(0, "1 session");
    w.shows("harbourz");
}

/// ADR19: each settings row can be walked and changed, the change is saved, and a restart
/// reads it back.
#[test]
fn a_changed_setting_is_saved_and_kept_after_a_restart() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    w.shows("sea ice follows");
    w.shows("auto (5-hour if your plan has one)");
    w.shows("ice starts at");
    w.shows("notifications");
    w.press(Key::Char('l'));
    w.advance(1_000);
    w.shows("5-hour limit");
    w.shows("75% of the limit");
    w.press(Key::Char('j'));
    w.press(Key::Char('l'));
    w.advance(1_000);
    w.shows("80% of the limit");
    // Notifications sit one row below where the ice starts.
    w.press(Key::Char('j'));
    w.press(Key::Enter);
    w.advance(1_000);
    w.shows("off");
    w.press(Key::Char('k'));
    w.press(Key::Char('k'));
    w.press(Key::Char('h'));
    w.press(Key::Char('h'));
    w.advance(1_000);
    w.shows("7-day limit");
    w.press(Key::Esc);
    w.advance(1_000);
    assert!(w.term.screen.find("sea ice follows").is_none());

    w.restart();
    w.tick_at(start());
    w.press(Key::Char('s'));
    w.advance(2_000);
    w.shows("7-day limit");
    w.shows("80% of the limit");
    w.shows("off");
    w.press(Key::Char('q'));
    w.advance(1_000);
    assert!(w.term.screen.find("sea ice follows").is_none());
    assert!(!w.app.quit_requested());
}
