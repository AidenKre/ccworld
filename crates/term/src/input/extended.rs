//! The keys the older byte forms cannot tell apart: the `CSI u` of kitty's keyboard protocol,
//! which is turned on only while typing into another window, the modified forms of the
//! editing keys, and ESC before a byte as Alt where the terminal ignores the protocol.
//!
//! Must not know: what keys mean.

use super::Step;
use crate::{Base, Input, Key, Mods, Mouse, MouseAction};

/// Whether the CSI of `params` and `final_byte` is this module's to [`read`]. `typing` says
/// the keys are for another window; without it only `CSI u` is taken.
pub(super) fn takes(params: &[u8], final_byte: u8, typing: bool) -> bool {
    if params.first() == Some(&b'<') {
        return matches!(final_byte, b'M' | b'm');
    }
    // `?`, `>` and the like mark answers and other reports, never a key.
    let plain = params.first().is_none_or(u8::is_ascii_digit);
    let ours = match final_byte {
        b'u' => true,
        b'~' | b'A'..=b'D' | b'H' | b'F' => typing,
        _ => false,
    };
    plain && ours
}

/// The key of a CSI that [`takes`] accepted, if it gives one. Without `typing` a key means
/// what the older bytes would have.
pub(super) fn read(params: &[u8], final_byte: u8, typing: bool) -> Option<Input> {
    if let Some(report) = params.strip_prefix(b"<") {
        return mouse(report, final_byte == b'M').map(Input::Mouse);
    }
    let mut fields = params.split(|&b| b == b';');
    let code = number(fields.next());
    let held = fields.next();
    // The modifiers are told plus 1, and after a colon the kind of event, 3 for a release.
    let released = held.is_some_and(|h| h.ends_with(b":3"));
    let mods = Mods::from_bits(number(held).unwrap_or(1).saturating_sub(1));
    let base = match final_byte {
        b'u' => code.and_then(functional),
        b'~' => match code {
            Some(1 | 7) => Some(Base::Home),
            Some(2) => Some(Base::Insert),
            Some(3) => Some(Base::Delete),
            Some(4 | 8) => Some(Base::End),
            Some(5) => Some(Base::PageUp),
            Some(6) => Some(Base::PageDown),
            _ => None,
        },
        b'A' => Some(Base::Up),
        b'B' => Some(Base::Down),
        b'C' => Some(Base::Right),
        b'D' => Some(Base::Left),
        b'H' => Some(Base::Home),
        b'F' => Some(Base::End),
        _ => None,
    };
    let key = base.filter(|_| !released).and_then(|base| {
        if typing {
            Some(Key::of(mods, base))
        } else {
            plain(mods, base)
        }
    });
    key.map(Input::Key)
}

/// The mouse report `button;column;row` of the SGR form, its cell counted from 1; nothing for
/// movement, a sideways wheel or anything that does not read.
fn mouse(report: &[u8], pressed: bool) -> Option<Mouse> {
    let mut fields = report.split(|&b| b == b';');
    let button = u8::try_from(number(fields.next())?).ok()?;
    let col = u16::try_from(number(fields.next())?).ok()?.checked_sub(1)?;
    let row = u16::try_from(number(fields.next())?).ok()?.checked_sub(1)?;
    // 32 marks movement, 64 the wheel, and past 95 are the buttons with no name.
    let action = match (button & !0b1_1100, button, pressed) {
        (0..=2, ..32, true) => MouseAction::Press(button),
        (0..=2, ..32, false) => MouseAction::Release(button),
        (64, _, true) => MouseAction::WheelUp,
        (65, _, true) => MouseAction::WheelDown,
        _ => return None,
    };
    Some(Mouse {
        at: (col, row),
        action,
    })
}

/// The number at the start of a field, up to its first colon.
fn number(field: Option<&[u8]>) -> Option<u32> {
    let digits = field?.split(|&b| b == b':').next()?;
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// The key of a `CSI u` code.
fn functional(code: u32) -> Option<Base> {
    Some(match code {
        9 => Base::Tab,
        13 | 57414 => Base::Enter,
        27 => Base::Esc,
        8 | 127 => Base::Backspace,
        // The keypad, where it types no text.
        57417 => Base::Left,
        57418 => Base::Right,
        57419 => Base::Up,
        57420 => Base::Down,
        57421 => Base::PageUp,
        57422 => Base::PageDown,
        57423 => Base::Home,
        57424 => Base::End,
        57425 => Base::Insert,
        57426 => Base::Delete,
        // The rest of the Private Use Area is the protocol's names for keys, not characters.
        0xe000..=0xf8ff => return None,
        _ => Base::Char(char::from_u32(code).filter(|c| !c.is_control())?),
    })
}

/// What a `CSI u` key means to the app itself, which is what the same key meant as older
/// bytes.
fn plain(mods: Mods, base: Base) -> Option<Key> {
    match base {
        Base::Enter => Some(Key::Enter),
        Base::Esc => Some(Key::Esc),
        Base::Backspace => Some(Key::Backspace),
        Base::Tab if mods.has(Mods::SHIFT) => Some(Key::BackTab),
        Base::Tab => Some(Key::Tab),
        Base::Up | Base::Down | Base::Left | Base::Right => Some(Key::of(Mods::NONE, base)),
        Base::Char('c') if mods == Mods::CTRL => Some(Key::CtrlC),
        _ => None,
    }
}

/// ESC and `byte` while typing into another window, as Alt and the key of `byte`: what a
/// terminal that ignores the keyboard protocol sends for it. `None` for any other byte.
pub(super) fn alt(byte: u8) -> Option<Step> {
    let base = match byte {
        0x0d => Base::Enter,
        0x7f => Base::Backspace,
        0x20..=0x7e => Base::Char(char::from(byte.to_ascii_lowercase())),
        _ => return None,
    };
    let mods = if byte.is_ascii_uppercase() {
        Mods::ALT | Mods::SHIFT
    } else {
        Mods::ALT
    };
    Some(Step::Took(2, Some(Input::Key(Key::Held(mods, base)))))
}
