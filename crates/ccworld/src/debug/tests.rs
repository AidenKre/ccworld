//! Tests for the pieces of `debug` that need no running log: the level a flag and a variable
//! ask for, the gate, and the off path.

use super::*;
use crate::testutil::TempDir;

#[test]
fn the_flag_and_the_variable_choose_the_level() {
    assert_eq!(level_from(false, None), None);
    assert_eq!(level_from(true, None), Some(Level::Info));
    assert_eq!(level_from(false, Some("1")), Some(Level::Info));
    assert_eq!(level_from(false, Some(" 1 ")), Some(Level::Info));
    assert_eq!(level_from(false, Some("trace")), Some(Level::Trace));
    assert_eq!(level_from(true, Some("trace")), Some(Level::Trace));
    assert_eq!(level_from(true, Some("1")), Some(Level::Info));
    for off in ["", "0", "no", "debug", "TRACE", "2"] {
        assert_eq!(level_from(false, Some(off)), None, "{off:?}");
    }
    assert_eq!(level_from(true, Some("0")), Some(Level::Info));
}

#[test]
fn a_level_is_wanted_when_it_is_no_noisier_than_the_chosen_one() {
    assert!(!allows(0, Level::Error));
    assert!(allows(1, Level::Error));
    assert!(!allows(1, Level::Warn));
    assert!(allows(3, Level::Warn));
    assert!(allows(3, Level::Info));
    assert!(!allows(3, Level::Debug));
    assert!(allows(5, Level::Trace));
}

#[test]
fn levels_are_named_for_the_line_and_ordered_by_noise() {
    let all = [
        Level::Error,
        Level::Warn,
        Level::Info,
        Level::Debug,
        Level::Trace,
    ];
    let names: Vec<&str> = all.iter().map(|l| l.name()).collect();
    assert_eq!(names, ["error", "warn", "info", "debug", "trace"]);
    assert!(all.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn asking_for_no_log_makes_no_file_no_thread_and_no_logger() {
    let _turn = capture::exclusive();
    let dir = TempDir::new("debug-off");
    assert!(start(None).unwrap().is_none());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let built = std::cell::Cell::new(false);
    log(Level::Trace, "a", "e", || {
        built.set(true);
        Vec::new()
    });
    assert!(!built.get(), "fields were built for an event nobody wanted");
}

#[test]
fn a_field_pairs_a_name_with_a_value() {
    assert_eq!(field("n", 7_u64), ("n".to_string(), Value::from(7_u64)));
    assert_eq!(field("s", "x"), ("s".to_string(), Value::from("x")));
}

#[test]
fn the_usual_limits_are_eight_mebibytes_five_files_and_4096_lines() {
    let dir = TempDir::new("debug-limits");
    let s = Settings::new(
        dir.path().to_path_buf(),
        Level::Info,
        7,
        "/work/ada".to_string(),
    );
    assert_eq!((s.max_bytes, s.keep, s.queue), (8 * 1024 * 1024, 5, 4096));
    assert_eq!((s.started_s, s.home.as_str()), (7, "/work/ada"));
}

#[test]
fn text_made_safe_with_the_helpers_never_reaches_the_file() {
    let dir = TempDir::new("debug-private");
    let home = "/work/ada";
    let log = Logger::start(&Settings::new(
        dir.path().to_path_buf(),
        Level::Info,
        7,
        home.to_string(),
    ))
    .unwrap();
    let prompt = "please delete the production database";
    log.log(
        Level::Info,
        "keys",
        "typed",
        vec![
            field("session", redact::short_id("0123456789abcdef-hidden")),
            field("path", redact::tilde("/work/ada/proj/a.jsonl", home)),
            field("text", redact::length_only(prompt)),
            field("careless", "see /work/ada/proj/a.jsonl"),
        ],
    );
    log.shutdown();
    let file = files::list(dir.path()).remove(0);
    let text = std::fs::read_to_string(file).unwrap();
    for private in [home, "production", "database", "hidden"] {
        assert!(!text.contains(private), "{private}: {text}");
    }
    assert!(text.contains(r#""text":"<37 chars>""#), "{text}");
    assert!(
        text.contains(r#""careless":"see ~/proj/a.jsonl""#),
        "{text}"
    );
}

#[test]
fn a_capture_of_its_own_thread_leaves_out_what_others_log_until_it_ends() {
    let theirs = || {
        std::thread::spawn(|| log(Level::Info, "test", "theirs", Vec::new))
            .join()
            .unwrap();
    };
    let own = capture::capture_own(Level::Info, || {
        theirs();
        log(Level::Info, "test", "mine", Vec::new);
    });
    assert_eq!(own.find("test", "mine", "").len(), 1, "{}", own.text());
    assert_eq!(own.find("test", "theirs", "").len(), 0, "{}", own.text());
    let all = capture::capture(Level::Info, theirs);
    assert!(!all.find("test", "theirs", "").is_empty(), "{}", all.text());
}
