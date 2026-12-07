//! Tests for what setup says and returns when parts of the settings were skipped.

use super::*;

#[test]
fn hooks_that_cannot_be_edited_are_not_reported_as_set_up() {
    let f = Fixture::with_settings("{\"hooks\": 5}");
    let (code, out) = f.run(SetupArgs::default(), "y\n");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("\"hooks\" is not an object"), "{out}");
    assert!(out.contains("ccworld is not set up in"), "{out}");
    assert!(!out.contains("already set up"), "{out}");
    assert_eq!(f.text(), "{\"hooks\": 5}");
}

#[test]
fn one_skipped_event_installs_the_rest_and_does_not_claim_success() {
    let f = Fixture::with_settings("{\"hooks\":{\"Stop\":5}}");
    let (code, out) = f.run(SetupArgs::default(), "y\n");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("leave hook Stop alone"), "{out}");
    assert!(out.contains("only partly set up"), "{out}");
    assert!(!out.contains("Done. New"), "{out}");
    assert!(f.text().contains("SessionStart"));
}

#[test]
fn a_skipped_status_line_does_not_make_a_set_up_install_a_failure() {
    let f = Fixture::with_settings("{\"statusLine\":{\"command\":\"x\"}}");
    let first = f.install();
    assert!(first.contains("leave status line alone"), "{first}");
    assert!(first.contains("Done. New"), "{first}");
    let (code, out) = f.run(SetupArgs::default(), "y\n");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("leave status line alone"), "{out}");
    assert!(out.contains("Nothing was changed"), "{out}");
    assert!(!out.contains("not set up"), "{out}");
}

#[test]
fn disabled_hooks_are_named_instead_of_reported_as_set_up() {
    let f = Fixture::new();
    f.install();
    let off = f.text().replacen('{', "{\"disableAllHooks\":true,", 1);
    fs::write(f.file(), off).unwrap();
    let (code, out) = f.run(SetupArgs::default(), "");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("`disableAllHooks` is true"), "{out}");
    assert!(!out.contains("already set up"), "{out}");
}
