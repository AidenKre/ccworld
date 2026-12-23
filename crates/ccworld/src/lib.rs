//! The ccworld application: the session model, the art, the user interface and the subcommands.
//! `main.rs` is a thin edge over it.
//!
//! Must not know: escape sequences or any terminal protocol; those are `ccworld_term`'s.

pub mod allocator;
pub mod app;
#[cfg(any(test, feature = "dev"))]
pub mod bench;
pub mod build;
pub mod build_name;
pub mod claude;
pub mod cli;
pub mod clock;
pub mod commands;
pub mod debug;
pub mod events;
#[cfg(any(test, feature = "gallery"))]
pub mod gallery;
pub mod hook;
pub mod jsonl;
pub mod keeper_adopt;
pub mod keeper_launch;
pub mod keeper_profile;
pub mod logbook;
pub mod model;
pub mod names_file;
pub mod paths;
pub mod prefs;
pub mod procs;
#[cfg(any(test, feature = "dev"))]
pub mod profile;
pub mod render;
pub mod setup;
pub mod status;
pub mod statusline;
pub mod sys;
#[cfg(test)]
pub mod testutil;
pub mod text;
pub mod tokens;
pub mod ui;
pub mod world;
