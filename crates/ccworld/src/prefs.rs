//! ccworld's own settings, in one JSON file: read as untrusted, and written back one changed
//! key at a time so unknown keys, their order and values we could not read survive.
//!
//! Must not know: the settings screen, the terminal or Claude Code's files.

mod keeper;

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ccworld_json::{Value, parse};

use crate::claude::settings_gen::Profile;
use crate::clock::Hours;
use crate::sys::{ensure_private_dir, read_capped, write_atomic};
use crate::text::{clean, truncate};
use crate::world::snowfall::Snow;

/// The largest settings file that is read.
pub const MAX_FILE: u64 = 64 * 1024;

/// The most cells a problem text takes.
const MAX_PROBLEM: usize = 60;

/// The most links a write follows. macOS reads no more than 32 links and Linux 40, so 32 is
/// the lowest bound among the systems ccworld runs on and a chain followed here can be read.
const MAX_LINK_HOPS: usize = 32;

/// The share of the plan limit, in percent, at which the sea ice starts to form when the file
/// gives no usable one (docs/decisions/0085).
pub const ICE_START_DEFAULT: u8 = 75;

/// The largest start the file may give: at 100 the ice could never form.
pub const ICE_START_MAX: u8 = 99;

/// Which limit the sea ice follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SeaIce {
    /// The 5-hour limit when the plan reports one, else the 7-day limit.
    #[default]
    Auto,
    /// The 5-hour limit.
    FiveHour,
    /// The 7-day limit.
    SevenDay,
}

impl SeaIce {
    fn text(self) -> &'static str {
        match self {
            SeaIce::Auto => "auto",
            SeaIce::FiveHour => "5h",
            SeaIce::SevenDay => "7d",
        }
    }

    fn from_text(s: &str) -> Option<SeaIce> {
        [SeaIce::Auto, SeaIce::FiveHour, SeaIce::SevenDay]
            .into_iter()
            .find(|v| v.text() == s)
    }
}

/// The settings in force.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefs {
    /// Which limit the sea ice follows.
    pub sea_ice: SeaIce,
    /// The share of the limit used, in percent from 0 to [`ICE_START_MAX`], at which the sea
    /// ice starts to form.
    pub ice_start: u8,
    /// Whether notifications are sent.
    pub notifications: bool,
    /// How the hour of every time shown is written.
    pub hours: Hours,
    /// How much snow falls on the harbour (docs/decisions/0126).
    pub snow: Snow,
    /// The keeper's launch profile: the file's fields laid over the built-in one, so what is
    /// shown is what is launched. Its directory is empty only where no built-in profile was
    /// given to [`PrefsFile::with_builtin`].
    pub keeper: Profile,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            sea_ice: SeaIce::Auto,
            ice_start: ICE_START_DEFAULT,
            notifications: true,
            hours: Hours::TwentyFour,
            snow: Snow::Normal,
            keeper: Profile::new(PathBuf::new()),
        }
    }
}

impl Prefs {
    /// What is in force after saving `chosen` failed, where `self` is the file as it now reads
    /// and `seen` the file as it read when the choice was made: `self`, with the sea ice, its
    /// start, notifications, clock and snow that `chosen` changed laid over it. The keeper's
    /// fields stay the file's, because the keeper is launched from the file.
    #[must_use]
    pub fn with_unsaved(mut self, seen: &Prefs, chosen: &Prefs) -> Prefs {
        if chosen.sea_ice != seen.sea_ice {
            self.sea_ice = chosen.sea_ice;
        }
        if chosen.ice_start != seen.ice_start {
            self.ice_start = chosen.ice_start;
        }
        if chosen.notifications != seen.notifications {
            self.notifications = chosen.notifications;
        }
        if chosen.hours != seen.hours {
            self.hours = chosen.hours;
        }
        if chosen.snow != seen.snow {
            self.snow = chosen.snow;
        }
        self
    }
}

/// What a stat said about the file: modification time and size, `None` for no file.
type Stamp = Option<(SystemTime, u64)>;

/// The settings file: its content as last read, kept whole, and why it cannot be read now, if
/// so (docs/decisions/0191).
pub struct PrefsFile {
    path: PathBuf,
    raw: Option<Value>,
    problem: Option<String>,
    stamp: Stamp,
    builtin: Profile,
}

fn stamp(path: &Path) -> Stamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// What reading the file found.
enum Found {
    /// No file: all defaults, nothing wrong.
    Missing,
    /// A JSON object.
    Object(Value),
    /// A plain-words problem.
    Problem(String),
}

fn read(path: &Path) -> Found {
    let text = match read_capped(path, MAX_FILE) {
        Ok(Some(text)) => text,
        Ok(None) => return nothing_read(path),
        Err(e) => return Found::Problem(format!("settings file unreadable: {}", e.kind())),
    };
    match parse(&text) {
        Ok(v @ Value::Object(_)) => Found::Object(v),
        _ => Found::Problem("settings file is not valid JSON".to_string()),
    }
}

/// Tells why `read_capped` gave nothing for `path`: missing, not a regular file, too large
/// or not text.
fn nothing_read(path: &Path) -> Found {
    let text = match fs::metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Found::Missing,
        Ok(m) if m.is_file() && m.len() > MAX_FILE => "settings file too large".to_string(),
        Ok(m) if m.is_dir() => format!("settings file unreadable: {}", ErrorKind::IsADirectory),
        Ok(m) if !m.is_file() => {
            format!("settings file unreadable: {}", ErrorKind::InvalidInput)
        }
        _ => "settings file is not valid JSON".to_string(),
    };
    Found::Problem(text)
}

/// Where a write to `path` must go: `path` itself, or the file a link at `path` points to,
/// even if that file does not exist yet. A link in the directory part is followed too, so a
/// config directory that is a link to a dotfiles directory is written in the real one.
fn link_target(path: &Path) -> io::Result<PathBuf> {
    link_target_within(path, MAX_LINK_HOPS)
}

/// [`link_target`] with the bound on followed links given, so tests can use a small one.
fn link_target_within(path: &Path, max_hops: usize) -> io::Result<PathBuf> {
    // A missing directory stays as given: `ensure_private_dir` creates it.
    let resolved = match (path.parent().map(fs::canonicalize), path.file_name()) {
        (Some(Ok(dir)), Some(name)) => dir.join(name),
        _ => path.to_path_buf(),
    };
    let path = resolved.as_path();
    if !fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Ok(path.to_path_buf());
    }
    match fs::canonicalize(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            // Every dangling link on the way is followed, so the last target is written and no
            // link in the chain is replaced.
            let mut to = path.to_path_buf();
            for _ in 0..max_hops {
                if !fs::symlink_metadata(&to).is_ok_and(|m| m.file_type().is_symlink()) {
                    break;
                }
                let next = fs::read_link(&to)?;
                to = to.parent().map_or(next.clone(), |p| p.join(&next));
            }
            if fs::symlink_metadata(&to).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(e);
            }
            match to.parent().map(fs::canonicalize) {
                Some(Ok(dir)) => Ok(dir.join(to.file_name().unwrap_or_default())),
                _ => Err(e),
            }
        }
        other => other,
    }
}

impl PrefsFile {
    /// Reads `path`; never fails. A missing file is all defaults and creates nothing; a
    /// damaged one is all defaults with a [`problem`](Self::problem) and refuses writes. One
    /// damaged later keeps what was last read from it.
    pub fn load(path: PathBuf) -> PrefsFile {
        let mut file = PrefsFile {
            path,
            raw: None,
            problem: None,
            stamp: None,
            builtin: Prefs::default().keeper,
        };
        file.read_again();
        file
    }

    /// The same file with `builtin` as the profile its `keeper` object is laid over.
    #[must_use]
    pub fn with_builtin(mut self, builtin: Profile) -> PrefsFile {
        self.builtin = builtin;
        self
    }

    fn read_again(&mut self) {
        self.stamp = stamp(&self.path);
        self.problem = None;
        match read(&self.path) {
            Found::Missing => self.raw = Some(Value::Object(Vec::new())),
            Found::Object(v) => self.raw = Some(v),
            Found::Problem(p) => self.problem = Some(truncate(&clean(&p), MAX_PROBLEM)),
        }
    }

    /// The settings in the file as last read; a missing key or a bad value gives its default.
    pub fn prefs(&self) -> Prefs {
        let default = Prefs {
            keeper: self.builtin.clone(),
            ..Prefs::default()
        };
        let Some(raw) = &self.raw else {
            return default;
        };
        Prefs {
            sea_ice: raw
                .get("sea_ice")
                .and_then(Value::as_str)
                .and_then(SeaIce::from_text)
                .unwrap_or(default.sea_ice),
            ice_start: raw
                .get("ice_start")
                .and_then(Value::as_u64)
                .and_then(|n| u8::try_from(n).ok())
                .filter(|n| *n <= ICE_START_MAX)
                .unwrap_or(default.ice_start),
            notifications: raw
                .get("notifications")
                .and_then(Value::as_bool)
                .unwrap_or(default.notifications),
            hours: raw
                .get("clock")
                .and_then(Value::as_str)
                .and_then(Hours::from_text)
                .unwrap_or(default.hours),
            snow: raw
                .get("snow")
                .and_then(Value::as_str)
                .and_then(Snow::from_word)
                .unwrap_or(default.snow),
            keeper: keeper::read(Some(raw), &default.keeper),
        }
    }

    /// The keeper's launch profile: `builtin`, with every field the file's `keeper` object
    /// gives a usable value for laid over it. Another directory from the file drops the notes
    /// file of `builtin`. A missing file, or one never read, is `builtin`.
    pub fn keeper(&self, builtin: &Profile) -> Profile {
        keeper::read(self.raw.as_ref(), builtin)
    }

    /// Whether [`prefs`](Self::prefs) gives what was once read, not only the defaults for want
    /// of it.
    pub fn has_read(&self) -> bool {
        self.raw.is_some()
    }

    /// Why the file cannot be read, in plain words of at most 60 cells.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Saves `p`, writing only the keys, also those inside `keeper`, that differ from what
    /// [`prefs`](Self::prefs) gave before the call, and keeping every other key as the file
    /// now has it; nothing is written when nothing differs. A damaged file is never
    /// overwritten. A symlink is written at its target.
    pub fn set(&mut self, p: &Prefs, uid: u32) -> io::Result<()> {
        // Compared with what the caller last saw, so that a key it never touched is not
        // written back over a hand edit made since, `keeper.safety` among them.
        let seen = self.prefs();
        // A same-size edit within one timestamp tick would slip past `reload_if_changed`, so
        // read unconditionally.
        self.read_again();
        let (Some(raw), None) = (&self.raw, &self.problem) else {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "the settings file could not be read",
            ));
        };
        let mut next = raw.clone();
        if p.sea_ice != seen.sea_ice {
            next.set("sea_ice", Value::from(p.sea_ice.text()));
        }
        if p.ice_start != seen.ice_start {
            next.set("ice_start", Value::from(u64::from(p.ice_start)));
        }
        if p.notifications != seen.notifications {
            next.set("notifications", Value::Bool(p.notifications));
        }
        if p.hours != seen.hours {
            next.set("clock", Value::from(p.hours.text()));
        }
        if p.snow != seen.snow {
            next.set("snow", Value::from(p.snow.word()));
        }
        keeper::write(&mut next, &seen.keeper, &p.keeper)?;
        if next == *raw {
            return Ok(());
        }
        let target = link_target(&self.path)?;
        if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
            ensure_private_dir(dir, uid)?;
        }
        let mut text = next.to_pretty();
        text.push('\n');
        write_atomic(&target, text.as_bytes(), 0o600)?;
        self.raw = Some(next);
        self.stamp = stamp(&self.path);
        Ok(())
    }

    /// Re-reads the file if its modification time or size changed, or if it could not be read
    /// last time; true if it changed or now reads differently.
    pub fn reload_if_changed(&mut self) -> bool {
        let same = stamp(&self.path) == self.stamp;
        // Permissions given back move neither the time nor the size.
        if same && self.problem.is_none() {
            return false;
        }
        let was = (self.raw.clone(), self.problem.clone());
        self.read_again();
        !same || was != (self.raw.clone(), self.problem.clone())
    }
}

#[cfg(test)]
mod broken_tests;
#[cfg(test)]
mod snow_tests;
#[cfg(test)]
mod tests;
