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
    /// among them) are left out, each character is cleaned and counted in cells as `key` does,
    /// and the paste ends at the first character that does not fit in [`MAX_NAME`] cells, so
    /// what is kept is the start of the text, never a gap. Never saves or cancels.
    pub fn paste(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            let shown = clean(c.encode_utf8(&mut [0; 4]));
            if width(&self.buffer) + width(&shown) > MAX_NAME {
                break;
            }
            self.buffer.push_str(&shown);
        }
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
        let r = RenameState::new("s1", &"x".repeat(56));
        assert_eq!(r.buffer, "x".repeat(40));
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
    fn the_41st_char_is_ignored_and_the_40th_kept() {
        let mut r = RenameState::new("s1", "");
        type_all(&mut r, &"x".repeat(39));
        r.key(Key::Char('y'));
        assert_eq!(r.buffer.chars().count(), 40);
        assert!(r.buffer.ends_with('y'));
        r.key(Key::Char('z'));
        assert!(r.buffer.ends_with('y'));
        assert_eq!(r.buffer.chars().count(), 40);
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
        type_all(&mut r, &"日".repeat(21));
        assert_eq!(r.buffer, "日".repeat(20));
        let r = RenameState::new("s", &"日".repeat(28));
        assert_eq!(r.buffer, "日".repeat(20));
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
        r.paste(&"x".repeat(60));
        assert_eq!(r.buffer, format!("abc{}", "x".repeat(37)));
        r.paste("more");
        assert_eq!(r.buffer.chars().count(), 40);
        assert!(!r.buffer.contains('m'));
    }

    #[test]
    fn a_paste_that_just_fits_fills_the_editor_exactly() {
        let mut r = RenameState::new("s1", "");
        r.paste(&"y".repeat(40));
        assert_eq!(r.buffer, "y".repeat(40));
        r.key(Key::Char('z'));
        assert_eq!(r.buffer, "y".repeat(40));
    }

    #[test]
    fn a_paste_counts_cells_as_typing_does() {
        let text = "港🚢e\u{301}日".repeat(20);
        let mut pasted = RenameState::new("s1", "");
        pasted.paste(&text);
        // The ship is not in the width tables, so it is shown as `?`, one cell.
        assert_eq!(pasted.buffer, format!("{}港?e", "港?e日".repeat(6)));
        assert_eq!(width(&pasted.buffer), 40);
        let mut typed = RenameState::new("s1", "");
        for c in text.chars() {
            typed.key(Key::Char(c));
        }
        assert_eq!(pasted.buffer, typed.buffer);
    }

    #[test]
    fn a_wide_character_that_does_not_fit_is_not_inserted_and_ends_the_paste() {
        let mut r = RenameState::new("s1", &"x".repeat(39));
        r.paste("日b");
        assert_eq!(r.buffer, "x".repeat(39));
        let mut r = RenameState::new("s1", &"x".repeat(38));
        r.paste("日b");
        assert_eq!(r.buffer, format!("{}日", "x".repeat(38)));
    }

    #[test]
    fn combining_marks_take_no_room_at_the_cap() {
        let mut r = RenameState::new("s1", &"x".repeat(39));
        r.paste("e\u{301}\u{301}");
        assert_eq!(r.buffer, format!("{}e", "x".repeat(39)));
        assert_eq!(width(&r.buffer), 40);
        let mut r = RenameState::new("s1", &"x".repeat(40));
        r.paste("\u{301}\u{200d}");
        assert_eq!(r.buffer, "x".repeat(40));
    }

    #[test]
    fn a_pasted_tab_or_other_unshown_character_is_cleaned_as_typing_cleans_it() {
        let mut r = RenameState::new("s1", "");
        r.paste("a\u{e000}b");
        let mut typed = RenameState::new("s1", "");
        type_all(&mut typed, "a\u{e000}b");
        assert_eq!(r.buffer, typed.buffer);
        assert_eq!(r.buffer, "a?b");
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
