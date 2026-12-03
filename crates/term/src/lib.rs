//! Everything terminal-specific: escape sequences, kitty protocols, raw mode, the
//! remote-control socket, a process's `KITTY_*` environment and the words of terminal notices.
//! The app sees only `Terminal`, `Frame`, `Cell`, `Rgb`, `Input`, `Key`, `Caps`,
//! `Notification`, `OpenArgs` and `open()`.
//!
//! Must not know: the app's types.

pub mod diff;
pub mod frame;
pub mod input;
pub mod kitty;
pub mod locate;
pub mod ls;
pub mod notify;
pub mod rc;
#[cfg(test)]
pub mod testutil;
pub mod textsize;
pub mod tty;
pub mod worker;

pub use frame::Rgb;
