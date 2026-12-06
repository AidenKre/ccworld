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
