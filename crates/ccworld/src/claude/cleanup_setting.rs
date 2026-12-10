//! Claude Code's `cleanupPeriodDays` as the user's own settings file gives it: how long
//! Claude Code keeps a session's transcript before deleting it (docs/decisions/0050).
//!
//! Read only. Nothing here writes to that file, and nothing deletes a transcript: ccworld
//! reports the setting so that the user can decide.
//!
//! Must not know: transcripts, the token history, how the value is worded to the keeper.

use std::fs;
use std::path::Path;

use super::settings::MAX_SETTINGS;
use crate::sys::read_capped;

/// The name of the setting in Claude Code's settings file.
pub const KEY: &str = "cleanupPeriodDays";

/// What the settings file says about [`KEY`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cleanup {
    /// There is no file, or it has no such setting: Claude Code's own default applies.
    Unset,
    /// The setting, as a whole number of days.
    Days(i64),
    /// The file is there but says nothing that can be used: the reason, which holds no path.
    Unreadable(String),
}

/// The setting in the file at `settings_file`, which is read once and never written.
pub fn read(settings_file: &Path) -> Cleanup {
    let text = match read_capped(settings_file, MAX_SETTINGS) {
        Ok(Some(text)) => text,
        // A missing file is no setting; one that is there but cannot be taken as text is not.
        Ok(None) if fs::metadata(settings_file).is_err() => return Cleanup::Unset,
        Ok(None) => {
            return Cleanup::Unreadable("it is not a text file of at most 1 MiB".to_owned());
        }
        Err(e) => return Cleanup::Unreadable(format!("it cannot be read ({:?})", e.kind())),
    };
    let Ok(root) = ccworld_json::parse(&text) else {
        return Cleanup::Unreadable("it is not valid JSON".to_owned());
    };
    match root.get(KEY) {
        None => Cleanup::Unset,
        Some(value) => value.as_i64().map_or_else(
            || Cleanup::Unreadable(format!("{KEY} is not a whole number")),
            Cleanup::Days,
        ),
    }
}

#[cfg(test)]
mod tests;
