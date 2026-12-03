//! The state machine: each session's `Activity`, from hook events or, without them, from its
//! transcript.
//!
//! Must not know: files, pixels, the terminal, the UI.

mod fallback;
mod hooks;
