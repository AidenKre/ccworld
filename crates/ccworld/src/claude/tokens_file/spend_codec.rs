//! The history file's `spend` member of a session (docs/decisions/0092): what each bucket's
//! requests went to, beside the `detail` of record 0082, whose three-element arrays an older
//! ccworld insists on and so are left as they are. A name ccworld would not have kept loads as
//! `unknown`; a helper known by anything but a hash in hex is dropped.
//!
//! Must not know: where the file is, locks, what is counted.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use ccworld_json::Value;

use crate::claude::transcript::marks::is_kept_name;
use crate::tokens::spend::{HelperUse, MAX_READ_FILES, MORE, Spend, ToolUse, UNKNOWN, Use};
use crate::tokens::{Counts, Detail};

/// `{"hours":{"<key>":S},"days":{"<key>":S},"reads":["<hash>"]}` of the spend in `hours` and
/// `days`, leaving out the buckets that spent nothing, and of the hashes of the files `reads`
/// holds; `None` when there is nothing, so that a session counted only before the spend was
/// kept is saved as it was.
pub(super) fn encode<H: ToString, D: ToString>(
    hours: &BTreeMap<H, Detail>,
    days: &BTreeMap<D, Detail>,
    reads: &BTreeSet<u64>,
) -> Option<Value> {
    let spent = Spend::default();
    let hours = hours
        .iter()
        .filter(|(_, d)| d.spend != spent)
        .map(|(k, d)| (k.to_string(), spend(&d.spend)));
    let days = days
        .iter()
        .filter(|(_, d)| d.spend != spent)
        .map(|(k, d)| (k.to_string(), spend(&d.spend)));
    let (hours, days): (Vec<_>, Vec<_>) = (hours.collect(), days.collect());
    if hours.is_empty() && days.is_empty() && reads.is_empty() {
        return None;
    }
    let reads = reads.iter().map(|h| Value::from(format!("{h:016x}")));
    Some(Value::Object(vec![
        ("hours".to_owned(), Value::Object(hours)),
        ("days".to_owned(), Value::Object(days)),
        ("reads".to_owned(), Value::Array(reads.collect())),
    ]))
}

/// Puts the spend of `v`'s `hours` and `days` into the details by the same keys, making a
/// detail where there is none, and gives the hashes of `reads`, of which at most
/// [`MAX_READ_FILES`] are kept. `None` if any part is of the wrong shape.
pub(super) fn decode<H: FromStr + Ord, D: FromStr + Ord>(
    v: &Value,
    hours: &mut BTreeMap<H, Detail>,
    days: &mut BTreeMap<D, Detail>,
) -> Option<BTreeSet<u64>> {
    place(v.get("hours")?, hours)?;
    place(v.get("days")?, days)?;
    let Some(reads) = v.get("reads") else {
        return Some(BTreeSet::new());
    };
    let hashes = reads
        .as_array()?
        .iter()
        .map(|h| u64::from_str_radix(h.as_str()?, 16).ok());
    let mut reads: BTreeSet<u64> = hashes.collect::<Option<_>>()?;
    while reads.len() > MAX_READ_FILES {
        reads.pop_last();
    }
    Some(reads)
}

fn place<K: FromStr + Ord>(v: &Value, details: &mut BTreeMap<K, Detail>) -> Option<()> {
    for (key, s) in v.as_object()? {
        details.entry(key.parse().ok()?).or_default().spend = read_spend(s)?;
    }
    Some(())
}

/// `[{"<helper>":["label","model",in,cw,cr,out,requests]}, [under 50k, from 50k, from 100k,
/// over 150k, largest], [[requests,in,cw,cr,out] for user, session, task, other],
/// {"<tool>":[calls,result_tokens,large_results]}, repeat_reads]`.
fn spend(s: &Spend) -> Value {
    let helpers = s.helpers.iter().map(|(key, h)| {
        let mut fields = vec![h.label.as_str().into(), h.model.as_str().into()];
        fields.extend(kinds(&h.counts).chain([h.requests.into()]));
        (key.clone(), Value::Array(fields))
    });
    let context = s
        .context
        .iter()
        .chain([&s.largest])
        .map(|n| Value::from(*n));
    let tools = s.tools.iter().map(|(name, t)| {
        let fields = [t.calls, t.result_tokens, t.large_results].map(Value::from);
        (name.clone(), Value::Array(fields.to_vec()))
    });
    let started = s.started_by.iter().map(|u| {
        Value::Array(
            std::iter::once(u.requests.into())
                .chain(kinds(&u.counts))
                .collect(),
        )
    });
    Value::Array(vec![
        Value::Object(helpers.collect()),
        Value::Array(context.collect()),
        Value::Array(started.collect()),
        Value::Object(tools.collect()),
        s.repeat_reads.into(),
    ])
}

fn kinds(c: &Counts) -> impl Iterator<Item = Value> {
    [c.input, c.cache_write, c.cache_read, c.output]
        .into_iter()
        .map(Value::from)
}

fn numbers(v: &[Value]) -> Option<Vec<u64>> {
    v.iter().map(Value::as_u64).collect()
}

fn counts(n: &[u64]) -> Option<Counts> {
    let [input, cache_write, cache_read, output] = *n else {
        return None;
    };
    Some(Counts {
        input,
        cache_write,
        cache_read,
        output,
    })
}

/// A bucket's spend. Its tools and repeated reads may be missing; elements past them are left
/// for a later version.
fn read_spend(v: &Value) -> Option<Spend> {
    let [helpers, context, started, rest @ ..] = v.as_array()? else {
        return None;
    };
    let mut spend = Spend::default();
    for (key, used) in helpers.as_object()? {
        let used = read_helper(used)?;
        if key == MORE || (key.len() == 16 && key.bytes().all(|b| b.is_ascii_hexdigit())) {
            spend.helpers.insert(key.clone(), used);
        }
    }
    let [under, from_50k, from_100k, over, largest] = numbers(context.as_array()?)?[..] else {
        return None;
    };
    spend.context = [under, from_50k, from_100k, over];
    spend.largest = largest;
    let started = started.as_array()?;
    if started.len() != spend.started_by.len() {
        return None;
    }
    for (slot, used) in spend.started_by.iter_mut().zip(started) {
        let fields = numbers(used.as_array()?)?;
        let [requests, kinds @ ..] = &fields[..] else {
            return None;
        };
        *slot = Use {
            requests: *requests,
            counts: counts(kinds)?,
        };
    }
    if let [tools, rest @ ..] = rest {
        for (name, used) in tools.as_object()? {
            let [calls, result_tokens, large_results] = numbers(used.as_array()?)?[..] else {
                return None;
            };
            let name = if is_kept_name(name) { name } else { UNKNOWN };
            let used = ToolUse {
                calls,
                result_tokens,
                large_results,
            };
            spend.tools.entry(name.to_owned()).or_default().add(&used);
        }
        if let [repeat_reads, ..] = rest {
            spend.repeat_reads = repeat_reads.as_u64()?;
        }
    }
    Some(spend)
}

/// `["label","model",in,cw,cr,out,requests]`, a name ccworld would not keep as `unknown`.
fn read_helper(v: &Value) -> Option<HelperUse> {
    let [label, model, rest @ ..] = v.as_array()? else {
        return None;
    };
    let fields = numbers(rest)?;
    let [kinds @ .., requests] = &fields[..] else {
        return None;
    };
    let name = |v: &Value| {
        let name = v.as_str()?;
        Some(if is_kept_name(name) { name } else { UNKNOWN }.to_owned())
    };
    Some(HelperUse {
        label: name(label)?,
        model: name(model)?,
        counts: counts(kinds)?,
        requests: *requests,
    })
}

#[cfg(test)]
mod tests;
