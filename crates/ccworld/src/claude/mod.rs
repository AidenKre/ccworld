//! Every read of Claude Code's files and JSON. Reads go through `sys::read_capped`; unknown
//! fields are ignored and a missing one is `None`.
//!
//! The exception is `telemetry`, which receives Claude Code's OpenTelemetry events on a local
//! port instead of reading a file; its JSON is read by the same rules.
//!
//! Must not know: state rules, pixels.

pub mod cleanup_setting;
pub mod compact;
pub mod hook_input;
pub mod keeper_hook;
pub mod repo;
pub mod sessions;
pub mod settings;
pub mod settings_gen;
pub mod statusline_input;
pub mod telemetry;
pub mod tokens_file;
pub mod transcript;
