//! The members of a `tokens --json` row that say where its requests went (docs/decisions/0092):
//! `helpers`, `context`, `started_by`, `tools` and `repeat_reads`, from the [`Spend`] summed over the row's window.
//!
//! Must not know: how the window was chosen, how the spend was counted or summed.

use ccworld_json::Value;

use crate::claude::transcript::marks::Starter;
use crate::tokens::Counts;
use crate::tokens::spend::{HelperUse, MORE, Spend};

/// The row's `helpers`, `context`, `started_by`, `tools` and `repeat_reads` members, in that
/// order.
pub(super) fn members(spend: &Spend) -> Vec<(String, Value)> {
    let mut helpers: Vec<(&String, &HelperUse)> = spend.helpers.iter().collect();
    // The helpers past the cap last, then the largest first, so that a reader taking the
    // first few sees the ones that cost most.
    helpers.sort_by(|a, b| {
        let size = |h: &HelperUse| tokens(&h.counts);
        (a.0 == MORE)
            .cmp(&(b.0 == MORE))
            .then(size(b.1).cmp(&size(a.1)))
            .then(a.1.label.cmp(&b.1.label))
            .then(a.0.cmp(b.0))
    });
    let helpers = helpers.into_iter().map(|(_, h)| {
        let mut fields = vec![
            field("label", h.label.as_str().into()),
            field("model", h.model.as_str().into()),
        ];
        fields.extend(kinds(&h.counts));
        fields.push(field("requests", h.requests.into()));
        Value::Object(fields)
    });
    let names = ["under_50k", "from_50k", "from_100k", "over_150k"];
    let mut context: Vec<(String, Value)> = names
        .iter()
        .zip(spend.context)
        .map(|(name, n)| field(name, n.into()))
        .collect();
    context.push(field("largest", spend.largest.into()));
    let started = Starter::ALL.iter().map(|s| {
        let u = &spend.started_by[s.index()];
        let mut fields = vec![field("requests", u.requests.into())];
        fields.extend(kinds(&u.counts));
        field(s.name(), Value::Object(fields))
    });
    let tools = spend.tools.iter().map(|(name, t)| {
        let fields = vec![
            field("calls", t.calls.into()),
            field("result_tokens", t.result_tokens.into()),
            field("large_results", t.large_results.into()),
        ];
        (name.clone(), Value::Object(fields))
    });
    vec![
        field("helpers", Value::Array(helpers.collect())),
        field("context", Value::Object(context)),
        field("started_by", Value::Object(started.collect())),
        field("tools", Value::Object(tools.collect())),
        field("repeat_reads", spend.repeat_reads.into()),
    ]
}

fn field(key: &str, value: Value) -> (String, Value) {
    (key.to_owned(), value)
}

fn kinds(c: &Counts) -> [(String, Value); 4] {
    [
        field("input", c.input.into()),
        field("cache_write", c.cache_write.into()),
        field("cache_read", c.cache_read.into()),
        field("output", c.output.into()),
    ]
}

fn tokens(c: &Counts) -> u64 {
    [c.input, c.cache_write, c.cache_read, c.output]
        .into_iter()
        .fold(0, u64::saturating_add)
}

#[cfg(test)]
mod tests;
