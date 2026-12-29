//! Tests for what setup tells someone who has set up nothing yet.

use super::*;

const OFFER: &str = "Add a status line that prints nothing? Claude Code keeps an empty row for it.";

#[test]
fn with_no_status_line_setup_asks_and_a_yes_adds_one_that_remove_takes_out() {
    let original = "{\"model\":\"opus\"}";
    let f = Fixture::with_settings(original);
    let out = f.install();
    assert!(
        out.contains("only a status line is told your plan usage"),
        "{out}"
    );
    assert!(out.contains(OFFER), "{out}");
    assert!(
        out.contains("add status line: '/opt/bin/ccworld' statusline"),
        "{out}"
    );
    assert!(f.text().contains("ccworld' statusline\""), "{}", f.text());
    f.remove();
    assert_eq!(f.text(), original);
}

#[test]
fn the_added_status_line_is_taken_out_of_a_file_edited_since() {
    let f = Fixture::with_settings("{\"model\":\"opus\"}");
    f.install();
    fs::write(f.file(), f.text().replace("\"opus\"", "\"haiku\"")).unwrap();
    let out = f.remove();
    assert!(
        out.contains("remove status line: ccworld had added it"),
        "{out}"
    );
    assert_eq!(f.text(), "{\n  \"model\": \"haiku\"\n}\n");
}

#[test]
fn a_no_to_the_status_line_adds_only_the_hooks_and_is_asked_again_later() {
    let f = Fixture::new();
    let (code, out) = f.run(SetupArgs::default(), "n\ny\n");
    assert_eq!(code, 0, "{out}");
    assert!(f.text().contains("ccworld"));
    assert!(!f.text().contains("statusLine"));
    let (code, out) = f.run(SetupArgs::default(), "y\ny\n");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(OFFER), "{out}");
    assert!(f.text().contains("statusLine"));
}

#[test]
fn yes_adds_no_status_line_and_says_in_one_line_what_is_missing() {
    let f = Fixture::new();
    for _ in 0..2 {
        let (code, out) = f.run(YES, "");
        assert_eq!(code, 0, "{out}");
        let said: Vec<_> = out.lines().filter(|l| l.contains("plan usage")).collect();
        assert_eq!(said.len(), 1, "{out}");
        assert!(
            said[0].contains("run `ccworld setup` without --yes"),
            "{out}"
        );
        assert!(!f.text().contains("statusLine"));
    }
}

#[test]
fn no_status_line_is_offered_where_it_would_not_work() {
    for text in ["{\"disableAllHooks\":true}", "{\"hooks\":{\"Stop\":5}}"] {
        for args in [SetupArgs::default(), YES] {
            let f = Fixture::with_settings(text);
            let (_, out) = f.run(args, "y\ny\n");
            assert!(!out.contains("plan usage"), "{text}: {out}");
            assert!(!f.text().contains("statusLine"), "{text}");
        }
    }
}

#[test]
fn setup_ends_with_what_the_terminal_still_needs() {
    let mut f = Fixture::new();
    f.terminal_step = Some("Make the terminal listen.");
    let first = f.install();
    let done = first.split("Done. New").nth(1).unwrap();
    assert!(
        done.contains("Still to do: Make the terminal listen.\n"),
        "{done}"
    );
    // Running setup again is how someone checks whether it worked.
    let (_, again) = f.run(SetupArgs::default(), "");
    assert!(again.contains("already set up"), "{again}");
    assert!(
        again.contains("Still to do: Make the terminal listen."),
        "{again}"
    );
}

#[test]
fn a_terminal_that_needs_nothing_is_not_mentioned() {
    let f = Fixture::new();
    let out = f.install();
    assert!(!out.contains("Still to do"), "{out}");
    assert!(out.contains("restart running ones"), "{out}");
}
