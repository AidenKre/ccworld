//! A settings file that stops being readable after it was read.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use super::*;
use crate::testutil::TempDir;

const GOOD: &str = r#"{"sea_ice":"5h","keeper":{"model":"opus"}}"#;

fn mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_file_broken_after_a_read_keeps_what_was_read_and_refuses_a_save() {
    let dir = TempDir::new("prefs-broken");
    let path = dir.write("s.json", GOOD);
    let mut f = PrefsFile::load(path.clone());
    let good = f.prefs();
    fs::write(&path, "{").unwrap();
    assert!(f.reload_if_changed());
    assert!(f.has_read());
    assert_eq!(f.prefs(), good);
    assert_eq!(f.keeper(&Prefs::default().keeper).model, "opus");
    let mut chosen = good.clone();
    chosen.sea_ice = SeaIce::SevenDay;
    let uid = fs::metadata(dir.path()).unwrap().uid();
    assert!(f.set(&chosen, uid).is_err());
    assert_eq!(read_capped(&path, MAX_FILE).unwrap().as_deref(), Some("{"));
    // Looked at again and still broken is no change.
    assert!(!f.reload_if_changed());
}

#[test]
fn permissions_given_back_end_the_problem_though_the_file_was_not_written() {
    let dir = TempDir::new("prefs-mode");
    let path = dir.write("s.json", GOOD);
    mode(&path, 0o000);
    let mut f = PrefsFile::load(path.clone());
    assert!(f.problem().is_some());
    assert!(!f.has_read());
    mode(&path, 0o600);
    assert!(f.reload_if_changed());
    assert_eq!(f.problem(), None);
    assert_eq!(f.prefs().sea_ice, SeaIce::FiveHour);
}
