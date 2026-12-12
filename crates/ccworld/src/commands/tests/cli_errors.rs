//! Tests for the command-line errors and the environment fixes that `run_args` reaches: the
//! `debug` arguments, an empty `TMPDIR`, and the help text naming every flag.

use super::*;

#[test]
fn debug_names_the_extra_argument_not_the_word_before_it() {
    let w = World::new();
    for (args, extra) in [
        (&["debug", "path", "x"][..], "x"),
        (&["debug", "tail", "5", "6"][..], "6"),
        (&["debug", "path", "x", "y"][..], "x"),
        (&["debug", "tail", "5", "6", "7"][..], "6"),
    ] {
        let done = run(&w, "", args);
        assert_eq!((done.code, done.out.as_str()), (2, ""), "{args:?}");
        let named = format!("unknown argument '{extra}'");
        assert!(done.err.contains(&named), "{args:?}: {}", done.err);
    }
}

#[test]
fn an_empty_tmpdir_counts_as_unset() {
    let empty = BTreeMap::from([("TMPDIR".to_string(), String::new())]);
    assert_eq!(temp_dir(&empty), PathBuf::from("/tmp"));
}

#[test]
fn setup_does_not_call_the_binary_temporary_when_tmpdir_is_empty() {
    let w = World::new();
    w.dir.write(".claude/settings.json", "{}\n");
    let mut env = w.env();
    env.insert("TMPDIR".to_string(), String::new());
    let done = run_with(
        env,
        w.uid,
        &mut "".as_bytes(),
        false,
        &no_terminal,
        &["setup", "--yes"],
    );
    assert_eq!(done.code, 0, "{}", done.err);
    assert!(!done.out.contains("Warning"), "{}", done.out);
}

#[test]
fn usage_names_the_until_and_size_flags() {
    for flag in ["--size", "--until"] {
        assert!(crate::cli::USAGE.contains(flag), "{flag} is missing");
    }
}
