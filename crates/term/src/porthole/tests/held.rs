//! Keys with modifiers: the names they are sent to another window by.

use super::*;
use crate::{Base, Mods};

#[test]
fn a_key_with_modifiers_is_sent_by_the_name_kitty_knows_it_by() {
    let mut rig = rig(true);
    let window = rig.look(100).window;
    let all = Mods::CTRL | Mods::ALT | Mods::SHIFT | Mods::SUPER;
    let cases = [
        (Mods::ALT, Base::Enter, "alt+enter"),
        (Mods::SHIFT, Base::Enter, "shift+enter"),
        (Mods::CTRL, Base::Tab, "ctrl+tab"),
        (Mods::CTRL, Base::Esc, "ctrl+escape"),
        (Mods::ALT, Base::Backspace, "alt+backspace"),
        (Mods::NONE, Base::Insert, "insert"),
        (Mods::NONE, Base::Delete, "delete"),
        (Mods::NONE, Base::Home, "home"),
        (Mods::SHIFT, Base::End, "shift+end"),
        (Mods::ALT, Base::Up, "alt+up"),
        (Mods::ALT, Base::Down, "alt+down"),
        (Mods::ALT, Base::Left, "alt+left"),
        (Mods::ALT, Base::Right, "alt+right"),
        (Mods::CTRL, Base::PageUp, "ctrl+page_up"),
        (Mods::CTRL, Base::PageDown, "ctrl+page_down"),
        (Mods::ALT, Base::Char(' '), "alt+space"),
        (Mods::ALT, Base::Char('+'), "alt+plus"),
        (all, Base::Char('b'), "ctrl+alt+shift+super+b"),
    ];
    for (mods, base, _) in cases {
        rig.porthole.send(100, window, key(Key::Held(mods, base)));
    }
    rig.porthole.read(100);
    // A screen follows the sends and the read; the last one is after every send.
    while rig.replies.recv_timeout(Duration::from_millis(200)).is_ok() {}
    let sent = rig.kitty.sent();
    let want: Vec<String> = cases.iter().map(|c| format!("key id:3 {}", c.2)).collect();
    assert_eq!(sent, want);
}
