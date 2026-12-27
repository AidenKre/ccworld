//! `FakeTerminal`, a `Terminal` for tests: it hands out scripted input and records every call,
//! so a test can assert on what the app asked of the terminal.
//!
//! Must not know: file formats, escape bytes.

use std::collections::{HashSet, VecDeque};
use std::io;
use std::time::Duration;

use ccworld_term::{Caps, Frame, Input, Notification, Scroll, Sprite, Terminal, Typed};

/// A terminal that answers nothing on its own: a test pushes each answer (`Input::Switched`,
/// `Input::Focused`) into `inputs`, so it decides when and what arrives.
#[derive(Debug, Default)]
pub struct FakeTerminal {
    /// Reported by `size`.
    pub size: (u16, u16),
    /// Reported by `caps`.
    pub caps: Caps,
    /// Reported by `cell_pixels`.
    pub cell: Option<(u16, u16)>,
    /// What every `set_sprites` call was given, oldest first.
    pub sprites: Vec<Vec<Sprite>>,
    /// What each `poll_input` returns, one batch per call; empty once used up.
    pub inputs: VecDeque<Vec<Input>>,
    /// Every frame presented, oldest first.
    pub frames: Vec<Frame>,
    /// The cells named by every `present_touched` call, oldest first; a call also records its
    /// frame in `frames`.
    pub touched: Vec<Vec<(u16, u16)>>,
    /// Every notification sent, oldest first.
    pub notes: Vec<Notification>,
    /// Every title asked for, oldest first, repeats left out as the real terminal writes them.
    pub titles: Vec<String>,
    /// The pid of every `focus_session` call, oldest first.
    pub switches: Vec<u32>,
    /// The pids of every `request_focused` call, oldest first.
    pub focus_asks: Vec<Vec<u32>>,
    /// How many `request_visibility` calls were made.
    pub visibility_asks: usize,
    /// Reported by `remote_status`.
    pub remote: Option<String>,
    /// Reported by `signalled`.
    pub signalled: Option<i32>,
    /// Reported by `reaches_screens`.
    pub screens: bool,
    /// The pid of every `request_screen` call, oldest first.
    pub screen_asks: Vec<u32>,
    /// Every `send_typed` call as (pid, window, what), oldest first.
    pub typed: Vec<(u32, u64, Typed)>,
    /// Every `scroll_screen` call as (pid, window, step), oldest first.
    pub scrolls: Vec<(u32, u64, Scroll)>,
    /// What the last `set_typing` said.
    pub typing: bool,
    /// How many `close_screen` calls were made.
    pub screen_closes: usize,
}

impl Terminal for FakeTerminal {
    fn size(&self) -> (u16, u16) {
        self.size
    }

    fn caps(&self) -> Caps {
        self.caps
    }

    fn cell_pixels(&self) -> Option<(u16, u16)> {
        self.cell
    }

    fn set_sprites(&mut self, sprites: Vec<Sprite>) {
        self.sprites.push(sprites);
    }

    fn poll_input(&mut self, _timeout: Duration) -> Vec<Input> {
        self.inputs.pop_front().unwrap_or_default()
    }

    fn set_title(&mut self, title: &str) {
        if self.titles.last().is_none_or(|last| last != title) {
            self.titles.push(title.to_owned());
        }
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        self.frames.push(frame.clone());
        Ok(())
    }

    /// Records the cells named, and rejects cells that are not in row-major order without
    /// repeats, as the trait promises, and a frame that differs from the last one presented,
    /// of the same size, in a cell not named: the real adapter would not draw it.
    fn present_touched(&mut self, frame: &Frame, cells: &[(u16, u16)]) -> io::Result<()> {
        assert!(
            cells
                .windows(2)
                .all(|w| (w[0].1, w[0].0) < (w[1].1, w[1].0)),
            "cells must come in row-major order without repeats: {cells:?}"
        );
        let named: HashSet<(u16, u16)> = cells.iter().copied().collect();
        if let Some(before) = self.frames.last().filter(|b| b.cols() == frame.cols()) {
            for row in 0..frame.rows().min(before.rows()) {
                for col in 0..frame.cols() {
                    assert!(
                        before.get(col, row) == frame.get(col, row) || named.contains(&(col, row)),
                        "cell {col},{row} differs from the last frame and is not among those named"
                    );
                }
            }
        }
        self.touched.push(cells.to_vec());
        self.present(frame)
    }

    /// Rejects an id the real adapter would reject, so tests catch a bad one.
    fn notify(&mut self, n: &Notification) -> io::Result<()> {
        let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
        if n.id.is_empty() || !n.id.bytes().all(ok) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.notes.push(n.clone());
        Ok(())
    }

    fn focus_session(&mut self, pid: u32) {
        self.switches.push(pid);
    }

    fn request_focused(&mut self, pids: &[u32]) {
        self.focus_asks.push(pids.to_vec());
    }

    fn request_visibility(&mut self) {
        self.visibility_asks += 1;
    }

    fn reaches_screens(&self) -> bool {
        self.screens
    }

    fn request_screen(&mut self, pid: u32) {
        self.screen_asks.push(pid);
    }

    fn send_typed(&mut self, pid: u32, window: u64, what: Typed) {
        self.typed.push((pid, window, what));
    }

    /// The ticket given is the number of steps so far.
    fn scroll_screen(&mut self, pid: u32, window: u64, step: Scroll) -> u64 {
        self.scrolls.push((pid, window, step));
        self.scrolls.len() as u64
    }

    fn set_typing(&mut self, typing: bool) {
        self.typing = typing;
    }

    fn close_screen(&mut self) {
        self.screen_closes += 1;
    }

    fn remote_status(&self) -> Option<String> {
        self.remote.clone()
    }

    fn signalled(&self) -> Option<i32> {
        self.signalled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ccworld_term::{Cell, Key, Rgb, Style};

    fn note(id: &str) -> Notification {
        Notification {
            id: id.to_owned(),
            title: "t".to_owned(),
            body: "b".to_owned(),
        }
    }

    #[test]
    fn it_reports_what_it_was_given_and_hands_out_inputs_in_batches() {
        let mut t = FakeTerminal {
            size: (90, 30),
            caps: Caps { text_scale: true },
            remote: Some("no socket".to_owned()),
            ..FakeTerminal::default()
        };
        t.inputs
            .push_back(vec![Input::Key(Key::Tab), Input::FocusLost]);
        t.inputs.push_back(vec![Input::FocusGained]);
        assert_eq!(t.size(), (90, 30));
        assert!(t.caps().text_scale);
        assert_eq!(t.remote_status().as_deref(), Some("no socket"));
        let wait = Duration::ZERO;
        assert_eq!(t.poll_input(wait), [Input::Key(Key::Tab), Input::FocusLost]);
        assert_eq!(t.poll_input(wait), [Input::FocusGained]);
        assert_eq!(t.poll_input(wait), Vec::<Input>::new());
    }

    #[test]
    fn it_records_calls_and_never_answers_them() {
        let mut t = FakeTerminal::default();
        let frame = Frame::new(2, 1, Cell::Covered);
        t.present(&frame).unwrap();
        t.focus_session(7);
        t.request_focused(&[1, 2]);
        t.request_visibility();
        assert_eq!(t.visibility_asks, 1);
        assert_eq!(t.frames, [frame]);
        assert_eq!(t.switches, [7]);
        assert_eq!(t.focus_asks, [vec![1, 2]]);
        assert_eq!(t.poll_input(Duration::ZERO), Vec::<Input>::new());
    }

    #[test]
    fn present_touched_records_its_cells_and_refuses_a_change_outside_them() {
        let style = Style {
            fg: Rgb::new(1, 2, 3),
            bg: Rgb::new(0, 0, 0),
            bold: false,
        };
        let glyph = |ch| Cell::Glyph { ch, style };
        let mut t = FakeTerminal::default();
        let mut frame = Frame::new(2, 1, Cell::Covered);
        t.present(&frame).unwrap();
        frame.set(1, 0, glyph('x'));
        t.present_touched(&frame, &[(1, 0)]).unwrap();
        assert_eq!(t.touched, [vec![(1, 0)]]);
        assert_eq!(t.frames.len(), 2);
        frame.set(0, 0, glyph('y'));
        let outside = std::panic::catch_unwind(move || t.present_touched(&frame, &[(1, 0)]));
        assert!(outside.is_err());
    }

    #[test]
    fn present_touched_refuses_cells_out_of_row_major_order_or_repeated() {
        let frame = Frame::new(3, 2, Cell::Covered);
        let mut t = FakeTerminal::default();
        t.present_touched(&frame, &[(2, 0), (0, 1), (1, 1)])
            .unwrap();
        t.present_touched(&frame, &[]).unwrap();
        assert_eq!(t.touched.len(), 2);
        for bad in [
            vec![(1, 0), (0, 0)],
            vec![(0, 1), (2, 0)],
            vec![(1, 0), (1, 0)],
        ] {
            let mut t = FakeTerminal::default();
            let (frame, cells) = (frame.clone(), bad.clone());
            let refused = std::panic::catch_unwind(move || t.present_touched(&frame, &cells));
            assert!(refused.is_err(), "{bad:?}");
        }
    }

    #[test]
    fn signalled_reports_the_settable_flag() {
        let mut t = FakeTerminal::default();
        assert_eq!(t.signalled(), None);
        t.signalled = Some(1);
        assert_eq!(t.signalled(), Some(1));
    }

    #[test]
    fn notify_keeps_good_ids_and_rejects_bad_ones() {
        let mut t = FakeTerminal::default();
        t.notify(&note("ccw-1_A")).unwrap();
        for bad in ["", "a b", "ccw:1", "é"] {
            let err = t.notify(&note(bad)).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{bad:?}");
        }
        assert_eq!(t.notes, [note("ccw-1_A")]);
    }
}
