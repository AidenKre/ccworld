//! Room for one value between two threads: each new one replaces the last, so a taker that is
//! away holds up nothing and piles up nothing.
//!
//! Must not know: what is passed.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
#[cfg(test)]
use std::{
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};

/// What both ends share.
struct State<T> {
    /// The value sent last, until it is taken.
    value: Option<T>,
    /// The sending end is gone.
    closed: bool,
    /// The taking end is gone.
    unwanted: bool,
}

/// The state and the word that it changed.
struct Shared<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

impl<T> Shared<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The sending end.
pub struct SlotSender<T>(Arc<Shared<T>>);

/// The taking end.
pub struct Slot<T>(Arc<Shared<T>>);

/// The taking end was dropped, so nothing sent will be taken.
#[derive(Debug, PartialEq, Eq)]
pub struct Unwanted;

/// An empty slot.
pub fn slot<T>() -> (SlotSender<T>, Slot<T>) {
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            value: None,
            closed: false,
            unwanted: false,
        }),
        changed: Condvar::new(),
    });
    (SlotSender(Arc::clone(&shared)), Slot(shared))
}

impl<T> SlotSender<T> {
    /// Puts `value` in the slot, dropping one not yet taken.
    pub fn send(&self, value: T) -> Result<(), Unwanted> {
        let mut state = self.0.lock();
        if state.unwanted {
            return Err(Unwanted);
        }
        let old = state.value.replace(value);
        drop(state);
        // Freed outside the lock: a snapshot's totals are large.
        drop(old);
        self.0.changed.notify_one();
        Ok(())
    }
}

impl<T> Drop for SlotSender<T> {
    fn drop(&mut self) {
        self.0.lock().closed = true;
        self.0.changed.notify_one();
    }
}

impl<T> Slot<T> {
    /// The value sent last, if it was not taken before.
    pub fn take(&self) -> Option<T> {
        self.0.lock().value.take()
    }

    /// [`Slot::take`], after waiting at most `wait` for a value to arrive.
    #[cfg(test)]
    pub fn recv_timeout(&self, wait: Duration) -> Result<T, RecvTimeoutError> {
        let end = Instant::now() + wait;
        let mut state = self.0.lock();
        loop {
            if let Some(value) = state.value.take() {
                return Ok(value);
            }
            if state.closed {
                return Err(RecvTimeoutError::Disconnected);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(RecvTimeoutError::Timeout);
            }
            let woken = self.0.changed.wait_timeout(state, left);
            state = woken.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Every value there is to take now: at most one.
    #[cfg(test)]
    pub fn try_iter(&self) -> impl Iterator<Item = T> {
        self.take().into_iter()
    }
}

impl<T> Drop for Slot<T> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.unwanted = true;
        let old = state.value.take();
        drop(state);
        drop(old);
    }
}

#[cfg(test)]
mod tests;
