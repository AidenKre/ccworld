//! Stories for the states a fleet can be in: none, many, a plan waiting, an error, ended, and
//! sessions that start and end while ccworld runs. It must not know how the world is built.

use ccworld::ui::marker::{DIM, FLARE, LIT};
use ccworld_term::{Key, Rgb, Style};

use super::world::{COLS, PANEL_ROW, PID, SID, State, World, sid, start};

/// Hook payload for `event` with `extra` fields after the common ones.
fn payload(w: &World, event: &str, extra: &str) -> String {
    format!("{{{}{extra}}}", w.common(event))
}

/// R36: with no session files the top bar counts none and the panel says nothing is running.
#[test]
fn an_empty_fleet_says_so_in_the_bar_and_the_panel() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.remove_session(PID);
    w.know(&[]);
    w.tick_at(start());
    w.advance(10_000);
    w.sees(0, "usage unknown · 0 sessions · 0/min · 0 need you");
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    w.press(Key::Tab);
    w.press(Key::Char('j'));
    w.press(Key::Enter);
    w.advance(2_000);
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    assert_eq!(w.term.screen.notices(), []);
}

/// R12: a plan waiting for approval is a blocked ship that names the plan, counts as needing
/// the person, and sends one notice; approving it clears all three.
#[test]
fn a_plan_waiting_for_approval_is_shown_counted_and_cleared_by_approval() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(1_000);
    let ask = payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"ExitPlanMode","tool_input":{"plan":"1. Mend the nets","planFilePath":"/srv/harbour/plan.md"}"#,
    );
    w.hook(&ask);
    w.know_when(0, "1 need you", &[("harbour", State::Blocked, true)]);
    w.advance(3_000);
    w.shows("harbour plan");
    w.sees(PANEL_ROW, "plan ready for approval");
    w.sees(0, "usage unknown · 1 session · 0/min · 1 need you");
    let notices = w.term.screen.notices().to_vec();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].title, "harbour needs you");

    let approved = payload(
        &w,
        "PostToolUse",
        r#","tool_name":"ExitPlanMode","tool_input":{},"tool_response":{"plan":"1. Mend the nets"},"tool_use_id":"toolu_01P""#,
    );
    w.hook(&approved);
    w.know(&[("harbour", State::Working, true)]);
    w.advance(2_000);
    w.sees(0, "0 need you");
    assert!(w.term.screen.find("plan ready").is_none());
    assert_eq!(w.term.screen.notices(), notices);
}

/// R50: a second prompt while one is already waiting is the same event: it sends no second
/// notice, even though its words would differ.
#[test]
fn a_second_permission_prompt_while_blocked_sends_no_second_notice() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(1_000);
    let first = payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    );
    w.hook(&first);
    w.know_when(0, "1 need you", &[("harbour", State::Blocked, true)]);
    w.advance(3_000);
    let notices = w.term.screen.notices().to_vec();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].body, "permission: Bash");
    let second = payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"Edit","tool_input":{}"#,
    );
    w.hook(&second);
    w.advance(10_000);
    w.sees(0, "1 need you");
    assert_eq!(w.term.screen.notices(), notices);
}

/// R50: a failed turn turns the ship to error with the cause on the panel, counts it, and
/// sends one notice; a second failure is the same event and sends no more.
#[test]
fn a_failed_turn_shows_the_error_and_sends_one_notice() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    let prompt = payload(&w, "UserPromptSubmit", r#","prompt":"haul the sails""#);
    w.hook(&prompt);
    w.know_when(PANEL_ROW, "working", &[("harbour", State::Working, true)]);
    w.advance(2_000);
    w.sees(PANEL_ROW, "working");
    let fail = payload(
        &w,
        "StopFailure",
        r#","error":"server_error","error_details":"500 Internal Server Error","last_assistant_message":"API Error: 500""#,
    );
    w.hook(&fail);
    w.know_when(0, "1 need you", &[("harbour", State::Error, true)]);
    w.advance(3_000);
    w.shows("harbour error");
    w.sees(PANEL_ROW, "error");
    w.sees(0, "usage unknown · 1 session · 0/min · 1 need you");
    w.advance(10_000);
    let notices = w.term.screen.notices().to_vec();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].title, "harbour stopped with an error");
    let again = payload(
        &w,
        "StopFailure",
        r#","error":"max_output_tokens","error_details":"too long","last_assistant_message":"cut off""#,
    );
    w.hook(&again);
    w.advance(10_000);
    assert_eq!(w.term.screen.notices(), notices);
}

/// R10: a session that ends with `SessionEnd` and whose file is gone leaves the sea; the bar
/// counts none and the panel says nothing is running.
#[test]
fn an_ended_session_leaves_the_bar_the_labels_and_the_panel() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(3_000);
    w.shows("harbour");
    w.sees(0, "1 session");
    let end = payload(&w, "SessionEnd", r#","reason":"prompt_input_exit""#);
    w.hook(&end);
    w.remove_session(PID);
    w.know_when(0, "0 sessions", &[]);
    w.event();
    w.advance(3_000);
    w.sees(0, "usage unknown · 0 sessions · 0/min · 0 need you");
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    w.advance(30_000);
    assert!(
        (1..PANEL_ROW).all(|r| !w.row(r).contains("harbour")),
        "{}",
        w.brief("a label of the ended session is still shown", &[])
    );
}

/// R10: sessions starting and ending while ccworld runs change the count and the labels at
/// each step.
#[test]
fn sessions_starting_and_ending_while_running_change_the_count_and_labels() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(3_000);
    w.sees(0, "1 session ·");
    w.other_session(42, &sid(1), "lantern", "idle", w.now.get());
    w.know_when(
        0,
        "2 sessions",
        &[
            ("harbour", State::Idle, true),
            ("lantern", State::Idle, false),
        ],
    );
    w.event();
    w.advance(3_000);
    w.sees(0, "2 sessions");
    w.shows("lantern");
    w.shows("harbour");
    w.other_session(43, &sid(2), "anchorage", "idle", w.now.get());
    w.know_when(
        0,
        "3 sessions",
        &[
            ("harbour", State::Idle, true),
            ("lantern", State::Idle, false),
            ("anchorage", State::Idle, false),
        ],
    );
    w.event();
    w.advance(3_000);
    w.sees(0, "3 sessions");
    w.shows("anchorage");
    w.remove_session(42);
    w.know_when(
        0,
        "2 sessions",
        &[
            ("harbour", State::Idle, true),
            ("anchorage", State::Idle, false),
        ],
    );
    w.event();
    w.advance(3_000);
    w.sees(0, "2 sessions");
    w.remove_session(PID);
    w.know_when(0, "1 session ·", &[("anchorage", State::Idle, true)]);
    w.event();
    w.advance(30_000);
    w.sees(0, "1 session ·");
    w.shows("anchorage");
    assert!(
        (1..PANEL_ROW).all(|r| !w.row(r).contains("lantern") && !w.row(r).contains("harbour")),
        "{}",
        w.brief("an ended session is still labelled", &[])
    );
}

/// R35: more sessions than fit show a capped crowd and say in the top bar how many ships are
/// out of sight.
#[test]
fn more_sessions_than_fit_show_a_cap_and_count_the_hidden_ships() {
    let mut w = World::new("idle", start() - 5_000, true);
    let names: Vec<String> = (0..14).map(|n| format!("pier{n:02}")).collect();
    for (n, name) in (0_u32..).zip(&names) {
        w.other_session(100 + n, &sid(n), name, "idle", start() - 5_000);
    }
    let mut fleet = vec![("harbour", State::Idle, false)];
    fleet.extend(names.iter().map(|n| (n.as_str(), State::Idle, false)));
    w.know(&fleet);
    w.tick_at(start());
    w.advance(10_000);
    w.sees(0, "15 sessions");
    w.sees(0, "+3 hidden");
}

/// A hook payload of `event` for session `id`, with `extra` fields after the common ones.
fn hook_for(id: &str, event: &str, extra: &str) -> String {
    format!(
        r#"{{"session_id":"{id}","prompt_id":"p-1","transcript_path":"/srv/none.jsonl","cwd":"/srv/x","permission_mode":"default","effort":{{"level":"high"}},"hook_event_name":"{event}"{extra}}}"#
    )
}

/// R32, R34: in a crowd where every ship waits on a permission and the selection moves about,
/// the marker is drawn in most frames and every frame still shows the ships' labels, each at its
/// own place: the marker never takes a label's cells, and labels may lie against its brackets.
#[test]
fn the_selection_marker_never_cuts_a_blocked_ships_label() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_947);
    let names = ["lantern", "anchorage", "pier", "quay", "cove", "dock"];
    for (n, name) in (1_u32..).zip(names) {
        w.other_session(41 + n, &sid(n), name, "idle", w.now.get());
    }
    w.event();
    w.advance(3_000);
    w.hook(&hook_for(SID, "UserPromptSubmit", r#","prompt":"go""#));
    for n in 1..=6 {
        w.hook(&hook_for(&sid(n), "UserPromptSubmit", r#","prompt":"go""#));
        w.hook(&hook_for(
            &sid(n),
            "PermissionRequest",
            r#","tool_name":"Bash","tool_input":{}"#,
        ));
    }
    // The fleet is large and the selection moves, so the rules' one-ship picture does not apply.
    w.is_unknown();
    let mut selected_frames = 0;
    for n in 0..300_usize {
        if n % 25 == 0 {
            // In this order the presses take the selection over five of the six blocked ships,
            // and the cells it changes stay within the budget (rule 6).
            w.press(Key::Char(['l', 'j', 'h', 'k'][(n / 25) % 4]));
        }
        w.advance(100);
        let cells = w.term.screen.cells();
        let (frame, _) = frame_beside_text(cells, usize::from(COLS), usize::from(PANEL_ROW));
        selected_frames += usize::from(frame);
        let shown = names
            .iter()
            .filter(|name| (1..PANEL_ROW).any(|r| w.row(r).contains(*name)))
            .count();
        assert!(shown >= 3, "{}", w.brief("the labels were cut away", &[]));
    }
    assert!(selected_frames > 100, "the selection stays visible");
}

/// Whether any cell above row `limit` of `cells` (`cols` wide) shows a colour of the selection
/// marker's brackets, and whether such a cell has a letter or digit of a label in the cell
/// beside it. The marker keeps a free cell between itself and every label. A cell shows its
/// background, and its foreground only through a glyph: the encoder leaves a space in whatever
/// foreground the terminal already holds, which a space never draws.
fn frame_beside_text(
    cells: &[Option<(char, Style, usize)>],
    cols: usize,
    limit: usize,
) -> (bool, bool) {
    let marker = [FLARE, LIT, DIM];
    let line = |at: Option<usize>| {
        matches!(at.and_then(|i| cells.get(i)), Some(Some((ch, st, _)))
            if marker.contains(&st.bg) || (*ch != ' ' && marker.contains(&st.fg)))
    };
    let text = |at: Option<usize>| matches!(at.and_then(|i| cells.get(i)), Some(Some((ch, _, _))) if ch.is_ascii_alphanumeric());
    let mut seen = false;
    for at in 0..(limit * cols).min(cells.len()) {
        if line(Some(at)) {
            seen = true;
            if text(at.checked_sub(1)) || text(Some(at + 1)) {
                return (true, true);
            }
        }
    }
    (seen, false)
}

/// A space in a marker colour's foreground beside a label is blank sea and no cut, as at tick 35
/// of the crowd above; a bracket's glyph or background in that colour beside a label is one.
#[test]
fn only_a_drawn_bracket_beside_a_label_counts_as_a_cut() {
    let style = |fg, bg| Style {
        fg,
        bg,
        bold: false,
    };
    let sea = Rgb::new(6, 16, 35);
    let label = Some(('p', style(Rgb::new(240, 244, 250), Rgb::new(4, 8, 18)), 0));
    let free = Some((' ', style(sea, sea), 0));
    // One row: the cell under test right of the label, or a free cell further off.
    let row = |ch: char, fg, bg, apart: bool| {
        let cell = Some((ch, style(fg, bg), 0));
        if apart {
            [label, free, cell]
        } else {
            [free, label, cell]
        }
    };
    let bracket = '\u{1CD27}';
    assert_eq!(
        frame_beside_text(&row(' ', FLARE, sea, false), 3, 1),
        (false, false)
    );
    for colour in [FLARE, LIT, DIM] {
        assert_eq!(
            frame_beside_text(&row(bracket, colour, sea, false), 3, 1),
            (true, true)
        );
        assert_eq!(
            frame_beside_text(&row(' ', sea, colour, false), 3, 1),
            (true, true)
        );
        assert_eq!(
            frame_beside_text(&row(bracket, colour, sea, true), 3, 1),
            (true, false)
        );
        assert_eq!(
            frame_beside_text(&row(bracket, sea, sea, false), 3, 1),
            (false, false)
        );
    }
}

/// R12 (owner-delegated default of 2026-12-06): with hooks, the session file going from
/// `waiting` to `busy` after a permission prompt opened means it was approved, so a long tool
/// does not keep a stale `permission` label until its result; a second prompt blocks again.
#[test]
fn approving_a_permission_prompt_clears_the_ship_when_the_file_turns_busy() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(1_000);
    let ask = |w: &World, tool: &str| {
        let extra = format!(r#","tool_name":"{tool}","tool_input":{{}}"#);
        payload(w, "PermissionRequest", &extra)
    };
    w.session("waiting", w.now.get());
    let first = ask(&w, "Bash");
    w.hook(&first);
    w.know_when(0, "1 need you", &[("harbour", State::Blocked, true)]);
    w.advance(3_000);
    w.sees(PANEL_ROW, "wants Bash");

    w.session("busy", w.now.get());
    w.know_when(0, "0 need you", &[("harbour", State::Working, true)]);
    w.advance(3_000);
    w.sees(PANEL_ROW, "working");
    w.sees(0, "0 need you");

    w.advance(1_000);
    w.session("waiting", w.now.get());
    let second = ask(&w, "Edit");
    w.hook(&second);
    w.know_when(0, "1 need you", &[("harbour", State::Blocked, true)]);
    w.advance(3_000);
    w.sees(PANEL_ROW, "wants Edit");
}

/// R12: the same file change never clears a question; only its answer does.
#[test]
fn a_busy_file_does_not_clear_a_waiting_question() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(1_000);
    w.session("waiting", w.now.get());
    let ask = payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"which?"}]}"#,
    );
    w.hook(&ask);
    w.know_when(0, "1 need you", &[("harbour", State::Blocked, true)]);
    w.advance(3_000);
    w.session("busy", w.now.get());
    w.advance(5_000);
    w.sees(0, "1 need you");
    w.sees(PANEL_ROW, "asks: which?");
}
