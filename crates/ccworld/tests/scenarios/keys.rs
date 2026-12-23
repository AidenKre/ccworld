//! Stories for the fleet keys: the arrows and `h j k l` over one, three and no ships, a window
//! switch that fails, and `q` and Ctrl-C from each screen. It must not know how the world is
//! built.

use ccworld::app::run::TICK_MS;
use ccworld::app::state::FLASH_MS;
use ccworld_term::Key;
use ccworld_term::input::Decoder;
use ccworld_term::tty::LEAVE;

use super::world::{PANEL_ROW, PID, SID, State, World, sid, start};

/// What the walking stories can select: three ships.
const NAMES: [&str; 3] = ["harbour", "lantern", "anchorage"];

/// A world with `lantern` idle and the other two working, ten seconds in, `lantern` selected.
fn three() -> World {
    // The working ships lie out east and west of the idle one, on three different rows.
    let mut w = World::new("busy", start() - 5_000, true);
    w.other_session(42, &sid(1), "lantern", "idle", start() - 5_000);
    w.other_session(43, &sid(2), "anchorage", "busy", start() - 5_000);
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
    // Three steps each way, so that no two directions can stand in for each other.
    let walked =
        |right, left, down, up| walk(&[[right; 3], [left; 3], [down; 3], [up; 3]].concat());
    assert_eq!(
        walked(Key::Right, Key::Left, Key::Down, Key::Up),
        walked(
            Key::Char('l'),
            Key::Char('h'),
            Key::Char('j'),
            Key::Char('k')
        ),
    );
}

/// The ship chosen after `key`, from the ship `name`: the walk first goes right until `name`
/// is chosen.
fn from(w: &mut World, name: &str, key: Key) -> &'static str {
    for _ in 0..NAMES.len() {
        if chosen(w) == name {
            break;
        }
        w.press(Key::Right);
        w.advance(400);
    }
    assert_eq!(chosen(w), name);
    w.press(key);
    w.advance(400);
    chosen(w)
}

/// R40: each direction key goes to the nearest ship drawn that way, and at an edge comes round
/// from the far one (docs/decisions/0095). The lighthouse is no stop. `lantern` lies north of the island,
/// `anchorage` out east and lower, `harbour` out west and lowest; rows are (from, right, left,
/// up, down).
#[test]
fn each_direction_key_goes_to_the_nearest_ship_drawn_that_way_and_wraps() {
    let table = [
        ("lantern", "anchorage", "harbour", "harbour", "anchorage"),
        ("anchorage", "harbour", "lantern", "lantern", "lantern"),
        ("harbour", "lantern", "anchorage", "lantern", "lantern"),
    ];
    let mut w = three();
    for (name, right, left, up, down) in table {
        assert_eq!(from(&mut w, name, Key::Right), right, "right of {name}");
        assert_eq!(from(&mut w, name, Key::Left), left, "left of {name}");
        assert_eq!(from(&mut w, name, Key::Up), up, "up from {name}");
        assert_eq!(from(&mut w, name, Key::Down), down, "down from {name}");
    }
}

/// `L` selects the lighthouse and the panel names it; `L` again goes back to the ship that was
/// selected; a walk key goes to the ship that way from the lighthouse; `o` does nothing.
#[test]
fn shift_l_selects_the_lighthouse_and_a_walk_key_or_l_leaves_it() {
    let mut w = three();
    let at = chosen(&w);
    w.press(Key::Char('o'));
    w.advance(400);
    assert_eq!(chosen(&w), at, "o leaves {at} selected");
    w.press(Key::Char('L'));
    w.advance(400);
    w.sees(PANEL_ROW, "lighthouse");
    w.press(Key::Char('o'));
    w.advance(400);
    w.sees(PANEL_ROW, "lighthouse");
    w.press(Key::Char('L'));
    w.advance(400);
    assert_eq!(chosen(&w), at);
    // `lantern` lies north of the island, `anchorage` out east and `harbour` out west.
    for (key, ship) in [('k', "lantern"), ('l', "anchorage"), ('h', "harbour")] {
        w.press(Key::Char('L'));
        w.press(Key::Char(key));
        w.advance(400);
        assert_eq!(chosen(&w), ship, "{key} from the lighthouse");
    }
    w.press(Key::Char('L'));
    w.press(Key::Char('L'));
    w.advance(400);
    assert_eq!(chosen(&w), "harbour", "L and L go back to the ship");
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
    assert_eq!(w.term.switches, [], "no window switch was asked for");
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
    // One tick hands the key over; the terminal's answer reaches the app at the next, which
    // raises the flash.
    w.advance(2 * TICK_MS);
    let raised = w.now.get();
    let words = "could not switch: no window";
    assert!(
        w.term.screen.find(words).is_some(),
        "{}",
        w.brief("no flash", &[])
    );
    w.shows("harbour done");
    w.advance_to(raised + FLASH_MS - 1);
    assert!(
        w.term.screen.find(words).is_some(),
        "{}",
        w.brief("flash gone early", &[])
    );
    w.advance_to(raised + FLASH_MS + TICK_MS);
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

/// R60: Ctrl-C in the settings screen quits and gives the terminal back.
#[test]
fn ctrl_c_in_the_settings_screen_quits_and_gives_the_terminal_back() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    w.shows("sea ice follows");
    leaves_by(&mut w, Key::CtrlC);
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

/// What a terminal in bracketed paste mode sends for the text `api\nquux` followed by the keys
/// that act on the map, the settings screen and the editor.
const PASTED: &[u8] = b"api\nquux q\r s r \x03 q";

/// Pasted text for the editor: newlines, Ctrl-C, and escape sequences that would be an arrow and
/// a lone Esc if they were read as keys.
const EDITED: &[u8] = b"api\nquux\r\x03 \x1b[Az\x1b q";

/// Reads `chunks` through the real decoder, one read each, and queues what it gives.
fn read(w: &mut World, d: &mut Decoder, chunks: &[&[u8]]) {
    for chunk in chunks {
        w.term.keys.extend(d.feed(chunk));
    }
}

/// The paste bytes of `text` cut into reads at every offset in `cuts`.
fn pasted_in_reads(text: &[u8], cuts: &[usize]) -> Vec<Vec<u8>> {
    let all = [b"\x1b[200~", text, b"\x1b[201~"].concat();
    let mut at = 0;
    let mut reads = Vec::new();
    for &cut in cuts.iter().chain(&[all.len()]) {
        let cut = cut.min(all.len());
        reads.push(all[at..cut].to_vec());
        at = cut;
    }
    reads
}

/// Feeds the paste of `text` cut at `cuts` to the app, a tick after each read.
fn paste(w: &mut World, text: &[u8], cuts: &[usize]) {
    let mut d = Decoder::new();
    for bytes in pasted_in_reads(text, cuts) {
        read(w, &mut d, &[&bytes]);
        w.advance(100);
    }
    w.advance(1_000);
}

/// R44: text pasted on the map does nothing: no quit, no settings, no editor, no selection.
#[test]
fn pasted_text_on_the_map_changes_nothing() {
    for cuts in [vec![], vec![3, 12, 30], (1..40).collect()] {
        let mut w = three();
        let before = chosen(&w);
        paste(&mut w, PASTED, &cuts);
        assert!(!w.app.quit_requested(), "{cuts:?}");
        assert!(w.term.screen.find("sea ice follows").is_none());
        assert!(w.term.screen.find("Enter save").is_none());
        assert!(!w.row(PANEL_ROW + 1).contains("rename "));
        assert_eq!(chosen(&w), before);
        w.press(Key::Char('s'));
        w.advance(1_000);
        w.shows("sea ice follows");
    }
}

/// R44: text pasted in the settings screen does nothing: it stays open and the app runs on.
#[test]
fn pasted_text_in_the_settings_screen_changes_nothing() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('s'));
    w.advance(1_000);
    paste(&mut w, PASTED, &[]);
    w.shows("sea ice follows");
    assert!(!w.app.quit_requested());
    // The paste's `q` did not close the screen; a typed one does.
    w.press(Key::Char('q'));
    w.advance(1_000);
    assert!(w.term.screen.find("sea ice follows").is_none());
    assert!(!w.app.quit_requested());
}

/// A world with the editor open on `harbour` and `x` typed, which gives `harbourx`.
fn editing() -> World {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(2_000);
    w.press(Key::Char('r'));
    w.press(Key::Char('x'));
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "rename harbour: harbourx");
    w
}

/// Presses Enter in the editor; the panel then names the session `name`, which the rules are told.
fn saves_as(w: &mut World, name: &str) {
    w.know_when(
        PANEL_ROW,
        &format!("{name} ──"),
        &[(name, State::Idle, true)],
    );
    w.press(Key::Enter);
    w.advance(1_000);
}

/// R44: text pasted in the rename editor is inserted at the end as typed characters, with the
/// newlines, Ctrl-C and escape bytes left out; it does not save, cancel or quit, wherever the
/// reads end.
#[test]
fn pasted_text_in_the_rename_editor_is_inserted_without_control_characters() {
    for cuts in [vec![], vec![5, 9, 31], (1..40).collect()] {
        let mut w = editing();
        paste(&mut w, EDITED, &cuts);
        w.sees(PANEL_ROW + 1, "rename harbour: harbourxapiquux [Az q");
        assert!(!w.app.quit_requested(), "{cuts:?}");
        assert_eq!(w.names_on_disk().get(SID), None);
        saves_as(&mut w, "harbourxapiquux [Az q");
        assert_eq!(
            w.names_on_disk().get(SID),
            Some("harbourxapiquux [Az q"),
            "{cuts:?}"
        );
    }
}

/// R44: a paste longer than the room left in the editor fills it to its 40-cell cap and the rest is
/// dropped, not typed afterwards and not kept for the next key.
#[test]
fn a_paste_longer_than_the_editor_fills_it_to_the_cap_and_drops_the_rest() {
    let long = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJ\nq r s 0123456789";
    for cuts in [vec![], vec![7, 20], (1..58).collect()] {
        let mut w = editing();
        paste(&mut w, long, &cuts);
        w.sees(
            PANEL_ROW + 1,
            "rename harbour: harbourxabcdefghijklmnopqrstuvwxyzABCDEF",
        );
        assert!(
            w.term
                .screen
                .find("harbourxabcdefghijklmnopqrstuvwxyzABCDEFG")
                .is_none()
        );
        assert!(!w.app.quit_requested(), "{cuts:?}");
        w.press(Key::Char('z'));
        w.advance(1_000);
        assert!(
            w.term
                .screen
                .find("harbourxabcdefghijklmnopqrstuvwxyzABCDEz")
                .is_none()
        );
        saves_as(&mut w, "harbourxabcdefghijklmnopqrstuvwxyzABCDEF");
        assert_eq!(
            w.names_on_disk().get(SID),
            Some("harbourxabcdefghijklmnopqrstuvwxyzABCDEF"),
            "{cuts:?}"
        );
    }
}

/// R44: a paste whose end marker has not come types nothing into the editor yet.
#[test]
fn an_unfinished_paste_inserts_nothing_in_the_editor() {
    let mut w = editing();
    let mut d = Decoder::new();
    read(&mut w, &mut d, &[b"\x1b[200~abc def"]);
    w.advance(1_000);
    assert!(w.term.screen.find("harbourxabc").is_none());
    assert!(!w.app.quit_requested());
    assert_eq!(w.names_on_disk().get(SID), None);
}

/// R43, R35: the 12-ship cap leaves out another ship, not the one being renamed, so the editor
/// stays open and Enter saves the text against the ship it names.
#[test]
fn a_rename_of_a_ship_the_cap_would_drop_keeps_it_in_view() {
    let mut w = World::new("idle", start() - 60_000, true);
    let names: Vec<String> = (1..12).map(|n| format!("pier{n:02}")).collect();
    for (n, name) in (1_u32..).zip(&names) {
        w.other_session(100 + n, &sid(n), name, "idle", start() - 5_000);
    }
    let mut fleet = vec![("harbour", State::Idle, false)];
    fleet.extend(names.iter().map(|n| (n.as_str(), State::Idle, false)));
    w.know(&fleet);
    w.tick_at(start());
    w.advance(10_000);
    // Ships first seen together tie on idle time, so the cap would drop the first in the list;
    // the selection starts there too.
    w.press(Key::Char('r'));
    w.advance(1_000);
    w.sees(PANEL_ROW + 1, "rename pier01: ");
    w.press(Key::Char('x'));
    w.other_session(200, &sid(50), "newcomer", "idle", w.now.get());
    fleet.push(("newcomer", State::Idle, false));
    w.know_when(0, "13 sessions", &fleet);
    w.event();
    w.advance(10_000);
    w.sees(0, "13 sessions");
    w.sees(PANEL_ROW + 1, "rename pier01: pier01x");
    w.press(Key::Enter);
    w.advance(1_000);
    assert_eq!(w.names_on_disk().get(&sid(1)), Some("pier01x"));
}
