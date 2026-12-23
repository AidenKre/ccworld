//! The session model: state, rules, display names and notice decisions. It imports neither `ui`
//! nor `ccworld_term`.
//!
//! Must not know: files, pixels, the terminal, the UI.

pub mod cap;
pub mod clash;
pub mod fleet;
pub mod machine;
pub mod names;
pub mod notify;
pub mod types;
