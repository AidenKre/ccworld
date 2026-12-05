//! Carries out the steps that change the files around a session: stray session files, the event
//! file, file ages and status line snapshots.
//!
//! Must not know: how steps are drawn or shrunk, or what the rules mean.

use std::fs::{self, DirBuilder, FileTimes, OpenOptions};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use ccworld::events::ROTATE_AT;

use super::{Case, start};
use crate::payload;
use crate::steps::{EvShape, Stray};

/// Removes whatever stands at `path`, a directory or a file or a link; a failure is the run's
/// to ignore.
fn clear(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    let gone = if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    match gone {
        Ok(()) | Err(_) => {}
    }
}

impl Case {
    /// Lays stray `n` of the given kind among the session files, in place of any it had.
    pub(super) fn stray(&self, n: u8, shape: Stray) {
        let pid = payload::stray_pid(n);
        let dir = self.paths.sessions_dir();
        let path = dir.join(format!("{pid}.json"));
        clear(&path);
        let born = start() - 60_000;
        let sid = payload::stray_sid(n);
        let file = |sid: &str, pid: u32, started: u64, size: usize| {
            payload::stray_file(n, pid, sid, started, size).into_bytes()
        };
        let whole = file(&sid, pid, born, 0);
        match shape {
            Stray::Oversize => {
                Case::put(
                    &path,
                    &file(&sid, pid, born, payload::session_limit() + 1),
                    false,
                );
            }
            Stray::Exact => Case::put(
                &path,
                &file(&sid, pid, born, payload::session_limit()),
                false,
            ),
            Stray::Dir => match fs::create_dir_all(&path) {
                Ok(()) | Err(_) => {}
            },
            Stray::Locked => {
                Case::put(&path, &whole, false);
                match fs::set_permissions(&path, fs::Permissions::from_mode(0o0)) {
                    Ok(()) | Err(_) => {}
                }
                // A user who may read anything (root) would make it an ordinary session.
                if fs::read(&path).is_ok() {
                    clear(&path);
                }
            }
            Stray::Key => Case::put(&dir.join(format!("{pid}.abcd.key")), b"secret", false),
            Stray::BadId => Case::put(&path, &file("../x", pid, born, 0), false),
            Stray::Mismatch => Case::put(&path, &file(&sid, pid + 1, born, 0), false),
            Stray::Link => {
                let target = self.paths.claude_dir.join(format!("stray-{n}.json"));
                Case::put(&target, &whole, false);
                match std::os::unix::fs::symlink(&target, &path) {
                    Ok(()) | Err(_) => {}
                }
            }
            Stray::Twin => Case::put(&path, &file(&payload::twin_sid(n), pid, born, 0), false),
            Stray::Early10 => Case::put(&path, &file(&sid, pid, born - 10_000, 0), false),
            Stray::Early11 => Case::put(&path, &file(&sid, pid, born - 11_000, 0), false),
        }
    }

    /// Changes the event file of the session in `slot`.
    pub(super) fn events(&self, slot: u8, shape: &EvShape) {
        let path = self
            .paths
            .events_dir()
            .join(format!("{}.jsonl", payload::sid(slot)));
        match shape {
            EvShape::Rotate => {
                if let Some(dir) = path.parent() {
                    match fs::create_dir_all(dir) {
                        Ok(()) | Err(_) => {}
                    }
                }
                // A sparse file: the size is what the app looks at, and it costs no disk.
                let file = OpenOptions::new().create(true).append(true).open(&path);
                if let Ok(f) = file
                    && f.metadata().is_ok_and(|m| m.len() <= ROTATE_AT)
                {
                    match f.set_len(ROTATE_AT + 1) {
                        Ok(()) | Err(_) => {}
                    }
                }
            }
            EvShape::Delete => clear(&path),
            EvShape::Line(n) => {
                Case::put(
                    &path,
                    &payload::padded_line(slot, self.now, usize::from(*n)),
                    true,
                );
            }
            EvShape::Bytes(bytes) => Case::put(&path, &payload::closed(bytes), true),
        }
    }

    /// Sets the modification time of the session's event files and snapshot back `secs`
    /// seconds from the run's clock.
    pub(super) fn age(&self, slot: u8, secs: u32) {
        let at = self.now.saturating_sub(u64::from(secs) * 1_000);
        let times = FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_millis(at));
        let id = payload::sid(slot);
        let files = [
            self.paths.events_dir().join(format!("{id}.jsonl")),
            self.paths.events_dir().join(format!("{id}.jsonl.1")),
            self.paths.statusline_dir().join(format!("{id}.json")),
        ];
        for path in files {
            if let Ok(f) = OpenOptions::new().write(true).open(path) {
                match f.set_times(times) {
                    Ok(()) | Err(_) => {}
                }
            }
        }
    }

    /// Replaces the session's status line snapshot with `text`.
    pub(super) fn snapshot(&self, slot: u8, text: &str) {
        let dir = self.paths.statusline_dir();
        if !dir.exists() {
            match DirBuilder::new().recursive(true).mode(0o700).create(&dir) {
                Ok(()) | Err(_) => {}
            }
        }
        let path = dir.join(format!("{}.json", payload::sid(slot)));
        Case::put(&path, text.as_bytes(), false);
    }
}
