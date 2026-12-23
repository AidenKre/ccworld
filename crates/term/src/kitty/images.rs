//! The adapter's side of the pictures over the cells: whether and at what size they can be
//! shown, their commands inside a frame's synchronized update, and their end on the way out.
//!
//! Must not know: the app's types.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::write_all_blocking;
use crate::diff::{SYNC_BEGIN, SYNC_END};
use crate::graphics::{self, Layer, Sprite};
use crate::input::Decoder;

#[cfg(test)]
mod tests;

/// What the adapter knows of images.
#[derive(Debug, Default)]
pub(super) struct Images {
    /// The terminal answered that it shows them.
    shown: bool,
    /// The window in pixels, as last reported.
    window: Option<(u16, u16)>,
    layer: Layer,
    /// An image has been sent, so there is one to delete on the way out. Shared with the
    /// panic hook.
    drew: Arc<AtomicBool>,
}

impl Images {
    /// Takes what `decoder` has learnt from the terminal.
    pub(super) fn note(&mut self, decoder: &Decoder) {
        self.shown = decoder.shows_images();
        self.window = decoder.window_pixels();
    }

    /// One cell of a window of `cells` in pixels, rounded down; `None` while unknown or while
    /// the terminal has not said that it shows images.
    pub(super) fn cell(&self, cells: (u16, u16)) -> Option<(u16, u16)> {
        let (width, height) = self.window.filter(|_| self.shown)?;
        let cell = (width.checked_div(cells.0)?, height.checked_div(cells.1)?);
        (cell.0 > 0 && cell.1 > 0).then_some(cell)
    }

    /// See `Terminal::set_sprites`.
    pub(super) fn set(&mut self, sprites: Vec<Sprite>) {
        self.layer.set(sprites);
    }

    /// The flag saying an image has been sent.
    pub(super) fn drew(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.drew)
    }

    /// Adds to `frame`, the bytes of a frame or nothing, the commands for the sprites wanted
    /// now, inside its synchronized update; `erased` says that the frame erases the screen.
    /// Nothing is added while `cell` is unknown.
    pub(super) fn append(&mut self, erased: bool, cell: Option<(u16, u16)>, frame: &mut Vec<u8>) {
        if erased {
            self.layer.forget();
        }
        let Some(cell) = cell else { return };
        let mut commands = Vec::new();
        self.layer.write(cell, &mut commands);
        if commands.is_empty() {
            return;
        }
        self.drew.store(true, Ordering::SeqCst);
        if frame.ends_with(SYNC_END) {
            frame.truncate(frame.len() - SYNC_END.len());
        } else {
            frame.extend_from_slice(SYNC_BEGIN);
        }
        frame.append(&mut commands);
        frame.extend_from_slice(SYNC_END);
    }
}

/// Deletes the images, when `drew` says any was sent. Leaving the alternate screen frees them
/// too; this does not rest on that. A failure is passed over: nothing can be done about it.
pub(super) fn drop_all(out: &mut dyn Write, drew: &AtomicBool) {
    if drew.load(Ordering::SeqCst) {
        let mut bytes = Vec::new();
        graphics::drop_all(&mut bytes);
        match write_all_blocking(out, &bytes) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// [`drop_all`], unless `done` says the terminal has been put back already.
pub(super) fn drop_once(out: &mut dyn Write, done: &AtomicBool, drew: &AtomicBool) {
    if !done.load(Ordering::SeqCst) {
        drop_all(out, drew);
    }
}
