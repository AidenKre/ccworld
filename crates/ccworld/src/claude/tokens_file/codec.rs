//! The history file's JSON, version 1 (docs/decisions/0045). Unknown fields are ignored; a
//! known one of the wrong shape makes the whole file unreadable, since totals kept without
//! their ids, or ids without their totals, would miscount for ever.
//!
//! Must not know: where the file is, locks, what is counted.

use super::VERSION;
use crate::tokens::{
    Counts, Cursor, History, Label, Ledger, Position, SessionHistory, StreamState, Tally,
};
use ccworld_json::{Value, parse};
use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::str::FromStr;

/// The file's text. `Err` if a transcript path is not UTF-8: saving the totals without that
/// file's ids would count its replies again.
pub(super) fn encode(history: &History, ledger: &Ledger) -> io::Result<String> {
    let sessions = history
        .sessions
        .iter()
        .map(|(id, s)| (id.clone(), session(s)))
        .collect();
    let mut files = Vec::new();
    for (path, c) in ledger.cursors() {
        let Some(path) = path.to_str() else {
            return Err(io::Error::new(ErrorKind::InvalidData, "path is not UTF-8"));
        };
        files.push((path.to_string(), cursor(c)));
    }
    let top = object(vec![
        ("version", VERSION.into()),
        ("backfill_done", history.backfill_done.into()),
        ("sessions", Value::Object(sessions)),
        ("files", Value::Object(files)),
    ]);
    let mut text = top.to_compact();
    text.push('\n');
    Ok(text)
}

/// The history and ledger in `text`; `None` if it is not a version 1 file in every part.
pub(super) fn decode(text: &str) -> Option<(History, Ledger)> {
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

fn session(s: &SessionHistory) -> Value {
    let hours = s.hours.iter().map(|(k, t)| (k.to_string(), tally(t)));
    let days = s.days.iter().map(|(k, t)| (k.to_string(), tally(t)));
    object(vec![
        ("name", s.label.name.as_str().into()),
        ("folder", s.label.folder.as_str().into()),
        ("keeper", s.label.keeper.into()),
        ("hours", Value::Object(hours.collect())),
        ("days", Value::Object(days.collect())),
    ])
}

fn read_session(v: &Value) -> Option<SessionHistory> {
    Some(SessionHistory {
        label: Label {
            name: v.get("name")?.as_str()?.to_string(),
            folder: v.get("folder")?.as_str()?.to_string(),
            keeper: v.get("keeper")?.as_bool()?,
        },
        hours: buckets(v.get("hours")?)?,
        days: buckets(v.get("days")?)?,
    })
}

fn buckets<K: FromStr + Ord>(v: &Value) -> Option<BTreeMap<K, Tally>> {
    v.as_object()?
        .iter()
        .map(|(k, t)| Some((k.parse().ok()?, read_tally(t)?)))
        .collect()
}

fn tally(t: &Tally) -> Value {
    let c = &t.counts;
    let fields = [
        c.input,
        c.cache_write,
        c.cache_read,
        c.output,
        t.cold,
        t.counted,
        t.subagent_output,
    ];
    Value::Array(fields.into_iter().map(Value::from).collect())
}

fn read_tally(v: &Value) -> Option<Tally> {
    let n: Vec<u64> = v
        .as_array()?
        .iter()
        .map(Value::as_u64)
        .collect::<Option<_>>()?;
    let [
        input,
        cache_write,
        cache_read,
        output,
        cold,
        counted,
        subagent_output,
    ] = n[..]
    else {
        return None;
    };
    Some(Tally {
        counts: Counts {
            input,
            cache_write,
            cache_read,
            output,
        },
        cold,
        counted,
        subagent_output,
    })
}

fn cursor(c: &Cursor) -> Value {
    let at = &c.at;
    let ids = c.ids.iter().map(|id| Value::from(format!("{id:016x}")));
    object(vec![
        ("ino", at.ino.into()),
        ("len", at.len.into()),
        ("mtime", at.mtime_ms.into()),
        ("offset", at.offset.into()),
        ("first", at.stream.first_seen_main.into()),
        ("first_side", at.stream.first_seen_sidechain.into()),
        ("session", at.session.as_str().into()),
        ("ids", Value::Array(ids.collect())),
    ])
}

fn read_cursor(v: &Value) -> Option<Cursor> {
    let number = |key| v.get(key).and_then(Value::as_u64);
    let flag = |key| v.get(key).and_then(Value::as_bool);
    let ids = v.get("ids")?.as_array()?.iter().map(|id| {
        let hex = id.as_str()?;
        u64::from_str_radix(hex, 16).ok()
    });
    Some(Cursor {
        at: Position {
            ino: number("ino")?,
            len: number("len")?,
            mtime_ms: number("mtime")?,
            offset: number("offset")?,
            stream: StreamState {
                first_seen_main: flag("first")?,
                first_seen_sidechain: flag("first_side")?,
            },
            session: v.get("session")?.as_str()?.to_string(),
        },
        ids: ids.collect::<Option<_>>()?,
        last_counted: None,
    })
}

fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}
