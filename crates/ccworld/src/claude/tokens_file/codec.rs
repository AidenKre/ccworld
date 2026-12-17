//! The history file's JSON, version 1 (docs/decisions/0045, 0082). Unknown fields are
//! ignored; a known one of the wrong shape makes the whole file unreadable, since totals kept
//! without their ids, or ids without their totals, would miscount for ever. A session's
//! `detail` may be missing, as in a file saved before it was kept. A model name ccworld would
//! not have kept is dropped, its tokens left to no model.
//!
//! Must not know: where the file is, locks, what is counted.

use super::{VERSION, spend_codec};
use crate::claude::transcript::usage::is_model_name;
use crate::tokens::SmallMap;
use crate::tokens::Starter;
use crate::tokens::{
    Counts, Cursor, CursorRef, Detail, History, Label, Ledger, Position, SessionHistory, Start,
    StreamState, Tally,
};
use ccworld_json::Value;
use ccworld_json::write::quote;
use std::io::{self, ErrorKind, Write};
use std::str::FromStr;

mod decode;
#[cfg(test)]
pub(super) use decode::decode;
pub(super) use decode::{decode_into, history_stream};

/// Writes the file's text to `out`, a session or a file at a time and the ids a few thousand at
/// a time: a tree of the whole history costs about 60 bytes for each id held. `Err` if `out` fails, or
/// a transcript path is not UTF-8: saving the totals without that file's ids would count its
/// replies again.
pub(super) fn write(history: &History, ledger: &Ledger, out: &mut impl Write) -> io::Result<()> {
    write!(
        out,
        "{{\"version\":{VERSION},\"backfill_done\":{},\"sessions\":{{",
        history.backfill_done
    )?;
    let mut between = "";
    for (id, s) in &history.sessions {
        let (key, value) = (quote(id), session(s).to_compact());
        write!(out, "{between}{key}:{value}")?;
        between = ",";
    }
    out.write_all(b"},\"files\":{")?;
    between = "";
    let mut chunk = Vec::new();
    for (path, c) in ledger.entries() {
        let Some(path) = path.to_str() else {
            return Err(io::Error::new(ErrorKind::InvalidData, "path is not UTF-8"));
        };
        write!(out, "{between}{}:", quote(path))?;
        write_cursor(&c, out, &mut chunk)?;
        between = ",";
    }
    // Every id has been read by now, and none was written for a set that could not be.
    if ledger.broken() {
        return Err(io::Error::other("the reply ids cannot be read back"));
    }
    out.write_all(b"}}\n")
}

/// What [`write()`] writes, as a string.
#[cfg(test)]
pub(super) fn encode(history: &History, ledger: &Ledger) -> io::Result<String> {
    let mut text = Vec::new();
    write(history, ledger, &mut text)?;
    String::from_utf8(text).map_err(io::Error::other)
}

fn session(s: &SessionHistory) -> Value {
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

/// The four numbers of a detail that are kept apart from its array.
fn extra(d: &Detail) -> [u64; 4] {
    [
        d.cold_write,
        d.subagent_input,
        d.subagent_cache_write,
        d.subagent_cache_read,
    ]
}

/// Sets the four numbers of each bucket `v` names on its detail, making one where the bucket
/// has none (a file read by an older ccworld and saved again has the numbers but no models).
fn read_extras<K: FromStr + Ord>(v: &Value, details: &mut SmallMap<K, Detail>) -> Option<()> {
    for (key, numbers) in v.as_object()? {
        let n: Vec<u64> = numbers
            .as_array()?
            .iter()
            .map(Value::as_u64)
            .collect::<Option<_>>()?;
        let [
            cold_write,
            subagent_input,
            subagent_cache_write,
            subagent_cache_read,
        ] = n[..]
        else {
            return None;
        };
        let held = details.entry(key.parse().ok()?).or_default();
        held.cold_write = cold_write;
        held.subagent_input = subagent_input;
        held.subagent_cache_write = subagent_cache_write;
        held.subagent_cache_read = subagent_cache_read;
    }
    Some(())
}

fn read_session(v: &Value) -> Option<SessionHistory> {
    let mut s = SessionHistory {
        label: Label {
            name: v.get("name")?.as_str()?.to_string(),
            folder: v.get("folder")?.as_str()?.to_string(),
            keeper: v.get("keeper")?.as_bool()?,
        },
        hours: buckets(v.get("hours")?, read_tally)?,
        days: buckets(v.get("days")?, read_tally)?,
        ..SessionHistory::default()
    };
    if let Some(d) = v.get("detail") {
        s.hour_detail = buckets(d.get("hours")?, read_detail)?;
        s.day_detail = buckets(d.get("days")?, read_detail)?;
    }
    if let Some(spent) = v.get("spend") {
        s.read_files = spend_codec::decode(spent, &mut s.hour_detail, &mut s.day_detail)?;
    }
    if let Some(more) = v.get("more") {
        read_extras(more.get("hours")?, &mut s.hour_detail)?;
        read_extras(more.get("days")?, &mut s.day_detail)?;
    }
    if let Some(repo) = v.get("repo") {
        s.repo = repo.as_str()?.to_string();
    }
    let counted = !s.hours.is_empty() || !s.days.is_empty();
    s.start = match v.get("start") {
        Some(Value::Bool(false)) => Start::Unseen,
        Some(size) => Start::Known(size.as_u64()?),
        // Saved before the size was kept: its first reply, if any, was counted without it.
        None if counted => Start::Lost,
        None => Start::Unseen,
    };
    fit_models(&s.hours, &mut s.hour_detail);
    fit_models(&s.days, &mut s.day_detail);
    Some(s)
}

/// Drops the models of a bucket whose models hold more than its tally, which only a file
/// edited by hand or damaged in part can hold: its tokens are then all `unknown`, and the
/// parts still add up to the totals.
fn fit_models<K: Ord>(tallies: &SmallMap<K, Tally>, details: &mut SmallMap<K, Detail>) {
    for (key, d) in details.iter_mut() {
        let total = tallies.get(key).map_or_else(Counts::default, |t| t.counts);
        let known = d.known();
        if known.input > total.input
            || known.cache_write > total.cache_write
            || known.cache_read > total.cache_read
            || known.output > total.output
        {
            d.models.clear();
        }
    }
}

fn buckets<K: FromStr + Ord, T>(
    v: &Value,
    read: fn(&Value) -> Option<T>,
) -> Option<SmallMap<K, T>> {
    v.as_object()?
        .iter()
        .map(|(k, t)| Some((k.parse().ok()?, read(t)?)))
        .collect()
}

fn kinds(c: &Counts) -> Value {
    let fields = [c.input, c.cache_write, c.cache_read, c.output];
    Value::Array(fields.into_iter().map(Value::from).collect())
}

fn read_kinds(v: &Value) -> Option<Counts> {
    let n: Vec<u64> = v
        .as_array()?
        .iter()
        .map(Value::as_u64)
        .collect::<Option<_>>()?;
    let [input, cache_write, cache_read, output] = n[..] else {
        return None;
    };
    Some(Counts {
        input,
        cache_write,
        cache_read,
        output,
    })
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

fn read_detail(v: &Value) -> Option<Detail> {
    let [requests, compactions, models] = v.as_array()? else {
        return None;
    };
    let mut models: SmallMap<String, Counts> = models
        .as_object()?
        .iter()
        .map(|(m, c)| Some((m.clone(), read_kinds(c)?)))
        .collect::<Option<_>>()?;
    // A name ccworld would not have kept is dropped, so a file edited by hand cannot grow the
    // history past its cap; its tokens are then counted with no model.
    models.retain(|m, _| is_model_name(m));
    Some(Detail {
        requests: requests.as_u64()?,
        compactions: compactions.as_u64()?,
        models,
        ..Detail::default()
    })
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

fn write_cursor(c: &CursorRef<'_>, out: &mut impl Write, chunk: &mut Vec<u8>) -> io::Result<()> {
    let head = object(vec![
        ("ino", c.ino.into()),
        ("len", c.len.into()),
        ("mtime", c.mtime_ms.into()),
        ("offset", c.offset.into()),
        ("first", c.stream.first_seen_main.into()),
        ("first_side", c.stream.first_seen_sidechain.into()),
        ("session", c.session.into()),
    ])
    .to_compact();
    // The object is left open: the ids and starters are members of it too.
    write!(out, "{},\"ids\":[", head.strip_suffix('}').unwrap_or(&head))?;
    put_ids(&c.ids, out, chunk)?;
    out.write_all(b"]")?;
    // Left out when nothing is known, so that a file with no prompt read is as before.
    if c.started != [Starter::Other; 2] {
        let started = c.started.iter().map(|s| Value::from(s.name()));
        let started = Value::Array(started.collect()).to_compact();
        write!(out, ",\"started\":{started}")?;
    }
    out.write_all(b"}")
}

/// How many ids go to the writer in one call: 3,000 of 19 bytes is 57 KB, which stays in cache
/// and makes the writer's per-call work, and the size cap's check, negligible per id.
const IDS_PER_WRITE: usize = 3000;

/// The two lowercase hex digits of every byte value.
const HEX_PAIRS: [[u8; 2]; 256] = {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut pairs = [[0; 2]; 256];
    let mut byte = 0;
    while byte < 256 {
        pairs[byte] = [HEX[byte >> 4], HEX[byte & 0xf]];
        byte += 1;
    }
    pairs
};

/// Writes `ids` as the members of a JSON array, each `"<16 lowercase hex digits>"` after a
/// comma but the first, a few thousand to a call; `chunk` holds them on their way.
fn put_ids(ids: &[u64], out: &mut impl Write, chunk: &mut Vec<u8>) -> io::Result<()> {
    let mut buf = [0; 19];
    for (k, part) in ids.chunks(IDS_PER_WRITE).enumerate() {
        chunk.clear();
        for (n, &id) in part.iter().enumerate() {
            chunk.extend_from_slice(put_id(&mut buf, id, k > 0 || n > 0));
        }
        out.write_all(chunk)?;
    }
    Ok(())
}

/// `"<id as 16 lowercase hex digits>"` in `buf`, after a comma when `comma`.
fn put_id(buf: &mut [u8; 19], id: u64, comma: bool) -> &[u8] {
    buf[0] = b',';
    buf[1] = b'"';
    let (pairs, _) = buf[2..18].as_chunks_mut::<2>();
    for (pair, byte) in pairs.iter_mut().zip(id.to_be_bytes()) {
        *pair = HEX_PAIRS[usize::from(byte)];
    }
    buf[18] = b'"';
    &buf[usize::from(!comma)..]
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
            started: read_started(v.get("started")),
        },
        ids: ids.collect::<Option<_>>()?,
        last_counted: None,
    })
}

/// The starters of a cursor's two streams; [`Starter::Other`] for one an older file or a
/// damaged member does not give.
fn read_started(v: Option<&Value>) -> [Starter; 2] {
    let mut started = [Starter::Other; 2];
    let given = v.and_then(Value::as_array).unwrap_or_default();
    for (slot, n) in started.iter_mut().zip(given) {
        let named = Starter::ALL
            .into_iter()
            .find(|s| n.as_str() == Some(s.name()));
        *slot = named.unwrap_or_default();
    }
    started
}

fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

#[cfg(test)]
mod tests;
