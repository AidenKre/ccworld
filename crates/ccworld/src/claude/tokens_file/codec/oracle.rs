//! A session of the history file built as a tree of values and turned into text: the slow
//! way to the bytes `encode` writes, kept so that a test can say they are the same.
//!
//! Must not know: where the file is, locks, what is counted.

use super::{extra, object, spend_codec};
use crate::tokens::SmallMap;
use crate::tokens::{Counts, Detail, SessionHistory, Start, Tally};
use ccworld_json::Value;

/// The session as a tree of values.
pub(super) fn session(s: &SessionHistory) -> Value {
    let hours = s.hours.iter().map(|(k, t)| (k.to_string(), tally(t)));
    let days = s.days.iter().map(|(k, t)| (k.to_string(), tally(t)));
    let hour_detail = s
        .hour_detail
        .iter()
        .map(|(k, d)| (k.to_string(), detail(d)));
    let day_detail = s.day_detail.iter().map(|(k, d)| (k.to_string(), detail(d)));
    let mut members = vec![
        ("name", s.label.name.as_str().into()),
        ("folder", s.label.folder.as_str().into()),
        ("keeper", s.label.keeper.into()),
        ("hours", Value::Object(hours.collect())),
        ("days", Value::Object(days.collect())),
        (
            "detail",
            object(vec![
                ("hours", Value::Object(hour_detail.collect())),
                ("days", Value::Object(day_detail.collect())),
            ]),
        ),
    ];
    members.extend(
        spend_codec::encode(&s.hour_detail, &s.day_detail, &s.read_files).map(|v| ("spend", v)),
    );
    if let Some(more) = extras(s) {
        members.push(("more", more));
    }
    if !s.repo.is_empty() {
        members.push(("repo", s.repo.as_str().into()));
    }
    let counted = !s.hours.is_empty() || !s.days.is_empty();
    match s.start {
        Start::Known(size) => members.push(("start", size.into())),
        Start::Unseen if counted => members.push(("start", false.into())),
        Start::Lost | Start::Unseen => {}
    }
    object(members)
}

/// `{"hours":{"<h>":[cold_write, sub_in, sub_cw, sub_cr]},"days":{...}}` for the buckets whose
/// detail holds any of the four, in members the detail array has no room for; `None` when no
/// bucket does.
fn extras(s: &SessionHistory) -> Option<Value> {
    let (hours, days) = (extra_part(&s.hour_detail), extra_part(&s.day_detail));
    let none = |v: &Value| v.as_object().is_some_and(<[_]>::is_empty);
    (!none(&hours) || !none(&days)).then(|| object(vec![("hours", hours), ("days", days)]))
}

fn extra_part<K: ToString>(details: &SmallMap<K, Detail>) -> Value {
    let kept = details.iter().filter(|(_, d)| extra(d) != [0; 4]);
    let numbers = |d: &Detail| Value::Array(extra(d).into_iter().map(Value::from).collect());
    Value::Object(kept.map(|(k, d)| (k.to_string(), numbers(d))).collect())
}

fn kinds(c: &Counts) -> Value {
    let fields = [c.input, c.cache_write, c.cache_read, c.output];
    Value::Array(fields.into_iter().map(Value::from).collect())
}

/// `[requests, compactions, {"<model>": [in, cw, cr, out]}]`.
fn detail(d: &Detail) -> Value {
    let models = d.models.iter().map(|(m, c)| (m.clone(), kinds(c)));
    Value::Array(vec![
        d.requests.into(),
        d.compactions.into(),
        Value::Object(models.collect()),
    ])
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
