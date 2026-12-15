//! Pixel writes that a caller accounts for separately from the canvas's block restoration.
//!
//! Must not know which layer is being painted or who reads the changes.

use ccworld_term::Rgb;

use super::{Alpha, Canvas, mix};

impl Canvas {
    /// Lets `paint` write pixels whose caller will restore and report changes separately.
    pub(crate) fn without_tracking<T>(&mut self, paint: impl FnOnce(&mut Self) -> T) -> T {
        let track = self.track.take();
        let result = paint(self);
        self.track = track;
        result
    }

    /// Writes a pixel whose caller will restore and report the change separately.
    pub(crate) fn set_untracked(&mut self, x: i32, y: i32, colour: Rgb) {
        if let Some(pixel) = self.untracked_pixel(x, y) {
            *pixel = colour;
        }
    }

    /// Blends a pixel whose caller will restore and report the change separately.
    pub(crate) fn blend_untracked(&mut self, x: i32, y: i32, colour: Rgb, alpha: Alpha) {
        if let Some(pixel) = self.untracked_pixel(x, y) {
            *pixel = mix(*pixel, colour, alpha);
        }
    }

    fn untracked_pixel(&mut self, x: i32, y: i32) -> Option<&mut Rgb> {
        let at = self.index(x, y)?;
        self.stamp = 0;
        self.px.get_mut(at)
    }

    /// Reports the block at an in-picture pixel to readers without asking the base to restore it.
    pub(crate) fn mark_changed(&mut self, x: i32, y: i32) {
        if (0..self.w).contains(&x)
            && (0..self.h).contains(&y)
            && let Some(track) = self.track.as_mut()
        {
            track.mark_changed(x, y);
        }
    }
}
