//! Whether the picture is out of sight, learnt from focus reports and the terminal's answers:
//! when to ask, when to stop drawing and when to draw again (docs/decisions/0099). Anything
//! short of a plain "hidden" draws. Also how long the terminal has not been reading, which
//! stops drawing too (docs/decisions/0190).
//!
//! Must not know: how the terminal finds out, or what a frame is.

/// Milliseconds between questions while the window is without focus.
pub(crate) const CHECK_MS: u64 = 2_000;
/// Longest a "hidden" answer holds without another. A switch queued ahead of a question takes
/// up to 2 s, so a healthy answer can be a little over 4 s after the last one.
pub(crate) const LAPSE_MS: u64 = 5_000;
/// A terminal unread this long has left the picture old: what it missed is not sailed through.
/// Under it, five ticks, the pause passes for a hitch and the ships carry on.
pub(crate) const STALE_MS: u64 = 1_000;

/// What is known about whether anybody can see the picture. It starts as seen, with focus.
#[derive(Debug, Default)]
pub(crate) struct Sight {
    /// A loss of focus was reported and no gain since: only then can the picture be hidden.
    unfocused: bool,
    /// When the last question was asked; none while the next is due at once.
    asked_ms: Option<u64>,
    /// A question is waiting for its answer; true once focus was gained after it was asked.
    question: Option<bool>,
    /// When the terminal last said hidden; none while drawing.
    hidden_ms: Option<u64>,
    /// Drawing resumed after a pause and no frame has been drawn since.
    resumed: bool,
    /// When the terminal was first found not reading; none while it reads.
    unread_ms: Option<u64>,
}

impl Sight {
    /// The window lost focus, which a switch to another tab does.
    pub(crate) fn focus_lost(&mut self) {
        self.unfocused = true;
    }

    /// The window has focus, so it is in sight.
    pub(crate) fn focus_gained(&mut self) {
        self.unfocused = false;
        self.asked_ms = None;
        self.question = self.question.map(|_| true);
        self.show();
    }

    /// The terminal's answer at `now_ms`. A "hidden" that arrives while focus is back, or
    /// answers a question asked before focus was last gained, is old and ignored.
    pub(crate) fn answer(&mut self, hidden: bool, now_ms: u64) {
        let outdated = self.question.take() == Some(true);
        if !hidden {
            self.show();
        } else if self.unfocused && !outdated {
            self.hidden_ms = Some(now_ms);
            self.resumed = false;
        }
    }

    /// Ends a pause that no answer has renewed for [`LAPSE_MS`], then says whether to ask the
    /// terminal now: every [`CHECK_MS`] without focus. A clock that stepped back counts as time
    /// passed, so neither waits for it to catch up.
    pub(crate) fn check(&mut self, now_ms: u64) -> bool {
        if self
            .hidden_ms
            .is_some_and(|at| now_ms.abs_diff(at) >= LAPSE_MS)
        {
            self.show();
        }
        let due = self.unfocused
            && self
                .asked_ms
                .is_none_or(|at| now_ms.abs_diff(at) >= CHECK_MS);
        if due {
            self.asked_ms = Some(now_ms);
            // The terminal drops this one while another waits, whose answer comes instead.
            self.question.get_or_insert(false);
        }
        due
    }

    /// Takes note of whether the terminal is reading at `now_ms`, and says whether it reads
    /// again after [`STALE_MS`] or more.
    pub(crate) fn read(&mut self, reading: bool, now_ms: u64) -> bool {
        if reading {
            let since = self.unread_ms.take();
            since.is_some_and(|at| now_ms.saturating_sub(at) >= STALE_MS)
        } else {
            self.unread_ms.get_or_insert(now_ms);
            false
        }
    }

    /// Whether the terminal has not been reading for [`STALE_MS`] or more at `now_ms`.
    pub(crate) fn stale(&self, now_ms: u64) -> bool {
        self.unread_ms
            .is_some_and(|at| now_ms.saturating_sub(at) >= STALE_MS)
    }

    /// Whether to draw nothing.
    pub(crate) fn paused(&self) -> bool {
        self.hidden_ms.is_some()
    }

    /// Whether a frame is owed at once, because drawing has just resumed.
    pub(crate) fn redraw_due(&self) -> bool {
        self.resumed
    }

    /// [`Sight::redraw_due`], paying the debt.
    pub(crate) fn take_resumed(&mut self) -> bool {
        std::mem::take(&mut self.resumed)
    }

    /// Ends a pause, if one is on.
    fn show(&mut self) {
        self.resumed |= self.hidden_ms.take().is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 100_000;

    fn paused() -> Sight {
        let mut s = Sight::default();
        s.focus_lost();
        assert!(s.check(T));
        s.answer(true, T);
        assert!(s.paused() && !s.redraw_due());
        s
    }

    #[test]
    fn it_asks_only_without_focus_and_then_every_check_interval() {
        let mut s = Sight::default();
        assert!(!s.check(T));
        s.focus_lost();
        assert!(s.check(T));
        assert!(!s.check(T + CHECK_MS - 1));
        assert!(s.check(T + CHECK_MS));
        // A clock that stepped back does not stop the questions.
        assert!(s.check(T - CHECK_MS));
        s.focus_gained();
        assert!(!s.check(T + 10 * CHECK_MS));
        s.focus_lost();
        assert!(s.check(T), "a new loss is asked about at once");
    }

    #[test]
    fn only_hidden_pauses_and_visible_or_focus_resumes_with_one_redraw() {
        let mut s = Sight::default();
        s.focus_lost();
        s.answer(false, T);
        assert!(!s.paused() && !s.redraw_due());

        let mut s = paused();
        s.answer(false, T + 1);
        assert!(!s.paused() && s.redraw_due());
        assert!(s.take_resumed());
        assert!(!s.redraw_due() && !s.take_resumed());

        let mut s = paused();
        s.focus_gained();
        assert!(!s.paused() && s.redraw_due());
        s.answer(true, T + 1);
        assert!(!s.paused(), "an old answer after the gain");
    }

    #[test]
    fn the_answer_to_a_question_from_before_the_last_gain_does_not_pause() {
        let mut s = Sight::default();
        s.focus_lost();
        assert!(s.check(T));
        s.focus_gained();
        s.focus_lost();
        // The terminal holds one question at a time, so this one is dropped.
        assert!(s.check(T + 100));
        s.answer(true, T + 200);
        assert!(!s.paused());
        assert!(s.check(T + 100 + CHECK_MS));
        s.answer(true, T + 200 + CHECK_MS);
        assert!(s.paused(), "the next answer is current");

        let mut s = paused();
        s.focus_gained();
        s.focus_lost();
        assert!(s.check(T + 100));
        s.answer(true, T + 200);
        assert!(s.paused(), "nothing was waiting at the gain");
    }

    #[test]
    fn hidden_again_before_the_frame_was_drawn_owes_no_frame() {
        let mut s = paused();
        s.answer(false, T + 1);
        s.answer(true, T + 2);
        assert!(s.paused() && !s.redraw_due());
    }

    #[test]
    fn only_a_terminal_unread_for_long_leaves_the_picture_stale() {
        let mut s = Sight::default();
        assert!(!s.read(true, T));
        assert!(!s.read(false, T));
        assert!(!s.read(false, T + 200), "still unread");
        assert!(!s.read(true, T + STALE_MS - 1));
        assert!(!s.read(false, T + STALE_MS));
        assert!(!s.read(false, T + STALE_MS + 400));
        // Counted from the first time it was found unread.
        assert!(s.read(true, T + 2 * STALE_MS));
        assert!(!s.read(true, T + 3 * STALE_MS), "told once");
    }

    #[test]
    fn a_pause_lapses_without_a_new_answer() {
        let mut s = paused();
        s.check(T + LAPSE_MS - 1);
        assert!(s.paused());
        s.answer(true, T + 4_000);
        s.check(T + LAPSE_MS);
        assert!(s.paused(), "the new answer renewed it");
        assert!(s.check(T + 4_000 + LAPSE_MS));
        assert!(!s.paused() && s.redraw_due());

        let mut s = paused();
        s.check(T - LAPSE_MS);
        assert!(!s.paused(), "a clock stepped back");
    }
}
