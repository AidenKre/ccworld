//! A session as the bytes of the history file, member by member into one reused buffer. A tree
//! of values for each session cost a string for every number in it, and a save wrote them all
//! every thirty seconds while sessions were counting.
//!
//! Must not know: where the file is, locks, what is counted.

use super::{extra, spend_codec};
use crate::claude::tokens_file::emit::{Key, array, member, named, num, numbers, object};
use crate::claude::tokens_file::fixed::kind_numbers;
use crate::tokens::{Detail, SessionHistory, SmallMap, Start, Tally};
use ccworld_json::write::quote_into;

/// Appends `s` as its compact JSON object: name, folder, keeper, hours, days, detail, then
/// spend, more, repo and start when they hold anything.
pub(super) fn write_session(out: &mut String, s: &SessionHistory) {
    out.push_str("{\"name\":");
    quote_into(&s.label.name, out);
    out.push_str(",\"folder\":");
    quote_into(&s.label.folder, out);
    out.push_str(if s.label.keeper {
        ",\"keeper\":true"
    } else {
        ",\"keeper\":false"
    });
    out.push_str(",\"hours\":");
    object(out, &s.hours, tally_member);
    out.push_str(",\"days\":");
    object(out, &s.days, tally_member);
    out.push_str(",\"detail\":{\"hours\":");
    object(out, &s.hour_detail, detail_member);
    out.push_str(",\"days\":");
    object(out, &s.day_detail, detail_member);
    out.push('}');
    spend_codec::write_member(out, &s.hour_detail, &s.day_detail, &s.read_files);
    more(out, s);
    if !s.repo.is_empty() {
        out.push_str(",\"repo\":");
        quote_into(&s.repo, out);
    }
    let counted = !s.hours.is_empty() || !s.days.is_empty();
    match s.start {
        Start::Known(size) => {
            out.push_str(",\"start\":");
            num(out, size);
        }
        Start::Unseen if counted => out.push_str(",\"start\":false"),
        Start::Lost | Start::Unseen => {}
    }
    out.push('}');
}

fn tally_member<K: Key>(out: &mut String, (key, t): (&K, &Tally)) {
    member(out, *key);
    let [input, cache_write, cache_read, output] = kind_numbers(&t.counts);
    let fields = [
        input,
        cache_write,
        cache_read,
        output,
        t.cold,
        t.counted,
        t.subagent_output,
    ];
    numbers(out, &fields);
}

fn detail_member<K: Key>(out: &mut String, (key, d): (&K, &Detail)) {
    member(out, *key);
    out.push('[');
    num(out, d.requests);
    out.push(',');
    num(out, d.compactions);
    out.push(',');
    object(out, &d.models, |out, (model, c)| {
        named(out, model);
        numbers(out, &kind_numbers(c));
    });
    out.push(']');
}

/// `,"more":{"hours":{...},"days":{...}}` when any bucket's detail has one of its four numbers;
/// nothing otherwise.
fn more(out: &mut String, s: &SessionHistory) {
    let none = s
        .hour_detail
        .values()
        .chain(s.day_detail.values())
        .all(|d| extra(d) == [0; 4]);
    if none {
        return;
    }
    out.push_str(",\"more\":{\"hours\":");
    extra_part(out, &s.hour_detail);
    out.push_str(",\"days\":");
    extra_part(out, &s.day_detail);
    out.push('}');
}

fn extra_part<K: Key>(out: &mut String, details: &SmallMap<K, Detail>) {
    let kept = details.iter().filter(|(_, d)| extra(d) != [0; 4]);
    object(out, kept, |out, (key, d)| {
        member(out, *key);
        array(out, extra(d), num);
    });
}

#[cfg(test)]
mod tests;
