//! Runs the built binary's `usage --json` over a hand-written, empty or seeded home directory,
//! with no terminal.

use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::process::{Output, Stdio};

#[cfg(test)]
#[path = "support/env.rs"]
mod env;
#[cfg(test)]
#[path = "support/scratch.rs"]
mod scratch;

use env::hermetic;
use scratch::Scratch;

/// Makes `dir` and its missing parents with mode 0700 whatever the umask, as the state
/// directory's ancestor check needs.
fn private_dirs(dir: &Path) -> std::io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// A scratch home directory, removed on drop.
struct Home(Scratch);

impl Home {
    fn new(tag: &str) -> std::io::Result<Home> {
        Ok(Home(Scratch::new(tag)?))
    }

    fn dir(&self) -> &Path {
        self.0.path()
    }

    /// `ccworld usage --json`, with only HOME, PATH and the coverage variables set.
    fn usage(&self) -> std::io::Result<Output> {
        let mut cmd = hermetic(env!("CARGO_BIN_EXE_ccworld"));
        cmd.args(["usage", "--json"])
            .env("HOME", self.dir())
            .stdin(Stdio::null());
        cmd.output()
    }
}

#[test]
fn usage_of_an_empty_home_is_an_empty_object_and_leaves_the_home_empty() {
    let home = Home::new("empty").unwrap();
    let out = home.usage().unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    assert_eq!(out.stdout, b"{}\n");
    assert_eq!(out.stderr, b"");
    assert_eq!(fs::read_dir(home.dir()).unwrap().count(), 0);
}

#[test]
fn usage_of_a_saved_snapshot_parses_back() {
    let home = Home::new("saved").unwrap();
    let state = home.dir().join(".local/state/ccworld");
    private_dirs(&state.join("statusline")).unwrap();
    let saved = r#"{"v":1,"ts":1,"session":"fixture","five_hour":{"pct":40,"resets_at":99}}"#;
    fs::write(state.join("statusline/fixture.json"), saved).unwrap();
    let out = home.usage().unwrap();
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.ends_with("}\n") && text.lines().count() == 1, "{text}");
    let value = ccworld_json::parse(&text).unwrap();
    let five = value.get("five_hour").unwrap();
    assert_eq!(five.get("used_percentage").unwrap().as_u64(), Some(40));
    assert_eq!(five.get("resets_at").unwrap().as_u64(), Some(99));
    assert!(value.get("age_ms").unwrap().as_u64().unwrap() > 1_000_000_000_000);
    assert!(value.get("seven_day").is_none());
}
