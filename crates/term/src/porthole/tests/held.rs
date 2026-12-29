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

/// A porthole that has read session 100 in a window of 80 x 24.
fn clickable(alternate: Option<bool>, size: Option<(u16, u16)>) -> (Rig, u64) {
    let mut rig = rig(true);
    {
        let mut has = rig.kitty.0.lock().unwrap();
        (has.alternate, has.size) = (alternate, size);
    }
    let window = rig.look(100).window;
    (rig, window)
}

fn click(at: (u16, u16), button: u8, pressed: bool) -> Typed {
    Typed::Click {
        at,
        button,
        pressed,
    }
}

/// What was sent once everything queued has been done.
fn done(rig: &mut Rig) -> Vec<String> {
    rig.porthole.read(100);
    while rig.replies.recv_timeout(Duration::from_millis(200)).is_ok() {}
    rig.kitty.sent()
}

#[test]
fn a_click_is_typed_as_the_report_of_its_cell_after_the_window_is_checked() {
    let (mut rig, window) = clickable(Some(true), Some((80, 24)));
    rig.porthole.send(100, window, click((0, 0), 0, true));
    rig.porthole.send(100, window, click((0, 0), 0, false));
    rig.porthole.send(100, window, click((79, 23), 18, true));
    let report = |r: &str| {
        format!(
            "text id:3 disable base64:{}",
            crate::graphics::base64(r.as_bytes())
        )
    };
    assert_eq!(
        done(&mut rig),
        [
            report("\x1b[<0;1;1M"),
            report("\x1b[<0;1;1m"),
            report("\x1b[<18;80;24M"),
        ]
    );
    let names = rig.kitty.names();
    for (at, name) in names.iter().enumerate() {
        if name == "send-text" {
            assert_eq!(names[at - 1], "ls", "{names:?}");
        }
    }
}

#[test]
fn a_click_is_typed_into_no_program_that_cannot_be_reading_the_mouse() {
    for (alternate, size) in [
        (Some(false), Some((80, 24))),
        (None, Some((80, 24))),
        (Some(true), None),
        // The window has no such cell.
        (Some(true), Some((10, 24))),
        (Some(true), Some((80, 5))),
    ] {
        let (mut rig, window) = clickable(alternate, size);
        rig.porthole.send(100, window, click((10, 5), 0, true));
        // The window stays bound: the key after it goes through.
        rig.porthole.send(100, window, key(Key::Enter));
        assert_eq!(done(&mut rig), ["key id:3 enter"], "{alternate:?} {size:?}");
    }
}

#[test]
fn a_click_goes_to_no_window_that_went() {
    let (mut rig, window) = clickable(Some(true), Some((80, 24)));
    rig.kitty.close(3);
    rig.porthole.send(100, window, click((1, 1), 0, true));
    assert_eq!(rig.not_sent(), WINDOW_GONE);
    assert_eq!(rig.kitty.sent(), Vec::<String>::new());
}

#[test]
fn typed_things_say_nothing_of_themselves_when_formatted() {
    assert_eq!(format!("{:?}", key(Key::Char('s'))), "Key(..)");
    assert_eq!(format!("{:?}", Typed::Paste("secret".into())), "Paste(..)");
    assert_eq!(format!("{:?}", click((3, 4), 0, true)), "Click(..)");
}
