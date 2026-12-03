//! Renaming a session in place.
//!
//! Must not know: files, terminal bytes.

use crate::text::clean;
use ccworld_term::Key;

/// Most characters a name may hold while typing.
const MAX_CHARS: usize = 24;

/// The inline editor's state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameState {
    /// Session being renamed.
    pub id: String,
    /// Text typed so far.
    pub buffer: String,
}

/// What a key did to the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameOutcome {
    /// Still typing.
    Editing,
    /// Enter: store `name` for `id`; `None` clears the rename.
    Save {
        /// Session renamed.
        id: String,
        /// Cleaned, trimmed name; `None` when empty.
        name: Option<String>,
    },
    /// Esc or Ctrl-C: leave the name as it was.
    Cancel,
}

impl RenameState {
    /// Starts editing `id` with `current` as the text.
    pub fn new(id: &str, current: &str) -> RenameState {
        RenameState {
            id: id.to_string(),
            buffer: current.chars().take(MAX_CHARS).collect(),
        }
    }

    /// Applies one key.
    pub fn key(&mut self, key: Key) -> RenameOutcome {
        match key {
            Key::Char(c) if !c.is_control() => {
                if self.buffer.chars().count() < MAX_CHARS {
                    self.buffer.push(c);
                }
                RenameOutcome::Editing
            }
            Key::Backspace => {
                self.buffer.pop();
                RenameOutcome::Editing
            }
            Key::Enter => {
                let cleaned = clean(&self.buffer);
                let name = cleaned.trim();
                RenameOutcome::Save {
                    id: self.id.clone(),
                    name: (!name.is_empty()).then(|| name.to_string()),
                }
            }
            Key::Esc | Key::CtrlC => RenameOutcome::Cancel,
            _ => RenameOutcome::Editing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_all(r: &mut RenameState, s: &str) {
        for c in s.chars() {
            assert_eq!(r.key(Key::Char(c)), RenameOutcome::Editing);
        }
    }

    #[test]
    fn typing_appends_to_the_current_name() {
        let mut r = RenameState::new("s1", "ab");
        type_all(&mut r, "cd");
        assert_eq!(r.buffer, "abcd");
        assert_eq!(r.id, "s1");
    }

    #[test]
    fn a_long_current_name_is_capped_on_entry() {
        let r = RenameState::new("s1", &"x".repeat(40));
        assert_eq!(r.buffer, "x".repeat(24));
    }

    #[test]
    fn backspace_removes_the_last_char_and_is_safe_when_empty() {
        let mut r = RenameState::new("s1", "ab");
        assert_eq!(r.key(Key::Backspace), RenameOutcome::Editing);
        assert_eq!(r.buffer, "a");
        r.key(Key::Backspace);
        r.key(Key::Backspace);
        assert_eq!(r.buffer, "");
    }

    #[test]
    fn the_25th_char_is_ignored_and_the_24th_kept() {
        let mut r = RenameState::new("s1", "");
        type_all(&mut r, &"x".repeat(23));
        r.key(Key::Char('y'));
        assert_eq!(r.buffer.chars().count(), 24);
        assert!(r.buffer.ends_with('y'));
        r.key(Key::Char('z'));
        assert!(r.buffer.ends_with('y'));
        assert_eq!(r.buffer.chars().count(), 24);
    }

    #[test]
    fn control_chars_are_ignored() {
        let mut r = RenameState::new("s1", "");
        r.key(Key::Char('\u{1b}'));
        r.key(Key::Char('\u{7}'));
        r.key(Key::Char('a'));
        assert_eq!(r.buffer, "a");
    }

    #[test]
    fn enter_saves_trimmed_and_empty_clears() {
        let mut r = RenameState::new("s1", "  x  ");
        assert_eq!(
            r.key(Key::Enter),
            RenameOutcome::Save {
                id: "s1".into(),
                name: Some("x".into())
            }
        );
        let mut r = RenameState::new("s2", "   ");
        assert_eq!(
            r.key(Key::Enter),
            RenameOutcome::Save {
                id: "s2".into(),
                name: None
            }
        );
        let mut r = RenameState::new("s3", "");
        assert_eq!(
            r.key(Key::Enter),
            RenameOutcome::Save {
                id: "s3".into(),
                name: None
            }
        );
    }

    #[test]
    fn esc_and_ctrl_c_cancel_other_keys_do_nothing() {
        let mut r = RenameState::new("s1", "a");
        assert_eq!(r.key(Key::Esc), RenameOutcome::Cancel);
        assert_eq!(r.key(Key::CtrlC), RenameOutcome::Cancel);
        assert_eq!(r.key(Key::Tab), RenameOutcome::Editing);
        assert_eq!(r.key(Key::Up), RenameOutcome::Editing);
        assert_eq!(r.buffer, "a");
    }
}
