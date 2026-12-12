mod clock;
mod ice_start;
use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt, symlink};
use std::time::Duration;

fn uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn seven_day() -> Prefs {
    Prefs {
        sea_ice: SeaIce::SevenDay,
        ..Prefs::default()
    }
}

#[test]
fn missing_file_is_defaults_and_creates_nothing() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("cfg/settings.json");
    let f = PrefsFile::load(path.clone());
    assert_eq!(f.prefs(), Prefs::default());
    assert_eq!(f.problem(), None);
    assert_eq!(f.path(), path);
    assert!(!dir.path().join("cfg").exists());
}

#[test]
fn defaults_are_auto_and_notifications_on() {
    assert_eq!(Prefs::default().sea_ice, SeaIce::Auto);
    assert!(Prefs::default().notifications);
}

#[test]
fn every_value_is_read() {
    let dir = TempDir::new("prefs");
    for (text, want) in [
        ("auto", SeaIce::Auto),
        ("5h", SeaIce::FiveHour),
        ("7d", SeaIce::SevenDay),
    ] {
        let path = dir.write(
            "s.json",
            &format!("{{\"sea_ice\":\"{text}\",\"notifications\":false}}"),
        );
        let p = PrefsFile::load(path).prefs();
        assert_eq!(p.sea_ice, want);
        assert!(!p.notifications);
    }
}

#[test]
fn set_keeps_order_and_unknown_keys() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"zz":1,"sea_ice":"auto","aa":[2]}"#);
    let mut f = PrefsFile::load(path.clone());
    f.set(&seven_day(), uid(&dir)).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let root = parse(&text).unwrap();
    let keys: Vec<&str> = root
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(keys, ["zz", "sea_ice", "aa"]);
    assert_eq!(root.get("sea_ice").and_then(Value::as_str), Some("7d"));
    assert_eq!(root.get("zz").and_then(Value::as_u64), Some(1));
    assert_eq!(root.get("aa").unwrap().to_compact(), "[2]");
    assert_eq!(f.prefs(), seven_day());
    assert_eq!(PrefsFile::load(path).prefs(), seven_day());
}

#[test]
fn set_appends_a_new_key_and_writes_notifications() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"x":true}"#);
    let mut f = PrefsFile::load(path.clone());
    let p = Prefs {
        notifications: false,
        ..Prefs::default()
    };
    f.set(&p, uid(&dir)).unwrap();
    let root = parse(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        root.get("notifications").and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(root.get("sea_ice"), None, "an unchanged key is not written");
    assert_eq!(root.as_object().unwrap()[0].0, "x");
}

#[test]
fn setting_the_same_value_writes_nothing() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"sea_ice":"7d"}"#);
    let old = fs::File::options().write(true).open(&path).unwrap();
    let stale = SystemTime::now() - Duration::from_secs(3600);
    old.set_modified(stale).unwrap();
    let mut f = PrefsFile::load(path.clone());
    f.set(&seven_day(), uid(&dir)).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), stale);
    assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"sea_ice":"7d"}"#);
}

#[test]
fn defaults_on_a_missing_file_write_nothing() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("cfg/settings.json");
    let mut f = PrefsFile::load(path);
    f.set(&Prefs::default(), uid(&dir)).unwrap();
    assert!(!dir.path().join("cfg").exists());
}

#[test]
fn bad_values_are_defaults_and_survive_an_unrelated_set() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"sea_ice":"6h","notifications":"yes"}"#);
    let mut f = PrefsFile::load(path.clone());
    assert_eq!(f.prefs(), Prefs::default());
    assert_eq!(f.problem(), None);
    // Both keys are unchanged from what the file reads as, so nothing is touched.
    f.set(&Prefs::default(), uid(&dir)).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        r#"{"sea_ice":"6h","notifications":"yes"}"#
    );
    let p = Prefs {
        notifications: false,
        ..Prefs::default()
    };
    f.set(&p, uid(&dir)).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""sea_ice": "6h""#), "{text}");
    assert!(text.contains(r#""notifications": false"#), "{text}");
}

#[test]
fn a_file_that_is_not_json_refuses_writes() {
    let dir = TempDir::new("prefs");
    for body in ["not json", "[1]", "{\"a\":"] {
        let path = dir.write("s.json", body);
        let mut f = PrefsFile::load(path.clone());
        assert_eq!(f.prefs(), Prefs::default());
        assert_eq!(f.problem(), Some("settings file is not valid JSON"));
        assert!(f.set(&seven_day(), uid(&dir)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
    }
}

#[test]
fn a_file_that_is_not_utf8_is_not_valid_json() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("s.json");
    fs::write(&path, [0xff, 0xfe, b'{', b'}']).unwrap();
    assert_eq!(
        PrefsFile::load(path).problem(),
        Some("settings file is not valid JSON")
    );
}

#[test]
fn a_file_over_64_kib_is_too_large_and_exactly_64_kib_is_read() {
    let dir = TempDir::new("prefs");
    let head = r#"{"sea_ice":"7d","pad":""#;
    let max = usize::try_from(MAX_FILE).unwrap();
    let pad = |total: usize| format!("{head}{}\"}}", "x".repeat(total - head.len() - 2));
    let exact = pad(max);
    assert_eq!(exact.len(), max);
    let f = PrefsFile::load(dir.write("a.json", &exact));
    assert_eq!(f.problem(), None);
    assert_eq!(f.prefs().sea_ice, SeaIce::SevenDay);

    let big = pad(max + 1);
    let path = dir.write("b.json", &big);
    let mut f = PrefsFile::load(path.clone());
    assert_eq!(f.problem(), Some("settings file too large"));
    assert_eq!(f.prefs(), Prefs::default());
    assert!(f.set(&seven_day(), uid(&dir)).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), big);
}

#[test]
fn a_directory_at_the_path_is_unreadable() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("s.json");
    fs::create_dir(&path).unwrap();
    let mut f = PrefsFile::load(path.clone());
    assert_eq!(
        f.problem(),
        Some("settings file unreadable: is a directory")
    );
    assert_eq!(f.prefs(), Prefs::default());
    assert!(f.set(&seven_day(), uid(&dir)).is_err());
    assert!(path.is_dir());
}

#[test]
fn a_link_loop_is_unreadable_with_no_path_in_the_words() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("loop.json");
    symlink(&path, &path).unwrap();
    let f = PrefsFile::load(path);
    let problem = f.problem().unwrap();
    assert!(
        problem.starts_with("settings file unreadable: "),
        "{problem}"
    );
    assert!(!problem.contains(dir.path().to_str().unwrap()));
}

#[test]
fn a_fifo_is_unreadable() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let f = PrefsFile::load(path);
    assert_eq!(
        f.problem(),
        Some("settings file unreadable: invalid input parameter")
    );
}

#[test]
fn a_symlink_is_written_at_its_target() {
    let dir = TempDir::new("prefs");
    let target = dir.write("elsewhere/real.json", r#"{"k":1}"#);
    let link = dir.path().join("settings.json");
    symlink(&target, &link).unwrap();
    let mut f = PrefsFile::load(link.clone());
    f.set(&seven_day(), uid(&dir)).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(fs::read_to_string(&target).unwrap().contains("7d"));
    assert_eq!(PrefsFile::load(link).prefs(), seven_day());
}

#[test]
fn a_dangling_symlink_is_written_at_its_target() {
    let dir = TempDir::new("prefs");
    let link = dir.path().join("settings.json");
    symlink("real.json", &link).unwrap();
    let mut f = PrefsFile::load(link.clone());
    assert_eq!(f.problem(), None);
    f.set(&seven_day(), uid(&dir)).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::read_to_string(dir.path().join("real.json"))
            .unwrap()
            .contains("7d")
    );
}

#[test]
fn a_chain_of_dangling_symlinks_keeps_every_link_and_writes_the_last_target() {
    let dir = TempDir::new("prefs");
    let link = dir.path().join("settings.json");
    let middle = dir.path().join("middle.json");
    symlink("middle.json", &link).unwrap();
    symlink("real.json", &middle).unwrap();
    let mut f = PrefsFile::load(link.clone());
    f.set(&seven_day(), uid(&dir)).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::symlink_metadata(&middle)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::read_to_string(dir.path().join("real.json"))
            .unwrap()
            .contains("7d")
    );
}

fn dangling_chain(dir: &TempDir, count: usize) {
    for i in 0..count {
        let next = if i + 1 == count {
            "real.json".into()
        } else {
            format!("link{}.json", i + 1)
        };
        symlink(next, dir.path().join(format!("link{i}.json"))).unwrap();
    }
}

#[test]
fn a_chain_within_the_hop_bound_resolves_to_the_missing_target() {
    let dir = TempDir::new("prefs");
    dangling_chain(&dir, 3);
    let target = link_target_within(&dir.path().join("link0.json"), 3).unwrap();
    let real = fs::canonicalize(dir.path()).unwrap().join("real.json");
    assert_eq!(target, real);
}

#[test]
fn a_chain_one_link_past_the_hop_bound_is_refused_and_untouched() {
    let dir = TempDir::new("prefs");
    dangling_chain(&dir, 4);
    assert!(link_target_within(&dir.path().join("link0.json"), 3).is_err());
    for i in 0..4 {
        let link = fs::symlink_metadata(dir.path().join(format!("link{i}.json")));
        assert!(link.is_ok_and(|m| m.file_type().is_symlink()));
    }
    assert!(!dir.path().join("real.json").exists());
}

#[test]
fn a_file_in_a_symlinked_config_directory_is_written_in_the_real_directory() {
    let dir = TempDir::new("prefs");
    let real = dir.path().join("real");
    fs::DirBuilder::new().mode(0o700).create(&real).unwrap();
    let config = dir.path().join("config");
    symlink(&real, &config).unwrap();
    let mut f = PrefsFile::load(config.join("settings.json"));
    f.set(&seven_day(), uid(&dir)).unwrap();
    assert!(
        fs::symlink_metadata(&config)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::read_to_string(real.join("settings.json"))
            .unwrap()
            .contains("7d")
    );
}

#[test]
fn a_symlink_into_a_missing_directory_is_an_error() {
    let dir = TempDir::new("prefs");
    let link = dir.path().join("settings.json");
    symlink("nodir/real.json", &link).unwrap();
    let mut f = PrefsFile::load(link.clone());
    assert!(f.set(&seven_day(), uid(&dir)).is_err());
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn the_first_write_makes_a_private_directory_and_file() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("cfg/ccworld/settings.json");
    let mut f = PrefsFile::load(path.clone());
    f.set(&seven_day(), uid(&dir)).unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
    assert_eq!(PrefsFile::load(path).prefs(), seven_day());
}

#[test]
fn set_refuses_a_directory_other_users_can_read() {
    let dir = TempDir::new("prefs");
    let cfg = dir.path().join("cfg");
    fs::create_dir(&cfg).unwrap();
    fs::set_permissions(&cfg, fs::Permissions::from_mode(0o755)).unwrap();
    let path = cfg.join("settings.json");
    let mut f = PrefsFile::load(path.clone());
    let err = f.set(&seven_day(), uid(&dir)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    assert!(!path.exists());
}

#[test]
fn reload_sees_another_writer_only_when_the_file_changed() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"sea_ice":"5h"}"#);
    let mut f = PrefsFile::load(path.clone());
    assert!(!f.reload_if_changed());
    assert_eq!(f.prefs().sea_ice, SeaIce::FiveHour);
    // Same size, so only the modification time can tell.
    fs::write(&path, r#"{"sea_ice":"7d"}"#).unwrap();
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    assert!(f.reload_if_changed());
    assert_eq!(f.prefs().sea_ice, SeaIce::SevenDay);
    assert!(!f.reload_if_changed());
}

#[test]
fn reload_sees_a_size_change_and_a_file_appearing_and_going() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("s.json");
    let mut f = PrefsFile::load(path.clone());
    assert!(!f.reload_if_changed());
    fs::write(&path, r#"{"notifications":false}"#).unwrap();
    assert!(f.reload_if_changed());
    assert!(!f.prefs().notifications);
    fs::remove_file(&path).unwrap();
    assert!(f.reload_if_changed());
    assert_eq!(f.prefs(), Prefs::default());
}

#[test]
fn reload_clears_a_problem_once_the_file_is_fixed() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", "oops");
    let mut f = PrefsFile::load(path.clone());
    assert!(f.problem().is_some());
    fs::write(&path, r#"{"sea_ice":"5h"}"#).unwrap();
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    assert!(f.reload_if_changed());
    assert_eq!(f.problem(), None);
    assert_eq!(f.prefs().sea_ice, SeaIce::FiveHour);
}

#[test]
fn our_own_write_is_not_seen_as_a_change() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", "{}");
    let mut f = PrefsFile::load(path);
    f.set(&seven_day(), uid(&dir)).unwrap();
    assert!(!f.reload_if_changed());
}

#[test]
fn set_keeps_a_hand_edit_made_since_the_last_load() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", r#"{"sea_ice":"auto"}"#);
    let mut f = PrefsFile::load(path.clone());
    fs::write(&path, r#"{"sea_ice":"auto","note":"mine"}"#).unwrap();
    f.set(&seven_day(), uid(&dir)).unwrap();
    let root = parse(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(root.get("note").and_then(Value::as_str), Some("mine"));
    assert_eq!(root.get("sea_ice").and_then(Value::as_str), Some("7d"));
}

#[test]
fn set_refuses_a_file_damaged_since_the_last_load() {
    let dir = TempDir::new("prefs");
    let path = dir.write("s.json", "{}");
    let mut f = PrefsFile::load(path.clone());
    fs::write(&path, "broken by hand").unwrap();
    assert!(f.set(&seven_day(), uid(&dir)).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "broken by hand");
    assert_eq!(f.problem(), Some("settings file is not valid JSON"));
}

#[test]
fn the_cap_is_64_kib() {
    assert_eq!(MAX_FILE, 65536);
}

#[test]
fn a_path_under_a_regular_file_is_not_a_missing_file() {
    let dir = TempDir::new("prefs");
    dir.write("plain", "x");
    let mut f = PrefsFile::load(dir.path().join("plain/settings.json"));
    assert!(f.problem().is_some());
    assert!(f.set(&seven_day(), uid(&dir)).is_err());
}

#[test]
fn a_non_text_file_of_exactly_64_kib_is_not_too_large() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("s.json");
    fs::write(&path, vec![0xff; usize::try_from(MAX_FILE).unwrap()]).unwrap();
    assert_eq!(
        PrefsFile::load(path).problem(),
        Some("settings file is not valid JSON")
    );
}

#[test]
fn link_target_gives_up_on_a_link_loop() {
    let dir = TempDir::new("prefs");
    let path = dir.path().join("loop.json");
    symlink(&path, &path).unwrap();
    assert!(link_target(&path).is_err());
}
