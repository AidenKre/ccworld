//! Blending individual pixels and horizontal spans clipped to the canvas.
//!
//! Must not know: sessions, files, cells.

use ccworld_term::Rgb;

use super::{Alpha, Canvas};

/// `a` toward `b` by `t`/256 per channel, rounded half up; `t` above 256 counts as 256.
pub fn mix(a: Rgb, b: Rgb, t: Alpha) -> Rgb {
    blend_toward(b, t)(a)
}

/// Prepares the fixed colour and opacity for blending into one pixel or a whole span.
pub(crate) fn blend_toward(colour: Rgb, opacity: Alpha) -> impl Fn(Rgb) -> Rgb {
    let incoming = opacity.min(256);
    let retained = 256 - incoming;
    let [red, green, blue] =
        [colour.r, colour.g, colour.b].map(|channel| u16::from(channel) * incoming + 128);
    move |pixel| {
        let blend_channel = |old: u8, weighted: u16| {
            // The sum is at most 255 * 256 + 128. Wrapping operations keep
            // overflow checks out of the span loop even in checked builds.
            u16::from(old)
                .wrapping_mul(retained)
                .wrapping_add(weighted)
                .to_be_bytes()[0]
        };
        Rgb::new(
            blend_channel(pixel.r, red),
            blend_channel(pixel.g, green),
            blend_channel(pixel.b, blue),
        )
    }
}

/// Sets every pixel of `span` to `c`, as `span.fill(c)` does. From four pixels up it writes
/// four and then copies the part written onto the part after it, doubling, which the
/// compiler does as block moves; it does not do that for a 3-byte pixel one by one.
pub(super) fn fill_doubling(span: &mut [Rgb], c: Rgb) {
    let Some(head) = span.first_chunk_mut::<4>() else {
        span.fill(c);
        return;
    };
    *head = [c; 4];
    let mut done = 4;
    while done < span.len() {
        let n = done.min(span.len() - done);
        span.copy_within(0..n, done);
        done += n;
    }
}

impl Canvas {
    /// Blends the pixels `x0..=x1` of row `y`, clipped to the canvas.
    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, c: Rgb, a: Alpha) {
        let (x0, x1) = (x0.max(0), x1.min(self.w - 1));
        // An empty run must not be noted: `touch_span` can mark a block for one.
        if x0 > x1 {
            return;
        }
        // `None` for a row off the canvas, which is not noted either.
        let Some(first) = self.index(x0, y) else {
            return;
        };
        let len = usize::try_from(x1 - x0 + 1).unwrap_or(0);
        let Some(row) = self.px.get_mut(first..first + len) else {
            return;
        };
        match self.track.as_mut() {
            Some(track) => track.touch_span(y, x0, x1 + 1),
            None => self.stamp = 0,
        }
        let blend = blend_toward(c, a);
        for pixel in row {
            *pixel = blend(*pixel);
        }
    }
}
