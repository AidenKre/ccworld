//! The built-in keeper's usage skill: that it comes with the other files, fits in the limit, and
//! changes nothing about what the keeper may do.

use super::*;
use crate::claude::compact::parse_settings;

/// The value after `flag` in the arguments of a launch.
fn after(program: &TabProgram, flag: &str) -> String {
    let at = program.args.iter().position(|a| a == flag).unwrap();
    program.args[at + 1].to_str().unwrap().to_string()
}

#[test]
fn a_launch_with_the_usage_skill_has_the_same_tools_and_rules_as_before() {
    let outside = Outside::new("rules");
    let (w, profile) = built_in(&outside);
    let program = w.open(&profile).1.unwrap();
    assert_eq!(
        after(&program, "--tools"),
        "SendMessage,ListAgents,Read,Edit"
    );
    assert_eq!(after(&program, "--permission-mode"), "default");
    assert_eq!(after(&program, "--setting-sources"), "");
    // Every argument but the three that vary: a flag added for the skill would show here.
    let masked = |arg: &OsString| match arg.to_str().unwrap() {
        a if a.starts_with("--append-system-prompt=") => "<text>".to_string(),
        a if a.len() == 36 && a.matches('-').count() == 4 => "<session>".to_string(),
        a if a.ends_with("keeper-settings.json") => "<settings>".to_string(),
        a => a.to_string(),
    };
    let args: Vec<String> = program.args.iter().map(masked).collect();
    let want = "--settings <settings> --session-id <session> --setting-sources  --tools \
                SendMessage,ListAgents,Read,Edit --strict-mcp-config --permission-mode default \
                --name keeper --model sonnet <text>";
    assert_eq!(args.join(" "), want);
    let settings = read_capped(&w.settings(), MAX_TEXT).unwrap().unwrap();
    let rules = parse_settings(&settings).unwrap();
    let notes = profile.directory.join("notes.md");
    // Written out in full: a rule added for the skill would change this string.
    let want = format!(
        r#"{{"ask":["SendMessage"],"allow":["Edit(/{})"]}}"#,
        notes.display()
    );
    assert_eq!(rules.get("permissions").unwrap().to_compact(), want);
}

#[test]
fn the_summary_lies_where_the_keeper_reads_files_without_a_rule_of_its_own() {
    let outside = Outside::new("reads");
    let (w, profile) = built_in(&outside);
    let program = w.open(&profile).1.unwrap();
    let tools = after(&program, "--tools");
    assert!(tools.split(',').any(|tool| tool == "Read"), "{tools}");
    let settings = read_capped(&w.settings(), MAX_TEXT).unwrap().unwrap();
    let permissions = parse_settings(&settings).unwrap();
    let permissions = permissions.get("permissions").unwrap().to_compact();
    // The only rules are the ask for sends and the allow for the notes: nothing denies or asks
    // about Read, and nothing needs to allow it for a file in the keeper's own directory. That
    // Claude Code then reads it without asking is not checked here.
    assert!(!permissions.contains("deny"), "{permissions}");
    assert!(!permissions.contains("Read"), "{permissions}");
    let summary = program.directory.join(crate::tokens::summary::FILE);
    assert_eq!(summary.parent(), Some(profile.directory.as_path()));
    assert_eq!(program.directory, profile.directory);
}

#[test]
fn an_existing_built_in_keeper_gets_the_usage_skill_and_keeps_its_own_files() {
    let outside = Outside::new("existing");
    let (w, profile) = built_in(&outside);
    let own = [
        ("CLAUDE.md", "- my rules"),
        ("notes.md", "my notes"),
        (".claude/skills/brief/SKILL.md", "my brief"),
        (".claude/skills/relay/SKILL.md", "my relay"),
    ];
    for (name, body) in own {
        let file = profile.directory.join(name);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(file.parent().unwrap())
            .unwrap();
        fs::write(file, body).unwrap();
    }
    let program = w.open(&profile).1.unwrap();
    let usage = profile.directory.join(".claude/skills/usage/SKILL.md");
    let shipped = include_str!("../../keeper_profile/usage.md");
    let read = |file: &Path| read_capped(file, MAX_TEXT).unwrap().unwrap();
    assert_eq!(read(&usage), shipped);
    for (name, body) in own {
        assert_eq!(read(&profile.directory.join(name)), body, "{name}");
    }
    let want = format!("- my rules\n\nmy brief\n\nmy relay\n\n{shipped}");
    assert_eq!(told(&program), Some(want));
}

#[test]
fn the_instructions_with_all_skills_leave_room_under_the_limit() {
    let outside = Outside::new("size");
    let (w, profile) = built_in(&outside);
    let program = w.open(&profile).1.unwrap();
    let text = told(&program).unwrap();
    assert!(text.contains("name: usage"), "{text}");
    for name in ["brief", "relay", "usage"] {
        assert!(text.contains(&format!("name: {name}\n")), "{name}");
    }
    let joined = format!("{APPEND}={text}");
    // Well under a quarter of the limit is used, so the user's own additions still fit.
    assert!(joined.len() < MAX_APPEND / 4, "{} bytes", joined.len());
    assert!(program.args.last().unwrap().len() <= MAX_APPEND);
}
