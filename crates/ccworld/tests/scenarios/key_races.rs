//! Stories where the map keys meet odd orderings: keys pressed in the same tick, sessions that
//! end or finish around an open editor or a pending window switch, and the walk in both
//! picture sizes. It must not know how the world is built.

use ccworld::app::run::TICK_MS;
use ccworld_term::Key;

use super::world::{PANEL_ROW, PID, SID, World, sid, start};

/// The names of the three ships these stories run, and the lighthouse, a cell of the walk too.
const NAMES: [&str; 4] = ["harbour", "lantern", "anchorage", "lighthouse"];

/// Pid of the second ship, `lantern`.
const LANTERN: u32 = 42;

/// A world of `size` with three idle ships, ten seconds in; hooks only when `hooks`.
fn three(size: (u16, u16), text_scale: bool, hooks: bool) -> World {
    let mut w = World::sized("idle", start() - 5_000, hooks, size, text_scale);
    w.other_session(LANTERN, &sid(1), "lantern", "idle", start() - 5_000);
    w.other_session(43, &sid(2), "anchorage", "idle", start() - 5_000);
    w.tick_at(start());
    w.advance(10_000);
    w
}

/// The one ship the panel names, in a window of `rows` rows: 40 for the coarse picture, 80 for
/// the fine one, whose text is twice as large, each char followed by the cell it covers.
fn chosen(w: &World, rows: u16) -> &'static str {
    let k = rows / 40;
    let panel = w.row(rows - 3 * k);
    let spaced = |n: &str| -> String {
        if k == 1 {
            n.to_string()
        } else {
            n.chars().flat_map(|c| [c, ' ']).collect()
        }
    };
    let named: Vec<_> = NAMES
        .iter()
        .filter(|n| panel.contains(&spaced(n)))
        .collect();
    assert_eq!(named.len(), 1, "{}", w.brief("no one ship chosen", &[]));
    named[0]
}

/// The ship chosen after each of `keys`, pressed one at a time.
fn walk(w: &mut World, rows: u16, keys: &[Key]) -> Vec<&'static str> {
    let mut seen = vec![chosen(w, rows)];
    for key in keys {
        w.press(*key);
        w.advance(400);
        seen.push(chosen(w, rows));
    }
    seen
}

/// R40: the walk is the same in the coarse picture and the fine, twice-as-large one, so the
/// doubled pixel positions never change which ship is nearest.
#[test]
fn the_walk_is_the_same_in_the_coarse_and_the_fine_picture() {
    let keys = [
        Key::Right,
        Key::Right,
        Key::Down,
        Key::Left,
        Key::Up,
        Key::Up,
        Key::Left,
        Key::Down,
        Key::Right,
        Key::Down,
        Key::Down,
        Key::Left,
    ];
    let mut coarse = three((136, 40), false, true);
    let mut fine = three((272, 80), true, true);
    assert_eq!(walk(&mut coarse, 40, &keys), walk(&mut fine, 80, &keys));
}

/// R40: keys pressed together in one tick each move the selection, as if pressed apart.
#[test]
fn keys_pressed_in_one_tick_each_move_the_selection() {
    let keys = [Key::Right, Key::Down, Key::Char('h'), Key::Up, Key::Right];
    let apart = walk(&mut three((136, 40), false, true), 40, &keys);
    let mut w = three((136, 40), false, true);
    for key in keys {
        w.press(key);
    }
    w.advance(400);
    assert_eq!(chosen(&w, 40), *apart.last().unwrap(), "{apart:?}");
}

/// A world with `harbour` and `lantern` both done (no hooks: busy then idle), ten seconds in.
fn two_done() -> World {
    let mut w = World::new("idle", start() - 5_000, false);
    w.other_session(LANTERN, &sid(1), "lantern", "idle", start() - 5_000);
    w.tick_at(start());
    w.advance(1_000);
    w.session("busy", w.now.get());
    w.other_session(LANTERN, &sid(1), "lantern", "busy", w.now.get());
    w.advance(3_000);
    w.session("idle", w.now.get());
    w.advance(1_000);
    w.other_session(LANTERN, &sid(1), "lantern", "idle", w.now.get());
    w.advance(1_000);
    w.shows("harbour done");
    w.shows("lantern done");
    w.sees(0, "2 need you");
    w
}

/// R42: Enter then a move in the same tick switches to the first ship's window and visits only
/// that ship once the switch is answered, though the selection moved before the answer came.
#[test]
fn a_switch_answered_after_the_selection_moved_visits_the_ship_it_was_for() {
    let mut w = two_done();
    let first = chosen(&w, 40);
    let (other, other_pid, first_pid) = if first == "harbour" {
        ("lantern", LANTERN, PID)
    } else {
        ("harbour", PID, LANTERN)
    };
    w.press(Key::Enter);
    w.press(Key::Tab);
    w.advance(3 * TICK_MS);
    assert_eq!(w.term.switches, [first_pid]);
    assert_eq!(chosen(&w, 40), other);
    w.sees(0, "1 need you");
    w.shows(&format!("{other} done"));
    assert!(
        w.term.screen.find(&format!("{first} done")).is_none(),
        "{}",
        w.brief("the switched ship is still done", &[])
    );
    assert_ne!(other_pid, first_pid);
}

/// R42: Enter on a done ship whose session ends before the switch is answered visits nothing
/// and leaves the other done ship selected and waiting.
#[test]
fn a_switch_answered_after_its_session_ended_visits_nothing_else() {
    let mut w = two_done();
    let first = chosen(&w, 40);
    let (gone_pid, other) = if first == "harbour" {
        (PID, "lantern")
    } else {
        (LANTERN, "harbour")
    };
    w.press(Key::Enter);
    w.remove_session(gone_pid);
    w.event();
    w.advance(4_000);
    w.sees(0, "1 session");
    w.sees(0, "1 need you");
    w.shows(&format!("{other} done"));
    assert_eq!(chosen(&w, 40), other);
}

/// R41, R42: Tab and Shift-Tab walk the done ships oldest first; a ship visited by Enter
/// leaves the queue, and both keys then hold on the one that is left.
#[test]
fn a_visited_ship_leaves_the_queue_tab_walks() {
    let mut w = two_done();
    // `harbour` finished a second before `lantern`, so it heads the queue: from `lantern`,
    // the queue's tail, Tab wraps to it.
    if chosen(&w, 40) == "lantern" {
        w.press(Key::Tab);
        w.advance(400);
    }
    assert_eq!(chosen(&w, 40), "harbour");
    for (key, want) in [
        (Key::Tab, "lantern"),
        (Key::Tab, "harbour"),
        (Key::BackTab, "lantern"),
        (Key::BackTab, "harbour"),
        (Key::BackTab, "lantern"),
    ] {
        w.press(key);
        w.advance(400);
        assert_eq!(chosen(&w, 40), want, "{key:?}");
    }
    w.press(Key::Enter);
    w.advance(3 * TICK_MS);
    w.sees(0, "1 need you");
    for key in [Key::Tab, Key::Tab, Key::BackTab] {
        w.press(key);
        w.advance(400);
        assert_eq!(chosen(&w, 40), "harbour", "{key:?}");
    }
}

/// R42, R43: Enter that saves a rename of a done ship asks for no window switch and leaves it
/// done.
#[test]
fn enter_in_the_rename_editor_saves_without_switching_or_visiting() {
    let mut w = World::new("idle", start() - 5_000, false);
    w.tick_at(start());
    w.advance(1_000);
    w.session("busy", w.now.get());
    w.advance(3_000);
    w.session("idle", w.now.get());
    w.advance(1_000);
    w.shows("harbour done");
    w.press(Key::Char('r'));
    w.press(Key::Char('2'));
    w.press(Key::Enter);
    w.advance(2_000);
    assert_eq!(w.names_on_disk().get(SID), Some("harbour2"));
    assert_eq!(w.term.switches, [], "a rename asked for a switch");
    w.shows("harbour2 done");
    w.sees(0, "1 need you");
}

/// R43: map keys typed in the editor are letters of the name: `h j k l s q r` move nothing,
/// open nothing and quit nothing; Tab and the arrows do nothing at all.
#[test]
fn map_keys_in_the_editor_are_letters_or_nothing() {
    let mut w = three((136, 40), false, true);
    let before = chosen(&w, 40);
    w.press(Key::Char('r'));
    for key in [
        Key::Char('h'),
        Key::Char('j'),
        Key::Tab,
        Key::Char('k'),
        Key::Left,
        Key::Char('l'),
        Key::BackTab,
        Key::Char('s'),
        Key::Down,
        Key::Char('q'),
        Key::Char('r'),
    ] {
        w.press(key);
    }
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, &format!("rename {before}: {before}hjklsqr"));
    assert!(!w.app.quit_requested());
    assert!(!w.app.settings_open());
    w.press(Key::Esc);
    w.advance(1_000);
    assert_eq!(chosen(&w, 40), before);
    assert!(w.term.screen.find("hjklsqr").is_none());
}

/// R43: Ctrl-C twice in one tick cancels the editor and then quits, saving nothing.
#[test]
fn two_ctrl_c_in_one_tick_cancel_then_quit() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.press(Key::Char('x'));
    w.press(Key::CtrlC);
    w.press(Key::CtrlC);
    w.advance(TICK_MS);
    assert!(w.app.quit_requested());
    assert_eq!(w.names_on_disk().get(SID), None);
    w.close();
}

/// R43: Esc then Ctrl-C quits: the editor is closed by the first, so the second quits.
#[test]
fn esc_then_ctrl_c_quits() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.press(Key::Esc);
    w.advance(TICK_MS);
    assert!(!w.app.quit_requested());
    w.press(Key::CtrlC);
    w.advance(TICK_MS);
    assert!(w.app.quit_requested());
    w.close();
}

/// R43: a saved rename is kept by an untouched Enter, and emptying the editor clears it, so the
/// ship shows its own name again and nothing is left on disk.
#[test]
fn emptying_the_editor_clears_a_saved_rename() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('r'));
    for _ in 0.."harbour".len() {
        w.press(Key::Backspace);
    }
    for c in "skiff".chars() {
        w.press(Key::Char(c));
    }
    w.press(Key::Enter);
    w.advance(1_000);
    w.sees(PANEL_ROW, "skiff ── idle");
    assert_eq!(w.names_on_disk().get(SID), Some("skiff"));

    w.press(Key::Char('r'));
    w.press(Key::Enter);
    w.advance(1_000);
    w.sees(PANEL_ROW, "skiff ── idle");
    assert_eq!(w.names_on_disk().get(SID), Some("skiff"));

    w.press(Key::Char('r'));
    for _ in 0..30 {
        w.press(Key::Backspace);
    }
    w.press(Key::Char(' '));
    w.press(Key::Enter);
    w.advance(1_000);
    w.sees(PANEL_ROW, "harbour ── idle");
    assert_eq!(w.names_on_disk().get(SID), None);
    w.shows("harbour");
    w.restart();
    w.tick_at(start());
    w.advance(2_000);
    w.sees(PANEL_ROW, "harbour ── idle");
}

/// R43: another session ending leaves the editor open on its own ship, and Enter still saves
/// that ship's name.
#[test]
fn another_session_ending_leaves_the_editor_open() {
    let mut w = three((136, 40), false, true);
    let mut target = chosen(&w, 40);
    if target == "lantern" {
        w.press(Key::Tab);
        w.press(Key::Right);
        w.advance(400);
        target = chosen(&w, 40);
    }
    assert_ne!(target, "lantern");
    w.press(Key::Char('r'));
    w.press(Key::Char('!'));
    w.advance(1_000);
    w.remove_session(LANTERN);
    w.event();
    w.advance(4_000);
    w.sees(0, "2 sessions");
    w.sees(PANEL_ROW + 1, &format!("rename {target}: {target}!"));
    w.press(Key::Enter);
    w.advance(1_000);
    w.sees(PANEL_ROW, &format!("{target}!"));
}
