//! Tests of the hook that depends on which Claude Code is installed.

use super::*;

#[test]
fn the_interrupt_hook_is_left_out_unless_claude_code_is_known_to_have_it() {
    let cases = [
        (None, "`claude --version` gave no answer"),
        (
            Some("2.1.334 (Claude Code)\n"),
            "`claude --version` says 2.1.334 (Claude Code).",
        ),
    ];
    for (version, said) in cases {
        let mut f = Fixture::new();
        f.version = version;
        let out = f.install();
        assert!(out.contains("The Interrupt hook is left out"), "{out}");
        assert!(out.contains(said), "{out}");
        assert!(!f.text().contains("\"Interrupt\""), "{}", f.text());
        assert!(f.text().contains("\"Stop\""));
    }
    let f = Fixture::new();
    let out = f.install();
    assert!(!out.contains("left out"), "{out}");
    assert!(f.text().contains("\"Interrupt\""));
}

#[test]
fn remove_takes_the_interrupt_hook_out_whatever_claude_code_says_now() {
    let mut f = Fixture::with_settings("{}\n");
    f.install();
    f.version = None;
    f.remove();
    assert_eq!(f.text(), "{}\n");
}

#[test]
fn the_version_is_what_the_program_prints_when_it_succeeds() {
    let dir = TempDir::new("claude-version");
    let good = dir.script("good", "echo \"$1 2.1.335 (Claude Code)\"");
    let printed = claude_version(Some(&good));
    assert_eq!(
        printed.as_deref(),
        Some("--version 2.1.335 (Claude Code)\n")
    );
    let bad = dir.script("bad", "echo '2.1.335 (Claude Code)'; exit 1");
    assert_eq!(claude_version(Some(&bad)), None);
    assert_eq!(claude_version(Some(&dir.path().join("missing"))), None);
    assert_eq!(claude_version(None), None);
}
