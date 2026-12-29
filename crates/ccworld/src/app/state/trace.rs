//! What the app tells the debug log about its input: key names, pastes by length, resizes and
//! renames by length. Nothing here may carry what a person typed.
//!
//! Must not know: file formats, escape bytes, how the log is written.

use ccworld_term::{Input, Key, Terminal, Typed};

use super::{App, hidden};
use crate::debug::redact::{length_only, short_id};
use crate::debug::{self, Level, field};

/// What the keys mean at the moment, which decides how a key is named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// The map: keys are commands.
    Fleet,
    /// The rename editor: characters are what a person is typing.
    Rename,
    /// The settings screen.
    Settings,
    /// The token table.
    Usage,
    /// The watch.
    Watch,
    /// The porthole, looking: keys are commands.
    Porthole,
    /// The porthole, typing: every key is the other session's.
    Typing,
    /// The legend.
    Legend,
    /// The window is too small for the picture; only quitting works.
    Small,
}

impl Mode {
    /// The name written in a line.
    pub(super) fn name(self) -> &'static str {
        match self {
            Mode::Fleet => "fleet",
            Mode::Rename => "rename",
            Mode::Settings => "settings",
            Mode::Usage => "usage",
            Mode::Watch => "watch",
            Mode::Porthole => "porthole",
            Mode::Typing => "typing",
            Mode::Legend => "legend",
            Mode::Small => "small",
        }
    }
}

/// The characters that are commands outside the rename editor, each as its own name.
const COMMANDS: [(char, &str); 16] = [
    ('q', "q"),
    ('h', "h"),
    ('G', "G"),
    ('j', "j"),
    ('k', "k"),
    ('l', "l"),
    ('L', "L"),
    ('n', "n"),
    ('o', "o"),
    ('i', "i"),
    ('p', "p"),
    ('s', "s"),
    ('r', "r"),
    ('w', "w"),
    ('?', "?"),
    (' ', "space"),
];

/// The name of `key` for the log. A character is named only when it is a command and the keys
/// are not text being typed; every other character, and every character typed into the rename
/// editor, is just `char`. A key typed into another session is only ever `typed`.
pub(super) fn key_name(key: Key, mode: Mode) -> &'static str {
    match key {
        _ if mode == Mode::Typing => "typed",
        Key::Char(_) if mode == Mode::Rename => "char",
        Key::Char(c) => COMMANDS
            .iter()
            .find(|(command, _)| *command == c)
            .map_or("char", |(_, name)| name),
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::BackTab => "BackTab",
        Key::Esc => "Esc",
        Key::Backspace => "Backspace",
        Key::Up => "Up",
        Key::Down => "Down",
        Key::Left => "Left",
        Key::Right => "Right",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::End => "End",
        Key::CtrlC => "CtrlC",
        Key::Ctrl(_) => "Ctrl",
        Key::Held(..) => "other",
    }
}

impl App {
    /// What the keys mean now.
    pub(super) fn mode(&self, term: &dyn Terminal) -> Mode {
        if self.porthole_typing() {
            Mode::Typing
        } else if hidden(term) {
            Mode::Small
        } else if self.rename.is_some() {
            Mode::Rename
        } else if self.settings.is_some() {
            Mode::Settings
        } else if self.usage.is_some() {
            Mode::Usage
        } else if self.watch.is_some() {
            Mode::Watch
        } else if self.porthole.is_some() {
            Mode::Porthole
        } else if self.legend.is_some() {
            Mode::Legend
        } else {
            Mode::Fleet
        }
    }

    /// Tells the log about `input`, before it is applied: a key by its name and the mode it
    /// hits (trace), a paste by its length (trace), a resize by its size (info).
    pub(super) fn log_input(&self, input: &Input, term: &dyn Terminal) {
        match input {
            Input::Key(key) => debug::log(Level::Trace, "keys", "key", || {
                let mode = self.mode(term);
                vec![
                    field("key", key_name(*key, mode)),
                    field("mode", mode.name()),
                ]
            }),
            Input::Paste(text) => debug::log(Level::Trace, "keys", "paste", || {
                vec![
                    field("mode", self.mode(term).name()),
                    field("text", length_only(text)),
                ]
            }),
            Input::WholePaste(paste) => debug::log(Level::Trace, "keys", "paste", || {
                let text = match paste {
                    Some(Typed::Paste(text)) => length_only(text),
                    _ => "<too long>".into(),
                };
                vec![field("mode", self.mode(term).name()), field("text", text)]
            }),
            Input::Resize { cols, rows } => debug::log(Level::Info, "app", "resize", || {
                vec![
                    field("cols", u64::from(*cols)),
                    field("rows", u64::from(*rows)),
                ]
            }),
            _ => {}
        }
    }
}

/// Tells the log that a rename of session `id` was saved to `name`, or cleared with `None`:
/// only how long the name is, never the name.
pub(super) fn log_rename(id: &str, name: Option<&str>, saved: bool) {
    debug::log(Level::Info, "app", "rename", || {
        let mut fields = vec![
            field("id", short_id(id)),
            field("action", if name.is_some() { "set" } else { "clear" }),
        ];
        if let Some(name) = name {
            fields.push(field("name", length_only(name)));
        }
        fields.push(field("saved", saved));
        fields
    });
}
