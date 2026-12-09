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
