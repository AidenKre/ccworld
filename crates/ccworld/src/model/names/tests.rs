use super::*;

fn input<'a>(id: &'a str, cwd: &'a str, started_ms: u64) -> NameInput<'a> {
    NameInput {
        id,
        cwd: Path::new(cwd),
        claude_name: None,
        name_source: None,
        branch: None,
        custom: None,
        started_ms,
    }
}

fn one(i: NameInput) -> String {
    display_names(&[i]).remove("a").unwrap()
}

#[test]
fn folder_name_is_the_fallback() {
    assert_eq!(one(input("a", "/work/proj", 1)), "proj");
}

#[test]
fn root_folder_has_a_name() {
    assert_eq!(one(input("a", "/", 1)), "/");
}

#[test]
fn user_claude_name_wins_over_folder() {
    let mut i = input("a", "/work/proj", 1);
    i.claude_name = Some("fix bug");
    i.name_source = Some("user");
    assert_eq!(one(i), "fix bug");
}

#[test]
fn derived_or_unsourced_claude_name_is_ignored() {
    let mut i = input("a", "/work/proj", 1);
    i.claude_name = Some("fix bug");
    i.name_source = Some("derived");
    assert_eq!(one(i), "proj");
    let mut i = input("a", "/work/proj", 1);
    i.claude_name = Some("fix bug");
    assert_eq!(one(i), "proj");
}

#[test]
fn custom_wins_over_everything() {
    let mut i = input("a", "/work/proj", 1);
    i.claude_name = Some("fix bug");
    i.name_source = Some("user");
    i.custom = Some("mine");
    assert_eq!(one(i), "mine");
}

#[test]
fn blank_custom_is_ignored() {
    let mut i = input("a", "/work/proj", 1);
    i.custom = Some("  \u{1b} ");
    assert_eq!(one(i), "proj");
}

#[test]
fn same_folder_is_told_apart_by_branch() {
    let mut a = input("a", "/w/proj", 1);
    a.branch = Some("main");
    let mut b = input("b", "/w/proj", 2);
    b.branch = Some("feature");
    let names = display_names(&[a, b]);
    assert_eq!(names["a"], "proj main");
    assert_eq!(names["b"], "proj feature");
}

#[test]
fn same_branch_is_numbered_in_start_order() {
    let mut a = input("a", "/w/proj", 5);
    a.branch = Some("main");
    let mut b = input("b", "/w/proj", 1);
    b.branch = Some("main");
    let mut c = input("c", "/w/proj", 9);
    c.branch = Some("main");
    let names = display_names(&[a, b, c]);
    assert_eq!(names["b"], "proj main");
    assert_eq!(names["a"], "proj main 2");
    assert_eq!(names["c"], "proj main 3");
}

#[test]
fn no_branch_numbers_without_it() {
    let names = display_names(&[input("a", "/w/proj", 1), input("b", "/w/proj", 2)]);
    assert_eq!(names["a"], "proj");
    assert_eq!(names["b"], "proj 2");
}

#[test]
fn unique_name_gets_no_branch() {
    let mut a = input("a", "/w/proj", 1);
    a.branch = Some("main");
    assert_eq!(one(a), "proj");
}

#[test]
fn length_limit_is_24_cells() {
    let exact = "a".repeat(24);
    assert_eq!(one(input("a", &format!("/w/{exact}"), 1)), exact);
    let long = "b".repeat(25);
    let cut = one(input("a", &format!("/w/{long}"), 1));
    assert_eq!(cut, format!("{}…", "b".repeat(23)));
}

#[test]
fn numbered_names_stay_within_the_limit_and_distinct() {
    let long = format!("/w/{}", "c".repeat(30));
    let names = display_names(&[input("a", &long, 1), input("b", &long, 2)]);
    assert_eq!(names["a"], format!("{}…", "c".repeat(23)));
    assert_eq!(names["b"], format!("{}… 2", "c".repeat(21)));
    assert_eq!(width(&names["b"]), 24);
}

#[test]
fn escapes_are_cleaned() {
    let mut i = input("a", "/w/proj", 1);
    i.custom = Some("a\u{1b}[31mb");
    assert!(!one(i).contains('\u{1b}'));
}
