//! Every read of Claude Code's files and JSON. Reads go through `sys::read_capped`; unknown
//! fields are ignored and a missing one is `None`.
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
pub mod tokens_file;
pub mod transcript;
