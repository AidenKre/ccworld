//! The instructions a safe keeper is never without, and the size of what it is told.

use super::*;

#[test]
fn instructions_that_are_missing_or_empty_are_the_shipped_ones() {
    let w = World::new();
    let profile = w.profile();
    let shipped = Some(SHIPPED.to_string());
    assert_eq!(told(&w.open(&profile).1.unwrap()), shipped);
    w.tmp.write("work/CLAUDE.md", "");
    assert_eq!(told(&w.open(&profile).1.unwrap()), shipped);
    w.tmp.write("work/CLAUDE.md", " \n\t\r\n");
    assert_eq!(told(&w.open(&profile).1.unwrap()), shipped);

    let outside = Outside::new("empty");
    let (w, profile) = built_in(&outside);
    w.open(&profile).1.unwrap();
    fs::write(profile.directory.join("CLAUDE.md"), "").unwrap();
    let text = told(&w.open(&profile).1.unwrap()).unwrap();
    assert!(text.starts_with(&format!("{SHIPPED}\n\n")), "{text}");
}

#[test]
fn the_joined_addition_may_be_48_kib_and_no_more() {
    let w = World::new();
    let mut profile = w.profile();
    w.tmp.write("work/CLAUDE.md", "rules");
    let room = (48 << 10) - "--append-system-prompt=rules\n\n".len();
    profile.extra_args = vec![APPEND.to_string(), "x".repeat(room)];
    let program = w.open(&profile).1.unwrap();
    assert_eq!(program.args.last().unwrap().len(), 48 << 10);
    profile.extra_args[1].push('x');
    assert_eq!(
        w.refusal_words(&profile),
        "the keeper's instructions and --append-system-prompt come to over 48 KiB"
    );
}
