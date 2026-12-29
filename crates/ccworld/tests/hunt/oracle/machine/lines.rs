//! What the transcript's lines do to one session's state (R12, R14): an API error, the plan
//! limit, a real prompt and an assistant reply, each stamped when it was written. Split from the
//! state machine, whose private fields it reads and changes.
//!
//! Must not know: files, the app, the screen or which step wrote the line.

use super::{Agent, Machine, State};

impl Machine {
    /// Why a transcript line stamped `ts` cannot be followed plainly, if it cannot: an
    /// event or a busy status newer than the line makes it stale to the app (R14).
    fn stale(&self, ts: u64) -> Option<&'static str> {
        (ts <= self.newest).then_some("a transcript line was stamped no later than an event")
    }

    /// A transcript line that is an API error (R14), stamped `ts`. The line is newer than
    /// everything the session did, so a session that is working, resting or done takes the
    /// error at once; one that waits on a prompt holds the line back.
    pub(crate) fn error_line(&mut self, ts: u64) -> Result<(), &'static str> {
        if let Some(why) = self.stale(ts) {
            return Err(why);
        }
        match self.state {
            // The newest error line replaces the limit line, which was the last one read.
            State::Idle
            | State::Working
            | State::Ended
            | State::Done
            | State::Error
            | State::Limit => {
                self.release();
                self.ended = None;
                self.state = State::Error;
                self.error_line_at = Some(ts);
                Ok(())
            }
            State::Blocked => Err("a transcript line the state machine does not answer plainly"),
        }
    }

    /// The plan limit no longer holds the session, which stays as it is: the line is read no
    /// more, so the clock going back brings nothing back.
    pub(super) fn release(&mut self) {
        self.limit_until = None;
        self.limit_met = false;
    }

    /// A transcript line that is a plan-limit rejection resetting at `resets` (R14): the
    /// session is limited until then. A line near the reset may be read after it.
    pub(crate) fn limit_line(
        &mut self,
        ts: u64,
        now: u64,
        resets: u64,
    ) -> Result<(), &'static str> {
        if let Some(why) = self.stale(ts) {
            return Err(why);
        }
        if now.saturating_add(super::super::RESET_SLACK_MS) >= resets {
            return Err("the plan limit may have lifted");
        }
        match self.state {
            State::Idle
            | State::Working
            | State::Ended
            | State::Done
            | State::Error
            | State::Limit => {
                self.ended = None;
                self.state = State::Limit;
                self.limit_until = Some(resets);
                self.limit_at = ts;
                self.limit_met = true;
                self.pending_rate = None;
                Ok(())
            }
            // A prompt open on the person is cleared only by evidence that it resolved (R12),
            // and a limit line is none; the limit takes the session when the prompt closes.
            State::Blocked => {
                self.limit_until = Some(resets);
                self.limit_at = ts;
                self.limit_met = true;
                self.pending_rate = None;
                Ok(())
            }
        }
    }

    /// A real prompt in the transcript, stamped `ts`: it closes the main agent's prompts opened
    /// before it (R12) and ends a rate limit's wait (R14).
    pub(crate) fn user_line(&mut self, ts: u64) -> Result<(), &'static str> {
        if matches!(self.state, State::Error | State::Limit) {
            return Err("a prompt line came for a session in an error or a limit");
        }
        self.ends_rate_wait(ts)?;
        let before = self.blocks.len();
        self.blocks
            .retain(|b| b.since >= ts || b.agent != Agent::Main);
        self.answered[0].ended = Some(self.answered[0].ended.unwrap_or(0).max(ts));
        if self.blocks.len() < before {
            self.settle(State::Working);
        }
        Ok(())
    }

    /// An assistant reply in the transcript, stamped `ts`: a rate limit's retry went on.
    pub(crate) fn reply_line(&mut self, ts: u64) -> Result<(), &'static str> {
        self.replied(ts);
        self.ends_rate_wait(ts)
    }

    /// A reply after a turn's end is the session going on (decision 0198).
    pub(crate) fn replied(&mut self, ts: u64) {
        if self.state == State::Ended && self.ended.is_some_and(|end| ts > end) {
            self.woke();
        }
    }

    /// A line stamped `ts` that ends a rate limit's wait once the app has read it (R14).
    fn ends_rate_wait(&mut self, ts: u64) -> Result<(), &'static str> {
        let Some(p) = self.pending_rate else {
            return Ok(());
        };
        if ts > p {
            // A line stamped in the last two scans of the minute may be read after the error fires.
            if ts + 2_000 >= p + super::RATE_SILENCE_MS {
                return Err("a line came as the rate limit's minute ended");
            }
            self.clear_at = Some(ts + super::READ_LAG_MS);
        }
        Ok(())
    }
}
