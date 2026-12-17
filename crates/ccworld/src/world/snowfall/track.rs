//! What a repaint of the snow keeps of the paint before it: where each flake was drawn, and
//! which pixels a frame has to take off and paint again.
//!
//! Must not know: cells, sessions, files, the wind.

use super::Drawn;

#[cfg(test)]
mod tests;

/// Where a flake was drawn and how strongly. It is what tells a later frame whether the
/// flake has moved, and it takes the padding a flake has anyway.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Seen {
    /// Column.
    pub(super) x: u16,
    /// Row.
    pub(super) y: u16,
    /// Strength; 0 for a flake that is not drawn at all.
    pub(super) alpha: u16,
}

impl Seen {
    /// What `drawn` leaves, which is nothing for a flake that is out of sight or too faint to
    /// mix in.
    pub(super) fn of(drawn: Option<Drawn>) -> Seen {
        match drawn.filter(|d| d.alpha > 0) {
            Some(d) => Seen {
                x: u16::try_from(d.x).unwrap_or(u16::MAX),
                y: u16::try_from(d.y).unwrap_or(u16::MAX),
                alpha: d.alpha,
            },
            None => Seen::default(),
        }
    }

    /// The pixels this flake occupies when it is `rows` tall, before clipping.
    pub(super) fn pixels(self, rows: i32) -> impl Iterator<Item = (i32, i32)> {
        let top = i32::from(self.y);
        let end = if self.alpha > 0 { top + rows } else { top };
        (top..end).map(move |row| (i32::from(self.x), row))
    }
}

/// One bit for each pixel of a picture, for noting which ones to paint again.
#[derive(Debug, Default)]
pub(super) struct Marks {
    /// Pixels across and down.
    size: (i32, i32),
    /// The bits, row-major.
    bits: Vec<u64>,
    /// The words of `bits` that hold a mark, so a later frame clears those and not all of them.
    used: Vec<usize>,
}

impl Marks {
    /// No pixel marked, in a picture `w` by `h`.
    pub(super) fn new(w: i32, h: i32) -> Marks {
        let pixels = usize::try_from(w).unwrap_or(0) * usize::try_from(h).unwrap_or(0);
        Marks {
            size: (w, h),
            bits: vec![0; pixels.div_ceil(64)],
            used: Vec::new(),
        }
    }

    /// No pixel marked, in a picture `w` by `h`, reusing the bits when the picture is the same
    /// size: a picture of 1360 by 800 is 136 KB, which a frame should not allocate and zero
    /// again for the few words it marks.
    pub(super) fn reset(&mut self, w: i32, h: i32) {
        if self.size == (w, h) {
            for word in self.used.drain(..) {
                self.bits[word] = 0;
            }
        } else {
            *self = Marks::new(w, h);
        }
    }

    /// The bit of `(x, y)`: a word and the mask in it, none for a pixel outside the picture.
    fn bit(&self, x: i32, y: i32) -> Option<(usize, u64)> {
        let (w, h) = self.size;
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        let at = usize::try_from(y).ok()? * usize::try_from(w).ok()? + usize::try_from(x).ok()?;
        Some((at / 64, 1 << (at % 64)))
    }

    /// Marks `(x, y)`.
    pub(super) fn set(&mut self, x: i32, y: i32) {
        if let Some((word, mask)) = self.bit(x, y) {
            if self.bits[word] == 0 {
                self.used.push(word);
            }
            self.bits[word] |= mask;
        }
    }

    /// Whether `(x, y)` is marked.
    pub(super) fn is_set(&self, x: i32, y: i32) -> bool {
        self.bit(x, y)
            .is_some_and(|(word, mask)| self.bits[word] & mask != 0)
    }
}
