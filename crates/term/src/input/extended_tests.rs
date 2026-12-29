//! Keys with modifiers while typing to another window: kitty's keyboard protocol, the
//! modified forms of the older keys, and Alt as ESC where the terminal ignores the protocol.

use super::*;
use crate::{Base, Mods};

fn typing(bytes: &[u8]) -> Vec<Input> {
    let mut decoder = Decoder::new();
    decoder.set_every_key(true);
    decoder.feed(bytes)
}

fn looking(bytes: &[u8]) -> Vec<Input> {
    Decoder::new().feed(bytes)
}

fn one(key: Key) -> Vec<Input> {
    vec![Input::Key(key)]
}

fn held(mods: Mods, base: Base) -> Vec<Input> {
    one(Key::Held(mods, base))
}

#[test]
fn a_modified_return_is_one_key_and_never_esc_and_return() {
    let cases: [(&[u8], Mods); 4] = [
        (b"\x1b\r", Mods::ALT),
        (b"\x1b[13;3u", Mods::ALT),
        (b"\x1b[13;2u", Mods::SHIFT),
        (b"\x1b[13;5u", Mods::CTRL),
    ];
    for (bytes, mods) in cases {
        assert_eq!(typing(bytes), held(mods, Base::Enter), "{bytes:?}");
    }
}

#[test]
fn the_protocols_forms_of_unmodified_and_control_keys_are_the_plain_keys() {
    let cases: [(&[u8], Key); 9] = [
        (b"\x1b[27u", Key::Esc),
        (b"\x1b[99;5u", Key::CtrlC),
        (b"\x1b[93;5u", Key::Ctrl(']')),
        (b"\x1b[114;5u", Key::Ctrl('r')),
        (b"\x1b[9;2u", Key::BackTab),
        (b"\x1b[57414u", Key::Enter),
        (b"\x1b[57419u", Key::Up),
        // Caps lock and num lock are told as modifiers, and change nothing.
        (b"\x1b[13;193u", Key::Enter),
        (b"\x1b[99;133u", Key::CtrlC),
    ];
    for (bytes, key) in cases {
        assert_eq!(typing(bytes), one(key), "{bytes:?}");
    }
}

#[test]
fn modified_and_editing_keys_arrive_whole() {
    let ctrl_alt = Mods::CTRL | Mods::ALT;
    let cases: [(&[u8], Mods, Base); 17] = [
        (b"\x1b[98;3u", Mods::ALT, Base::Char('b')),
        (b"\x1b[98;4u", Mods::ALT | Mods::SHIFT, Base::Char('b')),
        (b"\x1b[99;7u", ctrl_alt, Base::Char('c')),
        (b"\x1b[53;5u", Mods::CTRL, Base::Char('5')),
        (b"\x1b[97;9u", Mods::SUPER, Base::Char('a')),
        (b"\x1b[127;3u", Mods::ALT, Base::Backspace),
        (b"\x1b\x7f", Mods::ALT, Base::Backspace),
        (b"\x1bb", Mods::ALT, Base::Char('b')),
        (b"\x1bB", Mods::ALT | Mods::SHIFT, Base::Char('b')),
        (b"\x1b[3~", Mods::NONE, Base::Delete),
        (b"\x1b[3;5~", Mods::CTRL, Base::Delete),
        (b"\x1b[2~", Mods::NONE, Base::Insert),
        (b"\x1b[H", Mods::NONE, Base::Home),
        (b"\x1b[1;2H", Mods::SHIFT, Base::Home),
        (b"\x1bOH", Mods::NONE, Base::Home),
        (b"\x1b[1;3D", Mods::ALT, Base::Left),
        (b"\x1b[6;3~", Mods::ALT, Base::PageDown),
    ];
    for (bytes, mods, base) in cases {
        assert_eq!(typing(bytes), held(mods, base), "{bytes:?}");
    }
    assert_eq!(typing(b"\x1b[A"), one(Key::Up));
    assert_eq!(typing(b"\x1b[5~"), one(Key::PageUp));
    assert_eq!(typing(b"\x1b[8~"), one(Key::End));
    assert_eq!(typing(b"\x1b[1~"), held(Mods::NONE, Base::Home));
    // Option that makes a character arrives as the character.
    assert_eq!(typing("≈".as_bytes()), one(Key::Char('≈')));
}

#[test]
fn a_functional_key_with_no_name_here_is_never_a_character() {
    // Caps lock, F13 and a menu key; a key release; and an answer about the protocol.
    for bytes in [
        &b"\x1b[57358u"[..],
        b"\x1b[57376u",
        b"\x1b[57363u",
        b"\x1b[97;1:3u",
        b"\x1b[?1u",
        b"\x1b[15~",
    ] {
        assert_eq!(typing(bytes), [], "{bytes:?}");
    }
}

#[test]
fn outside_typing_the_protocols_forms_mean_what_the_older_bytes_meant() {
    assert_eq!(looking(b"\x1b[27u"), one(Key::Esc));
    assert_eq!(looking(b"\x1b[99;5u"), one(Key::CtrlC));
    assert_eq!(looking(b"\x1b[13;2u"), one(Key::Enter));
    assert_eq!(looking(b"\x1b[9;2u"), one(Key::BackTab));
    assert_eq!(looking(b"\x1b[1;3A"), one(Key::Up));
    for bytes in [&b"\x1b[98;3u"[..], b"\x1b[3~", b"\x1b[H", b"\x1bb"] {
        assert_eq!(looking(bytes), [], "{bytes:?}");
    }
    assert_eq!(
        looking(b"\x1b\r"),
        [Input::Key(Key::Esc), Input::Key(Key::Enter)]
    );
}
