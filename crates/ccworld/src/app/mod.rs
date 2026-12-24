//! The application: its state, key handling, the main loop, polling and slow jobs.
//!
//! Must not know: file formats, escape bytes.

#[cfg(test)]
pub mod fake;
pub mod marks;
pub mod recorder;
pub mod run;
mod sight;
pub mod slow;
pub mod sources;
pub mod state;
mod title;
