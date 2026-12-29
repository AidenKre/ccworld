//! The keys: those the app reacts to, and those only another window is given.
//!
//! Must not know: the bytes a key arrives as, what a key does.

/// The modifiers held with a key, as a set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods(u8);

impl Mods {
    /// No modifier.
    pub const NONE: Mods = Mods(0);
    /// Shift.
    pub const SHIFT: Mods = Mods(1);
    /// Alt, the Mac's Option.
    pub const ALT: Mods = Mods(2);
    /// Control.
    pub const CTRL: Mods = Mods(4);
    /// Super, the Mac's Command.
    pub const SUPER: Mods = Mods(8);

    /// The set the low four bits of `bits` name, in the order of the constants: kitty's
    /// numbering. Its other bits, caps lock and num lock among them, are dropped.
    #[must_use]
    pub const fn from_bits(bits: u32) -> Mods {
        Mods(bits.to_le_bytes()[0] & 0xf)
    }

    /// Whether every modifier of `other` is held.
    #[must_use]
    pub const fn has(self, other: Mods) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Mods {
    type Output = Mods;

    fn bitor(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }
}

/// The key that was pressed, without what was held with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// The key of a character, unshifted.
    Char(char),
    /// Return or Enter.
    Enter,
    /// Tab.
    Tab,
    /// Escape.
    Esc,
    /// Backspace.
    Backspace,
    /// Insert.
    Insert,
    /// Forward delete.
    Delete,
    /// Home.
    Home,
    /// End.
    End,
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
}

/// A key the app reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printable character.
    Char(char),
    /// Return or Enter.
    Enter,
    /// Tab.
    Tab,
    /// Shift and Tab.
    BackTab,
    /// Escape.
    Esc,
    /// Backspace.
    Backspace,
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Page Up.
    PageUp,
    /// Page Down.
    PageDown,
    /// End.
    End,
    /// Control and C.
    CtrlC,
    /// Control and a letter, in lower case, or `]`. Given only while the terminal is typing
    /// into another window ([`crate::Terminal::set_typing`]).
    Ctrl(char),
    /// Any other key with modifiers, or one with no variant of its own. Given only while the
    /// terminal is typing into another window.
    Held(Mods, Base),
}

impl Key {
    /// `base` with `mods` held, as the variant that says it most plainly.
    #[must_use]
    pub fn of(mods: Mods, base: Base) -> Key {
        if mods == Mods::SHIFT && base == Base::Tab {
            return Key::BackTab;
        }
        if mods == Mods::CTRL
            && let Base::Char(c) = base
            && (c.is_ascii_lowercase() || c == ']')
        {
            return if c == 'c' { Key::CtrlC } else { Key::Ctrl(c) };
        }
        if mods != Mods::NONE {
            return Key::Held(mods, base);
        }
        match base {
            Base::Char(c) => Key::Char(c),
            Base::Enter => Key::Enter,
            Base::Tab => Key::Tab,
            Base::Esc => Key::Esc,
            Base::Backspace => Key::Backspace,
            Base::End => Key::End,
            Base::Up => Key::Up,
            Base::Down => Key::Down,
            Base::Left => Key::Left,
            Base::Right => Key::Right,
            Base::PageUp => Key::PageUp,
            Base::PageDown => Key::PageDown,
            Base::Insert | Base::Delete | Base::Home => Key::Held(mods, base),
        }
    }
}
