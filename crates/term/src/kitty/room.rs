//! How much room the output buffer of the Kitty adapter keeps between frames.
//!
//! Must not know: what is in the buffer.

use crate::Frame;

/// The output buffer keeps up to this many bytes of room between frames. A full draw writes
/// 0.7 MB at 272x80 and 4.6 MB at 680x200, a tick's diff 28 KB on average and 0.24 MB at most,
/// and room the buffer has used stays resident until it is given back.
pub(super) const KEEP_BUF: usize = 256 * 1024;

/// Frees the room of `buf` that the next frames will not need: all of it after a full draw,
/// whose bytes are several times a tick's, and otherwise what is over `KEEP_BUF` once the
/// frame just written filled under a quarter of it (so a run of big frames does not make the
/// buffer grow and shrink each tick).
pub(super) fn give_back(buf: &mut Vec<u8>, full: bool) {
    if full {
        *buf = Vec::new();
    } else if buf.capacity() > KEEP_BUF && buf.len() * 4 < buf.capacity() {
        buf.shrink_to((buf.len() * 2).max(KEEP_BUF));
    }
}

/// Whether showing `frame` over `prev` draws the whole screen: nothing is known to be shown, or
/// what is has another size.
pub(super) fn is_full(prev: Option<&Frame>, frame: &Frame) -> bool {
    prev.is_none_or(|p| (p.cols(), p.rows()) != (frame.cols(), frame.rows()))
}

/// Frees the room of `buf` after the diff of `frame` over `prev` was written into it.
pub(super) fn trim(buf: &mut Vec<u8>, prev: Option<&Frame>, frame: &Frame) {
    give_back(buf, is_full(prev, frame));
}
