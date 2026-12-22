//! The copy of the history the screen reads, kept up to date by copying only the sessions that
//! changed: a history holds thousands of sessions, of which few change between two snapshots,
//! so a copy of every one would cost far more than the changes.
//!
//! Two copies take turns. The one last sent is held by the screen; the one before is, as a
//! rule, no longer, and is brought up to date and sent next. When the screen still holds it,
//! or too much changed, a whole copy is made.
//!
//! Must not know: how the history is read, which window shows it.

use std::sync::Arc;

use crate::tokens::History;
use crate::tokens::ingest::Touched;

/// When this many of every this many sessions changed, a whole copy is made: building it in
/// one go is cheaper than looking each of them up.
const WHOLE_IF: usize = 4;

/// The last two copies sent, and what changed in the last.
#[derive(Default)]
pub struct Mirror {
    /// The copy sent last.
    last: Option<Arc<History>>,
    /// The copy sent before it.
    spare: Option<Arc<History>>,
    /// What changed between `spare` and `last`.
    between: Touched,
}

impl Mirror {
    /// A copy of `history` without detail, equal to `history.without_detail()`, given that
    /// `touched` names every session that changed since the previous call.
    pub fn next(&mut self, history: &History, touched: Touched) -> Arc<History> {
        let behind = std::mem::take(&mut self.between).and(touched.clone());
        let reuse = match &behind {
            Touched::Sessions(ids) if ids.len() * WHOLE_IF < history.sessions.len() => self
                .spare
                .take()
                .and_then(|held| Arc::try_unwrap(held).ok()),
            _ => None,
        };
        let copy = match (reuse, &behind) {
            (Some(mut copy), Touched::Sessions(ids)) => {
                for id in ids {
                    match history.sessions.get(id) {
                        Some(session) => {
                            copy.sessions.insert(id.clone(), session.without_detail());
                        }
                        None => {
                            copy.sessions.remove(id);
                        }
                    }
                }
                copy.backfill_done = history.backfill_done;
                copy
            }
            _ => history.without_detail(),
        };
        let copy = Arc::new(copy);
        self.spare = self.last.replace(Arc::clone(&copy));
        self.between = touched;
        copy
    }

    /// Lets go of the spare copy, which the screen has most likely let go of too and which
    /// would otherwise stay in the process as long as the next snapshot is not sent; the next
    /// one is then a whole copy.
    pub fn rest(&mut self) {
        self.spare = None;
    }

    /// Whether a spare copy is held.
    #[cfg(test)]
    pub fn has_spare(&self) -> bool {
        self.spare.is_some()
    }
}

#[cfg(test)]
mod tests;
