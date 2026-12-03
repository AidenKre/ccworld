//! Turns the previous and next `Frame` into bytes. A control character is never emitted; U+FFFD
//! stands in for it.
//!
//! Must not know: sessions, pixels.
