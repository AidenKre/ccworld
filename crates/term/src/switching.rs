//! What a person must still do before ccworld can switch windows, found by looking and never
//! by changing anything.
//!
//! Must not know: the app's types.

use std::collections::BTreeMap;
use std::path::Path;

use crate::rc::find_socket;
use crate::worker::{kitty_alive, ps_on_path};

/// Inside kitty, when its socket cannot be found.
const INSIDE: &str = "Enter cannot switch windows yet. kitty.conf needs these two lines:
      allow_remote_control socket-only
      listen_on unix:kitty
  Then quit kitty and start it again.";

/// Anywhere else, when no kitty is listening.
const OUTSIDE: &str = "This is not a kitty window, and ccworld runs in one. kitty.conf needs:
      allow_remote_control socket-only
      listen_on unix:kitty
  Then quit kitty, start it again and run ccworld there.";

/// What is left before ccworld can switch windows, as text for a person; `None` when a
/// remote-control socket is found the way the fleet view finds it. Looks only: nothing is
/// sent to the terminal and no file of it is read or written.
pub fn switching_step(env: &BTreeMap<String, String>, own_uid: u32) -> Option<&'static str> {
    let proc_root = Some(Path::new("/proc")).filter(|p| p.is_dir());
    let ps = ps_on_path(env);
    let alive = |pid| kitty_alive(pid, proc_root, ps.as_deref());
    if find_socket(env, own_uid, &alive).is_ok() {
        return None;
    }
    let inside = env.contains_key("KITTY_WINDOW_ID")
        || env.get("TERM").is_some_and(|term| term == "xterm-kitty");
    Some(if inside { INSIDE } else { OUTSIDE })
}

#[cfg(test)]
mod tests;
