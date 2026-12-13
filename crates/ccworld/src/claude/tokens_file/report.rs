//! The one line `tokens --json` prints: a window and the token table's rows over it, each with
//! its detail, as JSON (docs/decisions/0081, 0082). Kept beside the history file's own codec so that JSON stays in the
//! modules that read and write files.
//!
//! Must not know: how the window was chosen or checked, how the rows were summed, the clock.

use std::collections::BTreeMap;

use ccworld_json::Value;

use crate::tokens::range::Table;
use crate::tokens::{Counts, Detail, History, Start};

mod spend;

/// The model the tokens a bucket holds beyond its named models are shown under.
pub const UNKNOWN_MODEL: &str = "unknown";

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

/// The line, without its newline: `window`, `age_ms` (left out when `age_ms` is `None`: the
/// file's time could not be read), `complete` (the first reading is done), `short` and `sessions`, one object per row of `table` in its order with the id, the
/// label, the five totals, the cold and judged requests, and from `details` (by session id)
/// the request and compaction counts, the cold write, the subagents' shares and the four kinds
/// by model, whose parts add up to the row's four totals; from `history` the repository name
/// and the size the session started at, each left out when not known. Only numbers, ids,
/// names, folder names, repository names and model names: no path, no text of a session.
pub fn line(
    window: &Window,
    table: &Table,
    details: &BTreeMap<String, Detail>,
    history: &History,
    age_ms: Option<u64>,
    complete: bool,
) -> String {
    let member = |key: &str, value: Value| (key.to_string(), value);
    let mut shown = vec![member("kind", window.kind.into())];
    shown.extend(window.range.map(|r| member("range", r.into())));
    shown.extend(window.from_s.map(|s| member("from", s.into())));
    shown.push(member("until", window.until_s.into()));
    let none = Detail::default();
    let sessions = table.rows.iter().map(|row| {
        let (label, tally) = (&row.label, &row.tally);
        let detail = details.get(&row.session).unwrap_or(&none);
        let held = history.sessions.get(&row.session);
        let mut shown = vec![
            member("id", row.session.as_str().into()),
            member("name", label.name.as_str().into()),
            member("folder", label.folder.as_str().into()),
        ];
        shown.extend(
            held.filter(|s| !s.repo.is_empty())
                .map(|s| member("repo", s.repo.as_str().into())),
        );
        shown.push(member("keeper", label.keeper.into()));
        if let Some(Start::Known(size)) = held.map(|s| s.start) {
            shown.push(member("start_context", size.into()));
        }
        shown.extend([
            member("input", tally.counts.input.into()),
            member("cache_write", tally.counts.cache_write.into()),
            member("cache_read", tally.counts.cache_read.into()),
            member("output", tally.counts.output.into()),
            member("subagent_input", detail.subagent_input.into()),
            member("subagent_cache_write", detail.subagent_cache_write.into()),
            member("subagent_cache_read", detail.subagent_cache_read.into()),
            member("subagent_output", tally.subagent_output.into()),
            member("cold", tally.cold.into()),
            member("cold_write", detail.cold_write.into()),
            member("judged", tally.counted.into()),
            member("requests", detail.requests.into()),
            member("compactions", detail.compactions.into()),
            member("models", models(&tally.counts, detail)),
        ]);
        shown.extend(spend::members(&detail.spend));
        Value::Object(shown)
    });
    let mut members = vec![member("window", Value::Object(shown))];
    members.extend(age_ms.map(|ms| member("age_ms", ms.into())));
    members.extend([
        member("complete", complete.into()),
        member("short", table.short.into()),
        member("sessions", Value::Array(sessions.collect())),
    ]);
    Value::Object(members).to_compact()
}

/// The four kinds of `total` by model: those `detail` names, and what is left under
/// [`UNKNOWN_MODEL`] when anything is.
fn models(total: &Counts, detail: &Detail) -> Value {
    let known = detail.known();
    let left = Counts {
        input: total.input.saturating_sub(known.input),
        cache_write: total.cache_write.saturating_sub(known.cache_write),
        cache_read: total.cache_read.saturating_sub(known.cache_read),
        output: total.output.saturating_sub(known.output),
    };
    let mut by_model = detail.models.clone();
    if left != Counts::default() {
        crate::tokens::add_counts(by_model.entry(UNKNOWN_MODEL.to_owned()).or_default(), &left);
    }
    let kinds = |c: &Counts| {
        Value::Object(vec![
            ("input".to_owned(), c.input.into()),
            ("cache_write".to_owned(), c.cache_write.into()),
            ("cache_read".to_owned(), c.cache_read.into()),
            ("output".to_owned(), c.output.into()),
        ])
    };
    Value::Object(
        by_model
            .iter()
            .map(|(m, c)| (m.clone(), kinds(c)))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::{Window, line};
    use crate::tokens::SmallMap;
    use crate::tokens::range::{Row, Table};
    use crate::tokens::{Counts, Detail, History, Label, SessionHistory, Start, Tally};
    use std::collections::BTreeMap;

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
                cold: 8,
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
            line(
                &window,
                &table,
                &BTreeMap::new(),
                &History::default(),
                Some(12),
                false
            ),
            concat!(
                r#"{"window":{"kind":"since","from":3600,"until":7200},"age_ms":12,"#,
                r#""complete":false,"short":true,"sessions":[{"id":"s1","name":"tab\there","#,
                r#""folder":"dock \"b\"","keeper":true,"input":1,"cache_write":2,"#,
                r#""cache_read":3,"output":4,"subagent_input":0,"subagent_cache_write":0,"#,
                r#""subagent_cache_read":0,"subagent_output":5,"cold":8,"cold_write":0,"judged":9,"#,
                r#""requests":0,"compactions":0,"models":{"unknown":{"input":1,"#,
                r#""cache_write":2,"cache_read":3,"output":4}},"helpers":[],"context":{"#,
                r#""under_50k":0,"from_50k":0,"from_100k":0,"over_150k":0,"largest":0},"#,
                r#""started_by":{"user":{"requests":0,"input":0,"cache_write":0,"#,
                r#""cache_read":0,"output":0},"session":{"requests":0,"input":0,"#,
                r#""cache_write":0,"cache_read":0,"output":0},"task":{"requests":0,"input":0,"#,
                r#""cache_write":0,"cache_read":0,"output":0},"other":{"requests":0,"input":0,"#,
                r#""cache_write":0,"cache_read":0,"output":0}},"tools":{},"repeat_reads":0}]}"#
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
            line(
                &window,
                &table,
                &BTreeMap::new(),
                &History::default(),
                Some(0),
                true
            ),
            concat!(
                r#"{"window":{"kind":"range","range":"all","until":3600},"age_ms":0,"#,
                r#""complete":true,"short":false,"sessions":[]}"#
            )
        );
        assert_eq!(
            line(
                &window,
                &table,
                &BTreeMap::new(),
                &History::default(),
                None,
                true
            ),
            concat!(
                r#"{"window":{"kind":"range","range":"all","until":3600},"#,
                r#""complete":true,"short":false,"sessions":[]}"#
            )
        );
    }

    #[test]
    fn two_models_and_what_none_names_add_up_to_the_row_with_the_counts_beside() {
        let table = Table {
            rows: vec![row("s1", "a"), row("s2", "b")],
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
        let kinds = |input, cache_write, cache_read, output| Counts {
            input,
            cache_write,
            cache_read,
            output,
        };
        let split = Detail {
            requests: 3,
            compactions: 2,
            models: SmallMap::from([
                ("claude-a".to_owned(), kinds(1, 1, 0, 3)),
                ("claude-b".to_owned(), kinds(0, 1, 2, 0)),
            ]),
            ..Detail::default()
        };
        let whole = Detail {
            requests: 1,
            compactions: 0,
            models: SmallMap::from([("claude-a".to_owned(), kinds(1, 2, 3, 4))]),
            ..Detail::default()
        };
        let details = BTreeMap::from([("s1".to_owned(), split), ("s2".to_owned(), whole)]);
        let printed = line(
            &window,
            &table,
            &details,
            &History::default(),
            Some(0),
            true,
        );
        assert!(printed.contains(concat!(
            r#""requests":3,"compactions":2,"models":{"claude-a":{"input":1,"cache_write":1,"#,
            r#""cache_read":0,"output":3},"claude-b":{"input":0,"cache_write":1,"cache_read":2,"#,
            r#""output":0},"unknown":{"input":0,"cache_write":0,"cache_read":1,"output":1}},"#
        )));
        assert!(printed.contains(concat!(
            r#""requests":1,"compactions":0,"models":{"claude-a":{"input":1,"cache_write":2,"#,
            r#""cache_read":3,"output":4}},"helpers":[]"#
        )));
    }

    #[test]
    fn the_repository_the_size_and_the_new_counts_are_printed_where_known() {
        let table = Table {
            rows: vec![row("s1", "a"), row("s2", "b"), row("s3", "c")],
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
        let mut history = History::default();
        history.sessions.insert(
            "s1".to_owned(),
            SessionHistory {
                repo: "fleet".to_owned(),
                start: Start::Known(4096),
                ..SessionHistory::default()
            },
        );
        history.sessions.insert(
            "s2".to_owned(),
            SessionHistory {
                start: Start::Lost,
                ..SessionHistory::default()
            },
        );
        let detail = Detail {
            cold_write: 7,
            subagent_input: 3,
            subagent_cache_write: 4,
            subagent_cache_read: 5,
            ..Detail::default()
        };
        let details = BTreeMap::from([("s1".to_owned(), detail)]);
        let printed = line(&window, &table, &details, &history, Some(0), true);
        let rows: Vec<&str> = printed.split(r#"{"id":"#).skip(1).collect();
        assert!(rows[0].contains(
            r#""folder":"dock \"b\"","repo":"fleet","keeper":true,"start_context":4096,"input":1,"#
        ));
        assert!(rows[0].contains(
            r#""output":4,"subagent_input":3,"subagent_cache_write":4,"subagent_cache_read":5,"subagent_output":5,"cold":8,"cold_write":7,"judged":9,"#
        ));
        // Lost, unknown and not yet seen are all left out; the counts are 0.
        for other in &rows[1..] {
            assert!(!other.contains("repo") && !other.contains("start_context"));
            assert!(
                other.contains(r#""subagent_input":0,"#) && other.contains(r#""cold_write":0,"#)
            );
        }
        let unseen = SessionHistory::default();
        history.sessions.insert("s3".to_owned(), unseen);
        let again = line(&window, &table, &details, &history, Some(0), true);
        assert!(
            !again
                .split(r#"{"id":"s3""#)
                .nth(1)
                .unwrap()
                .contains("start_context")
        );
    }
}
