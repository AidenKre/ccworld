//! Tests for `path_report` and `tail` over files written by hand.

use super::*;
use crate::debug::files::file_name;
use crate::testutil::TempDir;
use std::fs;

fn put(dir: &Path, start: u64, number: u32, body: &str) {
    fs::write(dir.join(file_name(start, number)), body).unwrap();
}

fn event(n: u64) -> String {
    format!(r#"{{"t_ms":{n},"level":"info","area":"a","event":"e{n}","fields":{{}}}}"#)
}

#[test]
fn the_report_names_the_directory_and_the_newest_file() {
    let dir = TempDir::new("inspect-path");
    let empty = path_report(dir.path());
    assert_eq!(
        empty,
        format!("directory: {}\nnewest: none yet", dir.path().display())
    );
    put(dir.path(), 100, 0, "");
    put(dir.path(), 200, 0, "");
    let report = path_report(dir.path());
    let newest = dir.path().join(file_name(200, 0));
    assert_eq!(
        report,
        format!(
            "directory: {}\nnewest: {}",
            dir.path().display(),
            newest.display()
        )
    );
}

#[test]
fn the_tail_is_the_last_lines_in_order_and_goes_back_through_older_files() {
    let dir = TempDir::new("inspect-tail");
    put(
        dir.path(),
        100,
        0,
        &format!("{}\n{}\n", event(1000), event(2000)),
    );
    put(dir.path(), 100, 1, &format!("{}\n", event(3000)));
    let all = tail(dir.path(), 10);
    assert_eq!(all.len(), 3);
    assert_eq!(all[0], "     1.000s INFO   a  e1000");
    assert_eq!(all[2], "     3.000s INFO   a  e3000");
    let two = tail(dir.path(), 2);
    assert_eq!(two, [all[1].clone(), all[2].clone()]);
    assert_eq!(tail(dir.path(), 1), [all[2].clone()]);
}

#[test]
fn a_broken_line_is_shown_as_it_is_and_an_empty_directory_has_no_tail() {
    let dir = TempDir::new("inspect-odd");
    assert_eq!(tail(dir.path(), 5), Vec::<String>::new());
    assert_eq!(tail(&dir.path().join("absent"), 5), Vec::<String>::new());
    put(dir.path(), 100, 0, &format!("garbage\n{}\n", event(5)));
    let lines = tail(dir.path(), 5);
    assert_eq!(lines[0], "garbage");
    assert_eq!(lines.len(), 2);
}

#[test]
fn a_line_cut_in_the_middle_of_a_character_costs_only_that_line() {
    let dir = TempDir::new("inspect-utf8");
    let mut body = format!("{}\n", event(1000)).into_bytes();
    body.extend_from_slice(b"cut \xE2\x82\n");
    body.extend_from_slice(format!("{}\n", event(3000)).as_bytes());
    fs::write(dir.path().join(file_name(100, 0)), body).unwrap();
    let lines = tail(dir.path(), 10);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0], "     1.000s INFO   a  e1000");
    assert_eq!(lines[1], "cut \u{FFFD}");
    assert_eq!(lines[2], "     3.000s INFO   a  e3000");
}

#[test]
fn no_line_reaches_the_screen_with_a_control_character_in_it() {
    let dir = TempDir::new("inspect-escapes");
    let ours = r#"{"t_ms":1,"level":"info","area":"a","event":"e","fields":{"x":"red\u001b[31m\r\nnext\u009b\tend"}}"#;
    put(
        dir.path(),
        100,
        0,
        &format!("{ours}\nforeign \u{1b}[2J\u{7}line\n"),
    );
    let lines = tail(dir.path(), 10);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], "     0.001s INFO   a  e  x=red?[31m??next?\tend");
    assert_eq!(lines[1], "foreign ?[2J?line");
}
