//! Tests for the `keeper` object of the settings file. The names start with `settings_` so
//! that `cargo test -p ccworld settings` runs them.

use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use ccworld_json::parse;

use crate::claude::settings_gen::Profile;
use crate::prefs::{Prefs, PrefsFile};
use crate::testutil::TempDir;

/// A built-in profile unlike [`Profile::new`] in every field a file can give.
fn builtin() -> Profile {
    Profile {
        directory: PathBuf::from("/srv/builtin"),
        model: "built-model".to_string(),
        name: "built-name".to_string(),
        extra_args: vec!["--verbose".to_string()],
        safety: true,
        notes: Some(PathBuf::from("/srv/builtin/notes.md")),
        session_file: None,
        command: None,
    }
}

fn uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

/// The file's text on one line, so that keys and their order can be compared exactly.
fn compact(path: &std::path::Path) -> String {
    parse(&fs::read_to_string(path).unwrap())
        .unwrap()
        .to_compact()
}

#[test]
fn settings_without_a_keeper_key_give_the_built_in_profile() {
    let dir = TempDir::new("keeper-prefs");
    let missing = dir.path().join("none.json");
    let without = dir.write("without.json", r#"{"sea_ice":"7d"}"#);
    let damaged = dir.write("damaged.json", "oops");
    for path in [missing, without, damaged] {
        let file = PrefsFile::load(path);
        assert_eq!(file.keeper(&builtin()), builtin());
        assert_eq!(file.prefs().keeper, Prefs::default().keeper);
    }
    assert_eq!(Prefs::default().keeper, Profile::new(""));
    assert!(Prefs::default().keeper.safety);
}

#[test]
fn settings_give_every_keeper_field_and_drop_the_built_in_notes() {
    let dir = TempDir::new("keeper-prefs");
    let path = dir.write(
        "s.json",
        r#"{"keeper":{"dir":"/srv/mine","model":"opus","name":"mine",
            "args":["--effort","high"],"safety":false}}"#,
    );
    let want = Profile {
        directory: PathBuf::from("/srv/mine"),
        model: "opus".to_string(),
        name: "mine".to_string(),
        extra_args: vec!["--effort".to_string(), "high".to_string()],
        safety: false,
        notes: None,
        session_file: None,
        command: None,
    };
    let file = PrefsFile::load(path);
    assert_eq!(file.keeper(&builtin()), want);
    assert_eq!(file.prefs().keeper, want);
}

#[test]
fn settings_lay_only_the_fields_present_over_the_built_in_profile() {
    let dir = TempDir::new("keeper-prefs");
    let path = dir.write("s.json", r#"{"keeper":{"model":"opus","args":[]}}"#);
    let want = Profile {
        model: "opus".to_string(),
        extra_args: Vec::new(),
        ..builtin()
    };
    assert_eq!(PrefsFile::load(path).keeper(&builtin()), want);
}

#[test]
fn settings_round_trip_each_keeper_field_keeping_every_other_key_and_its_order() {
    const FILE: &str = r#"{"zz":1,"keeper":{"x":[1],"dir":"/srv/a","model":"m","name":"n","args":["--verbose"],"safety":true,"y":{"k":2}},"sea_ice":"7d","aa":null}"#;
    type Change = fn(&mut Profile);
    let changes: [(Change, &str, &str); 5] = [
        (
            |p| p.directory = PathBuf::from("/srv/b"),
            r#""dir":"/srv/a""#,
            r#""dir":"/srv/b""#,
        ),
        (
            |p| p.model = "opus".to_string(),
            r#""model":"m""#,
            r#""model":"opus""#,
        ),
        (
            |p| p.name = "other".to_string(),
            r#""name":"n""#,
            r#""name":"other""#,
        ),
        (
            |p| p.extra_args = vec!["--debug".to_string(), "api".to_string()],
            r#""args":["--verbose"]"#,
            r#""args":["--debug","api"]"#,
        ),
        (
            |p| p.safety = false,
            r#""safety":true"#,
            r#""safety":false"#,
        ),
    ];
    let dir = TempDir::new("keeper-prefs");
    for (change, old, new) in changes {
        let path = dir.write("s.json", FILE);
        let mut file = PrefsFile::load(path.clone());
        let mut prefs = file.prefs();
        change(&mut prefs.keeper);
        file.set(&prefs, uid(&dir)).unwrap();
        assert_eq!(compact(&path), FILE.replace(old, new));
        assert_eq!(PrefsFile::load(path).prefs(), prefs);
    }
}

#[test]
fn settings_without_a_keeper_object_get_only_the_changed_field() {
    let dir = TempDir::new("keeper-prefs");
    // A `keeper` that is no object is replaced only once one of its fields changes.
    for (body, want) in [
        (r#"{"a":1}"#, r#"{"a":1,"keeper":{"safety":false}}"#),
        (
            r#"{"keeper":"yes","a":1}"#,
            r#"{"keeper":{"safety":false},"a":1}"#,
        ),
    ] {
        let path = dir.write("s.json", body);
        let mut file = PrefsFile::load(path.clone());
        let mut prefs = file.prefs();
        prefs.keeper.safety = false;
        file.set(&prefs, uid(&dir)).unwrap();
        assert_eq!(compact(&path), want);
    }
}

#[test]
fn settings_with_bad_keeper_types_read_as_defaults_and_are_not_rewritten() {
    let dir = TempDir::new("keeper-prefs");
    for keeper in [
        r#"{"dir":5,"model":false,"name":["x"],"args":"--verbose","safety":"no"}"#,
        r#"{"dir":"relative/dir","model":"","name":"","args":["--effort",1],"safety":0}"#,
        r#""yes""#,
        "null",
    ] {
        let body = format!(r#"{{"keeper":{keeper}}}"#);
        let path = dir.write("s.json", &body);
        let mut file = PrefsFile::load(path.clone());
        assert_eq!(file.keeper(&builtin()), builtin(), "{body}");
        assert_eq!(file.prefs(), Prefs::default(), "{body}");
        file.set(&file.prefs(), uid(&dir)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        let other = Prefs {
            notifications: false,
            ..Prefs::default()
        };
        file.set(&other, uid(&dir)).unwrap();
        let want = format!(r#"{{"keeper":{keeper},"notifications":false}}"#);
        assert_eq!(compact(&path), want);
    }
}

#[test]
fn settings_going_back_to_the_built_in_directory_remove_dir() {
    let dir = TempDir::new("keeper-prefs");
    let path = dir.write("s.json", r#"{"keeper":{"dir":"/srv/a","model":"m"}}"#);
    let mut file = PrefsFile::load(path.clone());
    let mut prefs = file.prefs();
    prefs.keeper.directory = PathBuf::new();
    file.set(&prefs, uid(&dir)).unwrap();
    assert_eq!(compact(&path), r#"{"keeper":{"model":"m"}}"#);
}

#[test]
fn settings_refuse_a_keeper_directory_that_json_cannot_name() {
    let dir = TempDir::new("keeper-prefs");
    let path = dir.write("s.json", "{}");
    let mut file = PrefsFile::load(path.clone());
    let mut prefs = file.prefs();
    prefs.keeper.directory = PathBuf::from(OsStr::from_bytes(b"/srv/\xff"));
    let error = file.set(&prefs, uid(&dir)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
    assert_eq!(fs::read_to_string(&path).unwrap(), "{}");
}

#[test]
fn settings_save_leaves_a_keeper_hand_edit_the_caller_has_not_seen() {
    let dir = TempDir::new("keeper-prefs");
    let path = dir.write("s.json", r#"{"keeper":{"safety":false}}"#);
    let mut file = PrefsFile::load(path.clone());
    let mut prefs = file.prefs();
    fs::write(&path, r#"{"keeper":{"safety":true,"model":"opus"}}"#).unwrap();
    prefs.notifications = false;
    file.set(&prefs, uid(&dir)).unwrap();
    assert_eq!(
        compact(&path),
        r#"{"keeper":{"safety":true,"model":"opus"},"notifications":false}"#
    );
}

#[test]
fn default_profile_stays_under_the_file_and_only_changed_fields_are_saved() {
    let dir = TempDir::new("keeper-builtin");
    let damaged = dir.write("damaged.json", "oops");
    assert_eq!(
        PrefsFile::load(damaged)
            .with_builtin(builtin())
            .prefs()
            .keeper,
        builtin()
    );
    let path = dir.write("s.json", r#"{"keeper":{"model":"opus"}}"#);
    let mut file = PrefsFile::load(path.clone()).with_builtin(builtin());
    let mut prefs = file.prefs();
    assert_eq!(prefs.keeper, file.keeper(&builtin()));
    let opus = Profile {
        model: "opus".to_string(),
        ..builtin()
    };
    assert_eq!(prefs.keeper, opus);
    prefs.keeper.safety = false;
    file.set(&prefs, uid(&dir)).unwrap();
    assert_eq!(
        compact(&path),
        r#"{"keeper":{"model":"opus","safety":false}}"#
    );
    assert_eq!(file.prefs(), prefs);
}

#[test]
fn default_profile_keeps_its_notes_when_the_settings_name_its_own_directory() {
    let dir = TempDir::new("keeper-same-dir");
    for named in ["/srv/builtin", "/srv/builtin/"] {
        let path = dir.write("s.json", &format!(r#"{{"keeper":{{"dir":"{named}"}}}}"#));
        let file = PrefsFile::load(path).with_builtin(builtin());
        assert_eq!(file.keeper(&builtin()), builtin(), "{named}");
        assert_eq!(file.prefs().keeper, builtin(), "{named}");
    }
}

#[test]
fn settings_name_a_keeper_session_file_only_by_an_absolute_path() {
    let dir = TempDir::new("keeper-session-file");
    let given = |json: &str| {
        let path = dir.write("s.json", json);
        PrefsFile::load(path).keeper(&builtin()).session_file
    };
    let mine = Some(PathBuf::from("/srv/mine/keeper-id"));
    assert_eq!(
        given(r#"{"keeper":{"session_file":"/srv/mine/keeper-id"}}"#),
        mine
    );
    assert_eq!(given(r#"{"keeper":{}}"#), None);
    for bad in [
        r#""""#,
        r#""keeper-id""#,
        r#""~/keeper-id""#,
        "7",
        "null",
        "[]",
    ] {
        let json = format!(r#"{{"keeper":{{"session_file":{bad}}}}}"#);
        assert_eq!(given(&json), None, "{bad}");
    }
}

#[test]
fn settings_keep_the_session_file_untouched_when_other_fields_are_saved() {
    let dir = TempDir::new("keeper-session-file");
    let json = r#"{"keeper":{"session_file":"/srv/mine/id","model":"opus"}}"#;
    let path = dir.write("s.json", json);
    let mut file = PrefsFile::load(path.clone()).with_builtin(builtin());
    let mut prefs = file.prefs();
    assert_eq!(
        prefs.keeper.session_file,
        Some(PathBuf::from("/srv/mine/id"))
    );
    prefs.keeper.safety = false;
    file.set(&prefs, uid(&dir)).unwrap();
    assert_eq!(
        compact(&path),
        r#"{"keeper":{"session_file":"/srv/mine/id","model":"opus","safety":false}}"#
    );
}

#[test]
fn settings_name_a_keeper_command_only_as_a_list_of_strings_with_a_program() {
    let dir = TempDir::new("keeper-command");
    let given = |json: &str| {
        let path = dir.write("s.json", json);
        PrefsFile::load(path).keeper(&builtin()).command
    };
    let want = Some(Ok(vec![
        "/srv/start".to_string(),
        "-x".to_string(),
        String::new(),
    ]));
    assert_eq!(
        given(r#"{"keeper":{"command":["/srv/start","-x",""]}}"#),
        want
    );
    assert_eq!(given(r#"{"keeper":{}}"#), None);
    let list = "it is not a list of strings";
    let element = "an element is not a string without a NUL";
    let program = "the program, the first, is empty";
    // A command that cannot be used stays a command, with the reason, so the key can refuse.
    for (bad, why) in [
        (r#""/srv/start -x""#, list),
        ("{}", list),
        ("null", list),
        ("7", list),
        ("[]", "the list is empty"),
        (r#"[""]"#, program),
        (r#"["", "x"]"#, program),
        (r#"["/srv/start", 1]"#, element),
        (r#"["/srv/start", null]"#, element),
        (r#"["/srv/start\u0000x"]"#, element),
    ] {
        let json = format!(r#"{{"keeper":{{"command":{bad}}}}}"#);
        assert_eq!(given(&json), Some(Err(why.to_string())), "{bad}");
    }
}

#[test]
fn settings_keep_the_command_untouched_when_other_fields_are_saved() {
    let dir = TempDir::new("keeper-command");
    let path = dir.write("s.json", r#"{"keeper":{"command":["/srv/start","a"]}}"#);
    let mut file = PrefsFile::load(path.clone()).with_builtin(builtin());
    let mut prefs = file.prefs();
    prefs.keeper.safety = false;
    file.set(&prefs, uid(&dir)).unwrap();
    assert_eq!(
        compact(&path),
        r#"{"keeper":{"command":["/srv/start","a"],"safety":false}}"#
    );
}
