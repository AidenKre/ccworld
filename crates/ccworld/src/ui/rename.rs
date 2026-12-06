//! Renaming a session in place.
//!
//! Must not know: files, terminal bytes.

use crate::model::names::MAX_NAME;
use crate::text::{clean, width};
use ccworld_term::Key;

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

/// The editor's first text: `current` cleaned and cut to [`MAX_NAME`] cells, so that what it
/// opens with is what a save keeps. The caller passes the name before any cut for the screen.
fn start_text(current: &str) -> String {
    let mut used = 0;
    clean(current)
        .chars()
        .take_while(|c| {
            used += width(c.encode_utf8(&mut [0; 4]));
            used <= MAX_NAME
        })
        .collect()
}

impl RenameState {
    /// Starts editing `id` with `current` as the text.
    pub fn new(id: &str, current: &str) -> RenameState {
        RenameState {
            id: id.to_string(),
            buffer: start_text(current),
        }
    }

    /// Inserts pasted `text` at the end like typed characters: control characters (newlines
    /// among them) are left out, and what does not fit in `MAX_CHARS` characters is dropped.
    /// Never saves or cancels.
    pub fn paste(&mut self, text: &str) {
        let room = MAX_CHARS.saturating_sub(self.buffer.chars().count());
        self.buffer
            .extend(text.chars().filter(|c| !c.is_control()).take(room));
    }

    /// Applies one key.
    pub fn key(&mut self, key: Key) -> RenameOutcome {
        match key {
            Key::Char(c) if !c.is_control() => {
                // The buffer holds only what is drawn, and is capped in cells as a saved name is,
                // so what is typed, shown and saved agree.
                let shown = clean(c.encode_utf8(&mut [0; 4]));
                if width(&self.buffer) + width(&shown) <= MAX_NAME {
                    self.buffer.push_str(&shown);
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
    fn a_name_with_a_real_ellipsis_keeps_it() {
        let mut r = RenameState::new("s", "Loading…");
        assert_eq!(r.buffer, "Loading…");
        r.key(Key::Char('!'));
        assert_eq!(r.buffer, "Loading…!");
    }

    #[test]
    fn wide_characters_are_capped_by_cells() {
        let mut r = RenameState::new("s", "");
        type_all(&mut r, &"日".repeat(13));
        assert_eq!(r.buffer, "日".repeat(12));
        let r = RenameState::new("s", &"日".repeat(20));
        assert_eq!(r.buffer, "日".repeat(12));
    }

    #[test]
    fn invisible_chars_are_not_stored_so_backspace_changes_the_screen() {
        let mut r = RenameState::new("s", "");
        type_all(&mut r, "e\u{301}\u{200d}");
        assert_eq!(r.buffer, "e");
        r.key(Key::Backspace);
        assert_eq!(r.buffer, "");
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

    #[test]
    fn a_paste_is_appended_without_control_characters() {
        let mut r = RenameState::new("s1", "ab");
        r.paste("c\nd\r\te\u{1b}[\u{7}f\u{7f}\u{85}g");
        assert_eq!(r.buffer, "abcde[fg");
    }

    #[test]
    fn a_paste_stops_at_the_cap_and_drops_the_rest() {
        let mut r = RenameState::new("s1", "abc");
        r.paste(&"x".repeat(50));
        assert_eq!(r.buffer, format!("abc{}", "x".repeat(21)));
        r.paste("more");
        assert_eq!(r.buffer.chars().count(), 24);
        assert!(!r.buffer.contains('m'));
    }

    #[test]
    fn a_paste_that_just_fits_fills_the_editor_exactly() {
        let mut r = RenameState::new("s1", "");
        r.paste(&"y".repeat(24));
        assert_eq!(r.buffer, "y".repeat(24));
        r.key(Key::Char('z'));
        assert_eq!(r.buffer, "y".repeat(24));
    }

    #[test]
    fn a_paste_counts_characters_as_typing_does_not_bytes_or_clusters() {
        let mut r = RenameState::new("s1", "");
        // Each letter and each combining mark is one character; 12 pairs fill the 24.
        r.paste(&"e\u{301}".repeat(20));
        assert_eq!(r.buffer, "e\u{301}".repeat(12));
        assert_eq!(r.buffer.chars().count(), 24);
        let mut r = RenameState::new("s1", "");
        r.paste(&"港🚢".repeat(20));
        assert_eq!(r.buffer, "港🚢".repeat(12));
        let mut typed = RenameState::new("s1", "");
        for c in "港🚢".repeat(20).chars() {
            typed.key(Key::Char(c));
        }
        assert_eq!(typed.buffer, r.buffer);
    }

    #[test]
    fn a_paste_of_only_control_characters_changes_nothing() {
        let mut r = RenameState::new("s1", "a");
        r.paste("\n\n\r\u{3}\u{1b}");
        assert_eq!(r.buffer, "a");
        r.paste("");
        assert_eq!(r.buffer, "a");
    }
}
