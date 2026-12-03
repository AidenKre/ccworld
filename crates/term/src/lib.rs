//! Everything terminal-specific: escape sequences, kitty protocols, raw mode, the
//! remote-control socket, a process's `KITTY_*` environment and the words of terminal notices.
//! The app sees only `Terminal`, `Frame`, `Cell`, `Rgb`, `Input`, `Key`, `Caps`,
//! `Notification`, `OpenArgs` and `open()`.
//!
//! Must not know: the app's types.
