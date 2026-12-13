//! What is accepted and refused, held against a reading of the whole text as one tree: the
//! two must agree on every text, whole, damaged or with a member there twice.

use ccworld_json::{MAX_DEPTH, parse};

use super::*;

fn by_tree(text: &str) -> Option<(History, Ledger)> {
    let top = parse(text).ok()?;
    if top.get("version")?.as_u64()? != VERSION {
        return None;
    }
    let mut history = History {
        backfill_done: top.get("backfill_done")?.as_bool()?,
        ..History::default()
    };
    for (id, s) in top.get("sessions")?.as_object()? {
        history.sessions.insert(id.clone(), read_session(s)?);
    }
    let mut cursors = BTreeMap::new();
    for (path, c) in top.get("files")?.as_object()? {
        cursors.insert(PathBuf::from(path), read_cursor(c)?);
    }
    Some((history, Ledger::from_cursors(cursors)))
}

/// What `text` reads as, which the whole tree must give too, and the history alone.
fn read(text: &str) -> Option<(History, Ledger)> {
    let got = decode(text);
    assert_eq!(got, by_tree(text), "{text}");
    let history = got.as_ref().map(|(history, _)| history.clone());
    assert_eq!(decode_history(text), history, "{text}");
    got
}

fn session_named(name: &str) -> String {
    format!(r#"{{"name":"{name}","folder":"f","keeper":false,"hours":{{}},"days":{{}}}}"#)
}

fn cursor_of(session: &str) -> String {
    format!(
        r#"{{"ino":1,"len":2,"mtime":3,"offset":4,"first":true,"first_side":false,"session":"{session}","ids":["000000000000000a"]}}"#
    )
}

/// A whole file holding `members` after its version.
fn file(members: &str) -> String {
    format!(r#"{{"version":1,{members}}}"#)
}

fn names(read: Option<(History, Ledger)>) -> Option<Vec<String>> {
    let sessions = read?.0.sessions.into_iter();
    Some(
        sessions
            .map(|(k, s)| format!("{k}={}", s.label.name))
            .collect(),
    )
}

fn paths(read: Option<(History, Ledger)>) -> Option<Vec<String>> {
    let cursors = read?.1;
    let each = cursors.cursors().iter();
    Some(
        each.map(|(p, c)| format!("{}={}", p.display(), c.at.session))
            .collect(),
    )
}

#[test]
fn of_two_sessions_members_the_last_counts() {
    let good = format!(r#"{{"a":{}}}"#, session_named("old"));
    let new = format!(r#"{{"b":{}}}"#, session_named("new"));
    let of = |first: &str, second: &str| {
        names(read(&file(&format!(
            r#""backfill_done":true,"sessions":{first},"files":{{}},"sessions":{second}"#
        ))))
    };
    assert_eq!(of(&good, &new), Some(vec!["b=new".to_string()]));
    for wrong in ["[]", "7", r#"{"a":{}}"#] {
        assert_eq!(of(wrong, &new), Some(vec!["b=new".to_string()]), "{wrong}");
        assert_eq!(of(&good, wrong), None, "{wrong}");
    }
    assert_eq!(of(&good, "{"), None);
}

#[test]
fn of_two_files_members_the_last_counts() {
    let good = format!(r#"{{"/a":{}}}"#, cursor_of("old"));
    let new = format!(r#"{{"/b":{}}}"#, cursor_of("new"));
    let of = |first: &str, second: &str| {
        paths(read(&file(&format!(
            r#""files":{first},"backfill_done":true,"sessions":{{}},"files":{second}"#
        ))))
    };
    assert_eq!(of(&good, &new), Some(vec!["/b=new".to_string()]));
    for wrong in ["[]", "null", r#"{"/a":{}}"#] {
        assert_eq!(of(wrong, &new), Some(vec!["/b=new".to_string()]), "{wrong}");
        assert_eq!(of(&good, wrong), None, "{wrong}");
    }
}

#[test]
fn an_entry_there_twice_must_be_right_both_times_and_the_last_is_kept() {
    let sessions = |first: &str, second: &str| {
        names(read(&file(&format!(
            r#""backfill_done":true,"files":{{}},"sessions":{{"a":{first},"a":{second}}}"#
        ))))
    };
    let (old, new) = (session_named("old"), session_named("new"));
    assert_eq!(sessions(&old, &new), Some(vec!["a=new".to_string()]));
    assert_eq!(sessions("{}", &new), None);
    assert_eq!(sessions(&old, "{}"), None);

    let files = |first: &str, second: &str| {
        paths(read(&file(&format!(
            r#""backfill_done":true,"sessions":{{}},"files":{{"/a":{first},"//a":{second}}}"#
        ))))
    };
    let (old, new) = (cursor_of("old"), cursor_of("new"));
    // Two spellings of one path are one file.
    assert_eq!(files(&old, &new), Some(vec!["/a=new".to_string()]));
    assert_eq!(files("{}", &new), None);
    assert_eq!(files(&old, "[]"), None);
}

#[test]
fn the_version_and_the_flag_are_those_given_last_wherever_they_are() {
    let rest = r#""sessions":{},"files":{}"#;
    let done = |text: String| read(&text).map(|(history, _)| history.backfill_done);
    let at_end = format!(r#"{{{rest},"backfill_done":false,"version":1.0}}"#);
    assert_eq!(done(at_end), Some(false));
    let twice =
        format!(r#"{{"version":2,"backfill_done":7,{rest},"version":1,"backfill_done":true}}"#);
    assert_eq!(done(twice), Some(true));
    let version = format!(r#"{{"version":1,"backfill_done":true,{rest},"version":2}}"#);
    assert_eq!(done(version), None);
    let flag = format!(r#"{{"version":1,"backfill_done":true,{rest},"backfill_done":1}}"#);
    assert_eq!(done(flag), None);
}

#[test]
fn a_file_lacking_a_part_or_not_an_object_is_refused() {
    let whole = file(r#""backfill_done":true,"sessions":{},"files":{}"#);
    assert_eq!(
        read(&whole),
        Some((
            History {
                backfill_done: true,
                ..History::default()
            },
            Ledger::default()
        ))
    );
    assert!(read(&format!(" \r\n\t{whole}\n")).is_some());
    for text in [
        format!("[{whole}]"),
        format!("{whole}x"),
        format!("{whole}{{}}"),
        format!("\u{feff}{whole}"),
        "1".to_string(),
        "{}".to_string(),
        file(r#""sessions":{},"files":{}"#),
        file(r#""backfill_done":true,"files":{}"#),
        file(r#""backfill_done":true,"sessions":{}"#),
        r#"{"backfill_done":true,"sessions":{},"files":{}}"#.to_string(),
    ] {
        assert_eq!(read(&text), None, "{text}");
    }
}

#[test]
fn nesting_is_counted_from_the_top_of_the_file() {
    // The file, its sessions and the session are three levels already.
    let deep = |arrays: usize| {
        let nest = format!("{}{}", "[".repeat(arrays), "]".repeat(arrays));
        let session =
            session_named("a").replace("\"days\":{}", &format!("\"days\":{{}},\"x\":{nest}"));
        read(&file(&format!(
            r#""backfill_done":true,"files":{{}},"sessions":{{"a":{session}}}"#
        )))
    };
    assert!(deep(MAX_DEPTH - 3).is_some());
    assert!(deep(MAX_DEPTH - 2).is_none());
}

#[test]
fn every_cut_and_every_changed_byte_reads_as_the_whole_tree_does() {
    let text = file(&format!(
        r#""backfill_done":true,"sessions":{{"a":{}}},"files":{{"/p":{}}},"x":[0]"#,
        session_named("n"),
        cursor_of("a"),
    ));
    assert!(read(&text).is_some());
    for at in 0..text.len() {
        let (head, tail) = text.split_at(at);
        read(head);
        read(&format!(
            "{head}{}",
            tail.chars().skip(1).collect::<String>()
        ));
        for c in ['{', '}', '[', ']', '"', ',', ':', '1'] {
            read(&format!("{head}{c}{tail}"));
        }
    }
}
