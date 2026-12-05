//! Stories for the fleet keys: the arrows and `h j k l` over one, three and no ships, a window
//! switch that fails, and `q` and Ctrl-C from each screen. It must not know how the world is
//! built.

use ccworld_term::Key;
use ccworld_term::tty::LEAVE;

use super::world::{PANEL_ROW, PID, SID, State, World, sid, start};

/// The three ships of the walking stories, selected from the first.
const NAMES: [&str; 3] = ["harbour", "lantern", "anchorage"];

/// A world with three idle ships, ten seconds in, `lantern` selected.
fn three() -> World {
    let mut w = World::new("idle", start() - 5_000, true);
    w.other_session(42, &sid(1), "lantern", "idle", start() - 5_000);
    w.other_session(43, &sid(2), "anchorage", "idle", start() - 5_000);
    w.is_unknown();
    w.tick_at(start());
    w.advance(10_000);
    w
}

/// The ship the panel names.
fn chosen(w: &World) -> &'static str {
    let panel = w.row(PANEL_ROW);
    let named: Vec<_> = NAMES.iter().filter(|n| panel.contains(**n)).collect();
    assert_eq!(named.len(), 1, "{}", w.brief("no one ship chosen", &[]));
    named[0]
}

/// The ship chosen at the start and after each of `keys`, each pressed on its own.
fn walk(keys: &[Key]) -> Vec<&'static str> {
    let mut w = three();
    let mut seen = vec![chosen(&w)];
    for key in keys {
        w.press(*key);
        w.advance(400);
        seen.push(chosen(&w));
    }
    seen
}

/// R40: the arrows are `h j k l`.
#[test]
fn the_arrows_walk_as_h_j_k_and_l_do() {
    let same = [
        (Key::Right, Key::Char('l')),
        (Key::Left, Key::Char('h')),
        (Key::Down, Key::Char('j')),
        (Key::Up, Key::Char('k')),
    ];
    for (arrow, letter) in same {
        assert_eq!(walk(&[arrow; 5]), walk(&[letter; 5]), "{arrow:?}");
    }
}

/// R40: going right or left visits every ship and wraps, and left undoes right.
#[test]
fn going_sideways_visits_every_ship_wraps_and_is_undone_by_the_other_way() {
    let right = walk(&[Key::Right; 3]);
    let mut visited = right[..3].to_vec();
    visited.sort_unstable();
    let mut all = NAMES.to_vec();
    all.sort_unstable();
    assert_eq!(visited, all);
    assert_eq!(right[3], right[0], "the fourth step wraps to the first");
    let back = walk(&[Key::Right, Key::Left]);
    assert_eq!(back[2], back[0]);
    let left = walk(&[Key::Left; 3]);
    assert_eq!(left[3], left[0]);
    assert_eq!(left[1], right[2], "left walks the way right came");
}

/// R40: up from the top ship and down from the bottom one wrap to another ship; the keys
/// never leave the selection stuck at an edge.
#[test]
fn going_up_from_the_top_or_down_from_the_bottom_wraps_to_another_ship() {
    let up = walk(&[Key::Up]);
    assert_ne!(up[1], up[0], "{up:?}");
    let to_the_end = walk(&[Key::Char('l'), Key::Down]);
    assert_ne!(to_the_end[2], to_the_end[1], "{to_the_end:?}");
}

/// R40: with one ship the arrows and letters change nothing, and no window is asked for.
#[test]
fn with_one_ship_every_direction_key_keeps_it_selected() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(5_000);
    for key in [
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Char('h'),
        Key::Char('j'),
        Key::Char('k'),
        Key::Char('l'),
    ] {
        w.press(key);
        w.advance(400);
        w.sees(PANEL_ROW, "harbour ── idle");
        assert!(!w.app.quit_requested());
    }
}

/// R40: with no ship the arrows do nothing and the panel goes on saying so.
#[test]
fn with_no_ship_the_arrows_do_nothing() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.remove_session(PID);
    w.know(&[]);
    w.tick_at(start());
    w.advance(5_000);
    for key in [Key::Left, Key::Right, Key::Up, Key::Down] {
        w.press(key);
        w.advance(400);
        w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
        w.sees(0, "0 sessions");
    }
    assert!(!w.app.quit_requested());
}

/// R42: a switch the terminal refuses flashes the reason for five seconds, the ship stays
/// done, and nothing is visited.
#[test]
fn a_switch_that_fails_flashes_its_reason_for_five_seconds_and_visits_nothing() {
    let mut w = World::new("idle", start() - 5_000, false);
    w.tick_at(start());
    w.advance(1_000);
    w.is_unknown();
    w.session("busy", w.now.get());
    w.advance(4_000);
    w.session("idle", w.now.get());
    w.advance(1_000);
    w.shows("harbour done");
    w.term.switch_error = Some("no window".to_string());
    w.press(Key::Enter);
    w.advance(1_000);
    let words = "could not switch: no window";
    assert!(
        w.term.screen.find(words).is_some(),
        "{}",
        w.brief("no flash", &[])
    );
    w.shows("harbour done");
    w.advance(3_000);
    assert!(w.term.screen.find(words).is_some());
    w.advance(3_000);
    assert!(
        w.term.screen.find(words).is_none(),
        "{}",
        w.brief("flash stays", &[])
    );
    w.shows("harbour done");
    w.sees(0, "1 need you");
}

/// R60: leaving by `key` ends the run and gives the terminal back.
fn leaves_by(w: &mut World, key: Key) {
    let before = w.term.writes.len();
    w.press(key);
    w.advance(1_000);
    assert!(w.app.quit_requested(), "{key:?}");
    w.close();
    assert_eq!(w.term.writes[before..], [LEAVE.to_vec()]);
    assert!(!w.term.screen.alt_screen());
    assert!(w.term.screen.cursor_visible());
}

/// R60: Ctrl-C quits from the plain fleet, and so do `q` and Ctrl-C in a window too small.
#[test]
fn q_and_ctrl_c_quit_from_the_fleet_and_from_a_window_too_small() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    leaves_by(&mut w, Key::CtrlC);
    for key in [Key::Char('q'), Key::CtrlC] {
        let mut w = World::sized("idle", start() - 5_000, true, (100, 30), false);
        w.tick_at(start());
        w.advance(2_000);
        w.sees(15, "window too small");
        leaves_by(&mut w, key);
    }
}

/// R60: in the settings screen `q` closes it and the fleet shows again; only Ctrl-C quits.
#[test]
fn q_in_the_settings_screen_closes_it_without_quitting() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    w.shows("sea ice follows");
    w.press(Key::Char('q'));
    w.advance(1_000);
    assert!(!w.app.quit_requested());
    assert!(w.term.screen.find("sea ice follows").is_none());
    w.shows("harbour");
}

/// R43: in the rename editor `q` is a letter, Esc cancels it, Ctrl-C cancels it too, and only a
/// Ctrl-C with no editor open quits. Nothing is saved.
#[test]
fn rename_takes_q_as_a_letter_and_esc_and_ctrl_c_cancel_before_a_second_ctrl_c_quits() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.press(Key::Char('q'));
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "rename harbour: ");
    assert!(w.row(PANEL_ROW + 1).contains('q'));
    assert!(!w.app.quit_requested());
    w.press(Key::Esc);
    w.advance(1_000);
    assert!(w.term.screen.find("rename harbour").is_none());
    assert!(!w.app.quit_requested());
    w.press(Key::Char('r'));
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "rename harbour: ");
    w.press(Key::CtrlC);
    w.advance(1_000);
    assert!(w.term.screen.find("rename harbour").is_none());
    assert!(!w.app.quit_requested());
    assert_eq!(w.names_on_disk().get(SID), None);
    leaves_by(&mut w, Key::CtrlC);
}
