//! Sending the notices that are due, and keeping those a terminal that is not reading refused
//! until it reads again, while their session still needs the person (docs/decisions/0185).
//!
//! Must not know: file formats, escape bytes.

use std::cell::RefCell;
use std::io;

use ccworld_term::{Notification, Terminal};

use super::HELD_MAX;
use crate::app::state::App;
use crate::model::notify::{Notice, NoticeKind};
use crate::model::types::{Activity, FleetView};
use crate::ui::text::{LocalTime, notice_text};

/// Whether what `notice` tells is still so in `view`.
fn still_due(notice: &Notice, view: &FleetView) -> bool {
    let activity = || {
        let id = notice.session_id.as_deref()?;
        view.session(id).map(|s| &s.activity)
    };
    match &notice.kind {
        NoticeKind::Blocked(_) => matches!(activity(), Some(Activity::Blocked { .. })),
        NoticeKind::Errored(_) => matches!(activity(), Some(Activity::Error { .. })),
        NoticeKind::PlanLimit(limit) => view
            .plan_limit
            .as_ref()
            .is_some_and(|now| now.resets_at_s == limit.resets_at_s),
    }
}

impl App {
    /// `decided`, preceded by the refused notices that can now be sent. They are held for a
    /// focus answer again, as their window may have been looked at since. One whose session
    /// needs nothing any more, or has a newer notice, is dropped.
    pub(super) fn with_unsent(
        &mut self,
        decided: Vec<Notice>,
        view: &FleetView,
        term: &mut dyn Terminal,
    ) -> Vec<Notice> {
        if self.unsent.is_empty() {
            return decided;
        }
        self.unsent.retain(|old| {
            let newer = |n: &Notice| old.session_id.is_some() && n.session_id == old.session_id;
            still_due(old, view) && !decided.iter().any(newer)
        });
        if !self.prefs.notifications {
            self.unsent.clear();
        }
        if !term.keeping_up() {
            return decided;
        }
        let mut due = std::mem::take(&mut self.unsent);
        due.extend(decided);
        due
    }

    /// Sends `send`, with words taken from `view` as it is now. A notice the terminal refuses
    /// because it is not reading is kept for [`App::with_unsent`]; any other failure is said
    /// once.
    pub(super) fn send_notices(
        &mut self,
        send: Vec<Notice>,
        view: &FleetView,
        term: &mut dyn Terminal,
        now_ms: u64,
    ) {
        if send.is_empty() {
            return;
        }
        let secs = now_ms / 1000;
        let now_offset_s = self.offsets.current(secs, &*self.date);
        let offsets = RefCell::new(std::mem::take(&mut self.offsets));
        let date = &*self.date;
        let offset_at = |s: u64| offsets.borrow_mut().at(s, secs, date);
        for n in send {
            let local = LocalTime::new(&offset_at, now_offset_s, self.prefs.hours);
            let (title, body) = notice_text(&n, view, secs, local);
            let note = Notification {
                id: n.id.clone(),
                title,
                body,
            };
            match term.notify(&note) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.unsent.push(n),
                Err(e) => {
                    if !self.notify_failed {
                        self.notify_failed = true;
                        let why = format!("could not send a notification: {e}");
                        self.flash = Some((why, now_ms));
                    }
                }
            }
        }
        let over = self.unsent.len().saturating_sub(HELD_MAX);
        self.unsent.drain(..over);
        self.offsets = offsets.into_inner();
    }
}

#[cfg(test)]
mod tests;
