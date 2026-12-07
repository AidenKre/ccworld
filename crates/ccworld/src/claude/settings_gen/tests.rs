//! Tests for [`generate`]: the exact JSON and arguments, and what is refused.

use super::*;

fn hooks() -> HookCommands {
    HookCommands {
        approval: "approve-cmd".to_string(),
        status: "status-cmd".to_string(),
        send_record: "record-cmd".to_string(),
    }
}

fn safe_profile() -> Profile {
    Profile::new("/srv/keeper")
}

fn launch(profile: &Profile) -> Launch {
    generate(profile, &hooks()).unwrap()
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_string()).collect()
}

const STATUS_AND_RECORD: &str = concat!(
    r#""UserPromptSubmit":[{"hooks":[{"type":"command","command":"status-cmd","timeout":10}]}],"#,
    r#""PostToolUse":[{"matcher":"SendMessage","hooks":"#,
    r#"[{"type":"command","command":"record-cmd","timeout":10}]}]"#,
);

#[test]
fn the_default_profile_gives_exactly_these_settings_and_arguments() {
    let got = launch(&safe_profile());
    let want = [
        r#"{"permissions":{"ask":["SendMessage"]},"autoMemoryEnabled":false,"#,
        r#""hooks":{"PermissionRequest":[{"matcher":"SendMessage","hooks":"#,
        r#"[{"type":"command","command":"approve-cmd","timeout":10}]}],"#,
        STATUS_AND_RECORD,
        "}}",
    ]
    .concat();
    assert_eq!(got.settings, want);
    assert_eq!(
        got.args,
        strings(&[
            "--setting-sources",
            "",
            "--tools",
            "SendMessage,ListAgents",
            "--strict-mcp-config",
            "--permission-mode",
            "default",
            "--name",
            "keeper",
            "--model",
            "sonnet",
        ])
    );
    assert!(!got.safety_off);
}

#[test]
fn safety_off_passes_only_the_name_model_extras_and_two_hooks() {
    let mut profile = safe_profile();
    profile.safety = false;
    // Ignored or let through with safety off, though safety on would refuse each.
    profile.notes = Some(PathBuf::from("relative/*"));
    profile.extra_args = strings(&["--dangerously-skip-permissions", "--tools=Bash"]);
    let got = launch(&profile);
    assert_eq!(
        got.settings,
        [r#"{"hooks":{"#, STATUS_AND_RECORD, "}}"].concat()
    );
    assert_eq!(
        got.args,
        strings(&[
            "--name",
            "keeper",
            "--model",
            "sonnet",
            "--dangerously-skip-permissions",
            "--tools=Bash",
        ])
    );
    assert!(got.safety_off);
}

#[test]
fn restrictions_are_absent_only_when_safety_is_off() {
    let mut profile = safe_profile();
    let flags = [
        "--setting-sources",
        "--tools",
        "--strict-mcp-config",
        "--permission-mode",
    ];
    let keys = ["\"ask\"", "PermissionRequest", "autoMemoryEnabled"];
    for safety in [true, false] {
        profile.safety = safety;
        let got = launch(&profile);
        for flag in flags {
            assert_eq!(got.args.iter().any(|a| a == flag), safety, "{flag}");
        }
        for key in keys {
            assert_eq!(got.settings.contains(key), safety, "{key}");
        }
    }
}

#[test]
fn a_notes_path_with_spaces_gets_a_double_slash_edit_rule_and_the_file_tools() {
    let mut profile = safe_profile();
    profile.notes = Some(PathBuf::from("/srv/my keeper/keeper notes.md"));
    let got = launch(&profile);
    assert!(
        got.settings.starts_with(concat!(
            r#"{"permissions":{"ask":["SendMessage"],"#,
            r#""allow":["Edit(//srv/my keeper/keeper notes.md)"]},"#,
        )),
        "{}",
        got.settings
    );
    assert_eq!(got.args[3], "SendMessage,ListAgents,Read,Edit");
    assert!(!got.settings.contains("Write("));

    // A path already spelled with two slashes gets no third.
    profile.notes = Some(PathBuf::from("//srv/notes.md"));
    let got = launch(&profile);
    assert!(got.settings.contains(r#"["Edit(//srv/notes.md)"]"#));
}

#[test]
fn a_notes_path_that_could_allow_more_than_that_file_is_refused() {
    let bad = [
        "notes.md",
        "/srv/*.md",
        "/srv/note?.md",
        "/srv/[ab.md",
        "/srv/ab].md",
        "/srv/{a.md",
        "/srv/a}.md",
        "/srv/a).md",
        "/srv/(a.md",
        "/srv/a\\b.md",
        "/srv/a\nb.md",
        "/srv/dir/",
        "/srv/notes.md ",
        "/",
        "/srv/dir/..",
        "/srv/repo/.claude/settings.local.json",
        "/srv/repo/.Claude/notes.md",
    ];
    for path in bad {
        let mut profile = safe_profile();
        profile.notes = Some(PathBuf::from(path));
        let got = generate(&profile, &hooks());
        assert_eq!(got, Err(Refused::Notes(PathBuf::from(path))), "{path:?}");
    }
}

#[test]
fn every_flag_that_would_undo_safety_is_refused_in_both_forms() {
    let flags = [
        "--settings",
        "--setting-sources",
        "--tools",
        "--allowedTools",
        "--allowed-tools",
        "--permission-mode",
        "--dangerously-skip-permissions",
        "--allow-dangerously-skip-permissions",
        "--mcp-config",
    ];
    for flag in flags {
        for arg in [flag.to_string(), format!("{flag}=x")] {
            let mut profile = safe_profile();
            profile.extra_args = vec!["--verbose".to_string(), arg.clone()];
            let got = generate(&profile, &hooks());
            assert_eq!(got, Err(Refused::Argument(arg)));
        }
    }
}

#[test]
fn a_flag_given_as_the_name_or_model_is_refused() {
    let flag = "--dangerously-skip-permissions";
    let mut named = safe_profile();
    named.name = flag.to_string();
    let mut modelled = safe_profile();
    modelled.model = flag.to_string();
    for profile in [named, modelled] {
        let got = generate(&profile, &hooks());
        assert_eq!(got, Err(Refused::Argument(flag.to_string())));
    }
}

#[test]
fn harmless_extra_arguments_come_last() {
    let mut profile = safe_profile();
    profile.name = "watch".to_string();
    profile.model = "opus".to_string();
    profile.extra_args = strings(&["--verbose", "--toolset=x"]);
    let got = launch(&profile);
    assert_eq!(
        got.args[7..],
        strings(&[
            "--name",
            "watch",
            "--model",
            "opus",
            "--verbose",
            "--toolset=x"
        ])
    );
}

#[test]
fn the_settings_file_comes_before_every_other_argument() {
    let mut profile = safe_profile();
    profile.extra_args = strings(&["--"]);
    let got = launch(&profile);
    let all = got.command_args(Path::new("/srv/state/keeper settings.json"));
    assert_eq!(all[0], "--settings");
    assert_eq!(all[1], "/srv/state/keeper settings.json");
    let rest: Vec<OsString> = got.args.iter().map(OsString::from).collect();
    assert_eq!(all[2..], rest);
}

#[test]
fn a_refusal_names_what_was_refused() {
    let argument = Refused::Argument("--tools".to_string()).to_string();
    assert!(argument.starts_with("--tools is not allowed"), "{argument}");
    let notes = Refused::Notes(PathBuf::from("rel.md")).to_string();
    assert!(notes.starts_with("rel.md cannot be"), "{notes}");
}
