//! Tests for setup when the binary has another name or moves.

use super::*;

#[test]
fn install_then_remove_restores_the_file_when_the_binary_has_another_name() {
    for exe in [
        "/opt/tools/ccw",
        "/opt/tools/ccworld-0.2",
        "/opt/tools/CCWorld",
    ] {
        let original = "{\"keep\": 1}";
        let f = Fixture::with_settings(original);
        assert_eq!(f.run_exe(YES, exe, "").0, 0, "{exe}");
        let (code, out) = f.run_exe(
            SetupArgs {
                remove: true,
                yes: true,
            },
            exe,
            "",
        );
        assert_eq!(code, 0, "{exe}: {out}");
        assert_eq!(f.text(), original, "{exe}: {out}");
    }
}

#[test]
fn a_second_install_under_another_name_does_not_duplicate_the_hooks() {
    let f = Fixture::with_settings("{}");
    assert_eq!(f.run_exe(YES, "/opt/tools/ccw", "").0, 0);
    let first = f.text();
    assert!(first.contains("'/opt/tools/ccw' hook"), "{first}");
    let (_, out) = f.run_exe(YES, "/opt/tools/ccw", "");
    assert!(out.contains("already set up"), "{out}");
    assert_eq!(f.text(), first);
}

#[test]
fn a_moved_binary_installs_again_and_remove_still_restores_the_original() {
    let original = "{\"model\":\"opus\"}";
    let f = Fixture::with_settings(original);
    f.install();
    let (code, out) = f.run_exe(SetupArgs::default(), "/new/place/ccworld", "y\n");
    assert_eq!(code, 0);
    assert!(out.contains("/new/place/ccworld"));
    assert!(f.text().contains("/new/place/ccworld"));
    f.remove();
    assert_eq!(f.text(), original);
}
