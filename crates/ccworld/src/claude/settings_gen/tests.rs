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
    generate(profile, &hooks(), None).unwrap()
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
        let got = generate(&profile, &hooks(), None);
        assert_eq!(got, Err(Refused::Notes(PathBuf::from(path))), "{path:?}");
    }
}

fn with_extra(extra: &[&str]) -> Result<Launch, Refused> {
    let mut profile = safe_profile();
    profile.extra_args = strings(extra);
    generate(&profile, &hooks(), None)
}

#[test]
fn every_allowed_flag_passes_with_its_value_in_either_form() {
    for flag in [
        "--effort",
        "--append-system-prompt",
        "--system-prompt",
        "--fallback-model",
        "--debug",
    ] {
        let joined = format!("{flag}=--managed-settings");
        for extra in [&[flag, "some value"][..], &[joined.as_str()][..]] {
            let got = with_extra(extra).unwrap();
            assert_eq!(got.args[11..], strings(extra), "{extra:?}");
        }
    }
    // `--verbose` takes no value, and `--debug` may go without one.
    for extra in [
        &["--verbose", "--debug"][..],
        &["--debug", "--verbose"][..],
        &["--debug", "api", "--effort", "high"][..],
    ] {
        let got = with_extra(extra).unwrap();
        assert_eq!(got.args[11..], strings(extra), "{extra:?}");
    }
}

#[test]
fn every_other_extra_argument_is_refused() {
    let alone = [
        "--managed-settings",
        "--managed-settings={}",
        "--plugin-dir-no-mcp",
        "--settings",
        "--setting-sources=user",
        "--tools=Bash",
        "--allowedTools",
        "--allowed-tools",
        "--permission-mode",
        "--dangerously-skip-permissions",
        "--allow-dangerously-skip-permissions",
        "--mcp-config",
        "--add-dir",
        "--agents",
        "--debug-file=x",
        "--verbose=x",
        "-p",
        "-d",
        "--",
        "-",
        "do this first",
        "",
    ];
    for arg in alone {
        let got = with_extra(&["--verbose", arg]);
        assert_eq!(got, Err(Refused::Argument(arg.to_string())), "{arg:?}");
    }
}

#[test]
fn a_value_is_taken_only_where_a_flag_takes_one() {
    let cases: [(&[&str], &str); 6] = [
        // No value to take.
        (&["--effort"], "--effort"),
        // A flag is never taken as the value of the one before it.
        (&["--effort", "--managed-settings"], "--effort"),
        (&["--debug", "--tools"], "--tools"),
        // One value only, and none for `--verbose`.
        (&["--effort", "high", "more"], "more"),
        (&["--debug=api", "more"], "more"),
        (&["--verbose", "more"], "more"),
    ];
    for (extra, refused) in cases {
        let got = with_extra(extra);
        assert_eq!(
            got,
            Err(Refused::Argument(refused.to_string())),
            "{extra:?}"
        );
    }
}

#[test]
fn a_name_or_model_that_starts_with_a_dash_is_refused() {
    for flag in ["--managed-settings", "-p", "-"] {
        let mut named = safe_profile();
        named.name = flag.to_string();
        let mut modelled = safe_profile();
        modelled.model = flag.to_string();
        for profile in [named, modelled] {
            let got = generate(&profile, &hooks(), None);
            assert_eq!(got, Err(Refused::Argument(flag.to_string())));
        }
    }
}

#[test]
fn a_notes_path_that_is_an_existing_directory_is_refused() {
    // System paths, which are only looked at: a temporary directory can lie under `.claude`,
    // which is refused for its own reason. `/etc` is a link to a directory on macOS.
    let mut profile = safe_profile();
    for path in ["/usr", "/etc"] {
        profile.notes = Some(PathBuf::from(path));
        let want = Err(Refused::Notes(PathBuf::from(path)));
        assert_eq!(generate(&profile, &hooks(), None), want, "{path}");
    }
    profile.notes = Some(PathBuf::from("/etc/hosts"));
    assert!(generate(&profile, &hooks(), None).is_ok());
}

#[test]
fn allowed_extra_arguments_come_last() {
    let mut profile = safe_profile();
    profile.name = "watch".to_string();
    profile.model = "opus".to_string();
    profile.extra_args = strings(&["--verbose", "--effort=low"]);
    let got = launch(&profile);
    assert_eq!(
        got.args[7..],
        strings(&[
            "--name",
            "watch",
            "--model",
            "opus",
            "--verbose",
            "--effort=low"
        ])
    );
}

#[test]
fn the_settings_file_comes_before_every_other_argument() {
    let mut profile = safe_profile();
    profile.safety = false;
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

#[test]
fn the_refused_argument_is_the_one_generate_refuses_and_none_with_safety_off() {
    let allowed = [
        "--effort=high",
        "--append-system-prompt=a",
        "--system-prompt=a",
        "--fallback-model=a",
        "--verbose",
        "--debug",
    ];
    for flag in allowed {
        let mut profile = safe_profile();
        profile.extra_args = strings(&[flag]);
        assert_eq!(refused_argument(&profile), None, "{flag}");
    }
    for other in ["--tools", "--plugin-dir", "do this"] {
        let mut profile = safe_profile();
        profile.extra_args = strings(&["--verbose", other]);
        let other = other.to_string();
        assert_eq!(refused_argument(&profile), Some(&other));
        assert_eq!(
            generate(&profile, &hooks(), None),
            Err(Refused::Argument(other.clone()))
        );
        profile.safety = false;
        assert_eq!(refused_argument(&profile), None);
        assert_eq!(launch(&profile).args.last(), Some(&other));
    }
}

/// The settings of the default profile for a user whose own settings are `user`.
fn given(user: &str) -> Value {
    let user = ccworld_json::parse(user).unwrap();
    let got = generate(&safe_profile(), &hooks(), Some(&user)).unwrap();
    ccworld_json::parse(&got.settings).unwrap()
}

const CARRIED: [&str; 3] = ["statusLine", "voice", "voiceEnabled"];

#[test]
fn only_the_status_line_and_voice_settings_are_taken_from_the_user() {
    let user = concat!(
        r#"{"hooks":{"Stop":[]},"permissions":{"allow":["Bash"],"defaultMode":"bypassPermissions"},"#,
        r#""env":{"A":"b"},"model":"opus","autoMemoryEnabled":true,"disableAllHooks":true,"#,
        r#""statusLine":{"type":"command","command":"line","refreshInterval":1},"#,
        r#""voice":{"enabled":false,"mode":"hold","autoSubmit":true},"voiceEnabled":false}"#,
    );
    let own = launch(&safe_profile()).settings;
    let mut want = ccworld_json::parse(&own).unwrap();
    let mut got = given(user);
    let user = ccworld_json::parse(user).unwrap();
    for key in CARRIED {
        assert_eq!(got.remove(key).as_ref(), user.get(key), "{key}");
        assert_eq!(want.remove(key), None, "{key}");
    }
    assert_eq!(got, want);
}

#[test]
fn a_value_claude_code_might_not_read_is_left_out() {
    let line = |more: &str| format!(r#"{{"type":"command","command":"c"{more}}}"#);
    let kept = [
        ("statusLine", line("")),
        (
            "statusLine",
            line(r#","padding":1.5,"hideVimModeIndicator":true"#),
        ),
        ("voice", "{}".to_string()),
        ("voiceEnabled", "true".to_string()),
    ];
    let left_out = [
        ("statusLine", r#""line""#.to_string()),
        ("statusLine", "null".to_string()),
        ("statusLine", r#"{"command":"c"}"#.to_string()),
        ("statusLine", r#"{"type":"text","command":"c"}"#.to_string()),
        ("statusLine", r#"{"type":"command"}"#.to_string()),
        (
            "statusLine",
            r#"{"type":"command","command":1}"#.to_string(),
        ),
        ("statusLine", line(r#","padding":"1""#)),
        ("statusLine", line(r#","refreshInterval":0.5"#)),
        ("statusLine", line(r#","refreshInterval":"5""#)),
        ("statusLine", line(r#","hideVimModeIndicator":1"#)),
        ("voice", "true".to_string()),
        ("voice", "[]".to_string()),
        ("voice", r#"{"enabled":"yes"}"#.to_string()),
        ("voice", r#"{"autoSubmit":1}"#.to_string()),
        ("voice", r#"{"mode":"shout"}"#.to_string()),
        ("voiceEnabled", r#""true""#.to_string()),
        ("voiceEnabled", "1".to_string()),
    ];
    for (key, value) in kept {
        let got = given(&format!(r#"{{"{key}":{value}}}"#));
        assert_eq!(
            got.get(key),
            Some(&ccworld_json::parse(&value).unwrap()),
            "{value}"
        );
    }
    for (key, value) in left_out {
        let got = given(&format!(r#"{{"{key}":{value}}}"#));
        assert_eq!(got.get(key), None, "{key}: {value}");
        assert!(got.get("permissions").is_some(), "{value}");
    }
}

#[test]
fn safety_off_takes_nothing_from_the_user() {
    let mut profile = safe_profile();
    profile.safety = false;
    let user = ccworld_json::parse(r#"{"voiceEnabled":true}"#).unwrap();
    let got = generate(&profile, &hooks(), Some(&user));
    assert_eq!(got, generate(&profile, &hooks(), None));
}
