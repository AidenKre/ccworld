//! The adapter's side of the porthole: whether it has one, and the calls handed on to it.
//!
//! Must not know: the app's types, how a window is read.

use super::Kitty;
use crate::porthole::{Porthole, Scroll, Typed};

/// The porthole, or none where remote calls are not set up: then every call does nothing.
#[derive(Default)]
pub(super) struct Slot(Option<Porthole>);

impl Slot {
    /// Whether another window can be reached at all.
    pub(super) fn open(&self) -> bool {
        self.0.is_some()
    }

    /// [`Porthole::read`].
    pub(super) fn read(&mut self, pid: u32) {
        if let Some(porthole) = self.0.as_mut() {
            porthole.read(pid);
        }
    }

    /// [`Porthole::send`], or nothing without one.
    pub(super) fn send(&mut self, pid: u32, window: u64, what: Typed) {
        if let Some(porthole) = self.0.as_mut() {
            porthole.send(pid, window, what);
        }
    }

    /// [`Porthole::scroll`], or nothing without one.
    pub(super) fn scroll(&mut self, pid: u32, window: u64, step: Scroll) -> u64 {
        let porthole = self.0.as_mut();
        porthole.map_or(0, |porthole| porthole.scroll(pid, window, step))
    }

    /// [`Porthole::close`].
    pub(super) fn close(&mut self) {
        if let Some(porthole) = self.0.as_mut() {
            porthole.close();
        }
    }
}

impl Kitty {
    /// This terminal able to show and type into another window, through `porthole`, whose
    /// answers must arrive on `Parts::incoming`.
    #[must_use]
    pub fn with_porthole(mut self, porthole: Porthole) -> Kitty {
        self.porthole = Slot(Some(porthole));
        self
    }
}
