//! The directories ccworld and Claude Code keep their files in.
//!
//! Must not know: Claude Code's file formats.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The directories in use: the home directory, Claude Code's configuration directory and
/// ccworld's own state directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// The user's home directory.
    pub home: PathBuf,
    /// `$CLAUDE_CONFIG_DIR`, else `<home>/.claude`.
    pub claude_dir: PathBuf,
    /// `$CCWORLD_STATE_DIR`, else `$XDG_STATE_HOME/ccworld`, else `<home>/.local/state/ccworld`.
    pub state_dir: PathBuf,
    /// `$CCWORLD_CONFIG_DIR`, else `$XDG_CONFIG_HOME/ccworld`, else `<home>/.config/ccworld`.
    pub config_dir: PathBuf,
}

/// The value of `key` when it is set to an absolute path; a relative one is ignored, as the
/// XDG specification says, so a stray `HOME=.` cannot aim ccworld at the current directory.
fn non_empty<'a>(env: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    env.get(key)
        .map(String::as_str)
        .filter(|v| Path::new(v).is_absolute())
}

impl Paths {
    /// Works the directories out from `env` alone; `None` when `HOME` is missing or empty.
    /// Empty and relative values count as unset.
    pub fn from_env(env: &BTreeMap<String, String>) -> Option<Paths> {
        let home = PathBuf::from(non_empty(env, "HOME")?);
        let claude_dir =
            non_empty(env, "CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), PathBuf::from);
        let state_dir = if let Some(dir) = non_empty(env, "CCWORLD_STATE_DIR") {
            PathBuf::from(dir)
        } else if let Some(xdg) = non_empty(env, "XDG_STATE_HOME") {
            PathBuf::from(xdg).join("ccworld")
        } else {
            home.join(".local/state/ccworld")
        };
        let config_dir = if let Some(dir) = non_empty(env, "CCWORLD_CONFIG_DIR") {
            PathBuf::from(dir)
        } else if let Some(xdg) = non_empty(env, "XDG_CONFIG_HOME") {
            PathBuf::from(xdg).join("ccworld")
        } else {
            home.join(".config/ccworld")
        };
        Some(Paths {
            home,
            claude_dir,
            state_dir,
            config_dir,
        })
    }

    /// Claude Code's live session files.
    pub fn sessions_dir(&self) -> PathBuf {
        self.claude_dir.join("sessions")
    }

    /// Claude Code's transcripts, one directory per project.
    pub fn projects_dir(&self) -> PathBuf {
        self.claude_dir.join("projects")
    }

    /// Claude Code's user settings.
    pub fn settings_file(&self) -> PathBuf {
        self.claude_dir.join("settings.json")
    }

    /// Where Claude Code caches its model catalog.
    pub fn catalog_dir(&self) -> PathBuf {
        self.claude_dir.join("cache/model-catalog")
    }

    /// ccworld's hook event files.
    pub fn events_dir(&self) -> PathBuf {
        self.state_dir.join("events")
    }

    /// ccworld's debug log files (docs/decisions/0051).
    pub fn debug_dir(&self) -> PathBuf {
        self.state_dir.join("debug")
    }

    /// ccworld's resource profiles, one file per run (docs/decisions/0053).
    pub fn profile_dir(&self) -> PathBuf {
        self.state_dir.join("profile")
    }

    /// ccworld's statusline snapshots.
    pub fn statusline_dir(&self) -> PathBuf {
        self.state_dir.join("statusline")
    }

    /// Where `telemetry serve` keeps what Claude Code's OpenTelemetry events say.
    pub fn telemetry_dir(&self) -> PathBuf {
        self.state_dir.join("telemetry")
    }

    /// The renames the user made.
    pub fn names_file(&self) -> PathBuf {
        self.state_dir.join("names.json")
    }

    /// When each session changed state (docs/decisions/0188).
    pub fn logbook_file(&self) -> PathBuf {
        self.state_dir.join("logbook.jsonl")
    }

    /// The lock of the one ccworld that writes the logbook.
    pub fn logbook_lock(&self) -> PathBuf {
        self.state_dir.join("logbook.lock")
    }

    /// ccworld's own settings.
    pub fn prefs_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    /// Where `setup` keeps its restore copies for this Claude configuration directory: one
    /// directory per config dir, so each one's file restores byte for byte on its own.
    pub fn setup_dir(&self) -> PathBuf {
        // Canonical when it exists, so two spellings of one directory share their copies.
        let key = self
            .claude_dir
            .canonicalize()
            .unwrap_or_else(|_| self.claude_dir.clone());
        self.state_dir.join("setup").join(format!(
            "{:016x}",
            fnv1a(key.as_os_str().as_encoded_bytes())
        ))
    }
}

/// FNV-1a 64, written out because `DefaultHasher` may change between Rust versions and what
/// it names or what `history.json` keeps of an id must stay the same across them.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn home_only_gives_the_defaults() {
        let p = Paths::from_env(&env(&[("HOME", "/h")])).unwrap();
        assert_eq!(p.home, PathBuf::from("/h"));
        assert_eq!(p.claude_dir, PathBuf::from("/h/.claude"));
        assert_eq!(p.state_dir, PathBuf::from("/h/.local/state/ccworld"));
        assert_eq!(p.sessions_dir(), PathBuf::from("/h/.claude/sessions"));
        assert_eq!(p.projects_dir(), PathBuf::from("/h/.claude/projects"));
        assert_eq!(p.settings_file(), PathBuf::from("/h/.claude/settings.json"));
        assert_eq!(
            p.catalog_dir(),
            PathBuf::from("/h/.claude/cache/model-catalog")
        );
        let s = "/h/.local/state/ccworld";
        assert_eq!(p.events_dir(), PathBuf::from(format!("{s}/events")));
        assert_eq!(p.statusline_dir(), PathBuf::from(format!("{s}/statusline")));
        assert_eq!(p.telemetry_dir(), PathBuf::from(format!("{s}/telemetry")));
        assert_eq!(p.names_file(), PathBuf::from(format!("{s}/names.json")));
        assert_eq!(
            p.logbook_file(),
            PathBuf::from(format!("{s}/logbook.jsonl"))
        );
        assert_eq!(p.logbook_lock(), PathBuf::from(format!("{s}/logbook.lock")));
        assert_eq!(
            p.setup_dir(),
            PathBuf::from(format!("{s}/setup/{:016x}", fnv1a(b"/h/.claude")))
        );
    }

    #[test]
    fn fnv1a_matches_the_published_vectors() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn setup_dir_differs_per_config_dir() {
        let a = Paths::from_env(&env(&[("HOME", "/h")])).unwrap();
        let b = Paths::from_env(&env(&[("HOME", "/h"), ("CLAUDE_CONFIG_DIR", "/b")])).unwrap();
        assert_ne!(a.setup_dir(), b.setup_dir());
        assert_eq!(a.setup_dir().parent(), b.setup_dir().parent());
    }

    #[test]
    fn setup_dir_is_shared_by_two_spellings_of_one_directory() {
        let tmp = crate::testutil::TempDir::new("spellings");
        let real = tmp.path().join("real");
        let link = tmp.path().join("link");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let home = tmp.path().to_str().unwrap();
        let via = |dir: &PathBuf| {
            let dir = dir.to_str().unwrap();
            Paths::from_env(&env(&[("HOME", home), ("CLAUDE_CONFIG_DIR", dir)])).unwrap()
        };
        assert_eq!(via(&real).setup_dir(), via(&link).setup_dir());
        let other = tmp.path().join("other");
        std::fs::create_dir(&other).unwrap();
        assert_ne!(via(&real).setup_dir(), via(&other).setup_dir());
    }

    #[test]
    fn overrides_apply_with_state_dir_beating_xdg() {
        let p = Paths::from_env(&env(&[
            ("HOME", "/h"),
            ("CLAUDE_CONFIG_DIR", "/c"),
            ("XDG_STATE_HOME", "/x"),
        ]))
        .unwrap();
        assert_eq!(p.claude_dir, PathBuf::from("/c"));
        assert_eq!(p.state_dir, PathBuf::from("/x/ccworld"));
        let p = Paths::from_env(&env(&[
            ("HOME", "/h"),
            ("XDG_STATE_HOME", "/x"),
            ("CCWORLD_STATE_DIR", "/s"),
        ]))
        .unwrap();
        assert_eq!(p.state_dir, PathBuf::from("/s"));
    }

    #[test]
    fn empty_values_are_ignored_and_home_is_required() {
        let p = Paths::from_env(&env(&[
            ("HOME", "/h"),
            ("CLAUDE_CONFIG_DIR", ""),
            ("XDG_STATE_HOME", ""),
            ("CCWORLD_STATE_DIR", ""),
        ]))
        .unwrap();
        assert_eq!(p.claude_dir, PathBuf::from("/h/.claude"));
        assert_eq!(p.state_dir, PathBuf::from("/h/.local/state/ccworld"));
        assert_eq!(Paths::from_env(&env(&[])), None);
        assert_eq!(Paths::from_env(&env(&[("HOME", "")])), None);
    }

    #[test]
    fn relative_values_are_ignored() {
        let p = Paths::from_env(&env(&[
            ("HOME", "/h"),
            ("CLAUDE_CONFIG_DIR", "rel"),
            ("XDG_STATE_HOME", "rel"),
            ("CCWORLD_STATE_DIR", "rel"),
        ]))
        .unwrap();
        assert_eq!(p.claude_dir, PathBuf::from("/h/.claude"));
        assert_eq!(p.state_dir, PathBuf::from("/h/.local/state/ccworld"));
        assert_eq!(Paths::from_env(&env(&[("HOME", "rel")])), None);
    }

    #[test]
    fn prefs_file_follows_config_dir_then_xdg_then_home() {
        let h = [("HOME", "/srv/h")];
        let p = Paths::from_env(&env(&h)).unwrap();
        assert_eq!(
            p.prefs_file(),
            PathBuf::from("/srv/h/.config/ccworld/settings.json")
        );
        let p = Paths::from_env(&env(&[("HOME", "/srv/h"), ("XDG_CONFIG_HOME", "/x")])).unwrap();
        assert_eq!(p.prefs_file(), PathBuf::from("/x/ccworld/settings.json"));
        let p = Paths::from_env(&env(&[
            ("HOME", "/srv/h"),
            ("XDG_CONFIG_HOME", "/x"),
            ("CCWORLD_CONFIG_DIR", "/c"),
        ]))
        .unwrap();
        assert_eq!(p.prefs_file(), PathBuf::from("/c/settings.json"));
    }

    #[test]
    fn prefs_file_ignores_empty_and_relative_values() {
        for bad in ["", "rel"] {
            let p = Paths::from_env(&env(&[
                ("HOME", "/srv/h"),
                ("XDG_CONFIG_HOME", "/x"),
                ("CCWORLD_CONFIG_DIR", bad),
            ]))
            .unwrap();
            assert_eq!(p.prefs_file(), PathBuf::from("/x/ccworld/settings.json"));
            let p = Paths::from_env(&env(&[("HOME", "/srv/h"), ("XDG_CONFIG_HOME", bad)])).unwrap();
            assert_eq!(
                p.prefs_file(),
                PathBuf::from("/srv/h/.config/ccworld/settings.json")
            );
        }
    }

    #[test]
    fn tmpdir_does_not_matter() {
        let a = Paths::from_env(&env(&[("HOME", "/h")]));
        let b = Paths::from_env(&env(&[("HOME", "/h"), ("TMPDIR", "/t")]));
        assert_eq!(a, b);
    }
}
