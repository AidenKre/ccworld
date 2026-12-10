//! The one line `tokens --json` prints: a window and the token table's rows over it, as JSON
//! (docs/decisions/0081). Kept beside the history file's own codec so that JSON stays in the
//! modules that read and write files.
//!
//! Must not know: how the window was chosen or checked, how the rows were summed, the clock.

use ccworld_json::Value;

use crate::tokens::range::Table;

/// The window a sum was taken over, as the line names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// `range`, `since` or `plan_window`.
    pub kind: &'static str,
    /// The token table's step, for a range.
    pub range: Option<&'static str>,
    /// The first instant summed, in seconds since the epoch; `None` when it has no beginning.
    pub from_s: Option<u64>,
    /// The end of the last hour summed, in seconds since the epoch.
    pub until_s: u64,
}

/// The line, without its newline: `window`, `age_ms`, `complete` (the first reading is
/// done), `short` and `sessions`, one object per row of `table` in its order with the id, the
/// label and the five totals. Only numbers, ids, names and folder names: no path, no text of a
/// session.
pub fn line(window: &Window, table: &Table, age_ms: u64, complete: bool) -> String {
    let member = |key: &str, value: Value| (key.to_string(), value);
    let mut shown = vec![member("kind", window.kind.into())];
    shown.extend(window.range.map(|r| member("range", r.into())));
    shown.extend(window.from_s.map(|s| member("from", s.into())));
    shown.push(member("until", window.until_s.into()));
    let sessions = table.rows.iter().map(|row| {
        let (label, tally) = (&row.label, &row.tally);
        Value::Object(vec![
            member("id", row.session.as_str().into()),
            member("name", label.name.as_str().into()),
            member("folder", label.folder.as_str().into()),
            member("keeper", label.keeper.into()),
            member("input", tally.counts.input.into()),
            member("cache_write", tally.counts.cache_write.into()),
            member("cache_read", tally.counts.cache_read.into()),
            member("output", tally.counts.output.into()),
            member("subagent_output", tally.subagent_output.into()),
        ])
    });
    Value::Object(vec![
        member("window", Value::Object(shown)),
        member("age_ms", age_ms.into()),
        member("complete", complete.into()),
        member("short", table.short.into()),
        member("sessions", Value::Array(sessions.collect())),
    ])
    .to_compact()
}

#[cfg(test)]
mod tests {
    use super::{Window, line};
    use crate::tokens::range::{Row, Table};
    use crate::tokens::{Counts, Label, Tally};

    fn row(session: &str, name: &str) -> Row {
        Row {
            session: session.to_string(),
            label: Label {
                name: name.to_string(),
                folder: "dock \"b\"".to_string(),
                keeper: true,
            },
            live: true,
            tally: Tally {
                counts: Counts {
                    input: 1,
                    cache_write: 2,
                    cache_read: 3,
                    output: 4,
                },
                cold: 9,
                counted: 9,
                subagent_output: 5,
            },
            share_permille: Some(1000),
            cold_permille: Some(1000),
        }
    }

    #[test]
    fn a_window_and_its_rows_become_one_line_with_names_escaped() {
        let table = Table {
            rows: vec![row("s1", "tab\there")],
            total: row("", ""),
            covers_from_s: Some(5),
            short: true,
        };
        let window = Window {
            kind: "since",
            range: None,
            from_s: Some(3600),
            until_s: 7200,
        };
        assert_eq!(
            line(&window, &table, 12, false),
            concat!(
                r#"{"window":{"kind":"since","from":3600,"until":7200},"age_ms":12,"#,
                r#""complete":false,"short":true,"sessions":[{"id":"s1","name":"tab\there","#,
                r#""folder":"dock \"b\"","keeper":true,"input":1,"cache_write":2,"#,
                r#""cache_read":3,"output":4,"subagent_output":5}]}"#
            )
        );
    }

    #[test]
    fn a_range_is_named_and_one_without_a_beginning_has_no_from() {
        let table = Table {
            rows: Vec::new(),
            total: row("", ""),
            covers_from_s: None,
            short: false,
        };
        let window = Window {
            kind: "range",
            range: Some("all"),
            from_s: None,
            until_s: 3600,
        };
        assert_eq!(
            line(&window, &table, 0, true),
            concat!(
                r#"{"window":{"kind":"range","range":"all","until":3600},"age_ms":0,"#,
                r#""complete":true,"short":false,"sessions":[]}"#
            )
        );
    }
}
