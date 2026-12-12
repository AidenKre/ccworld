//! Reads an OTLP JSON log export (`POST /v1/logs`) and keeps, of each `api_request` event,
//! only the allowlisted fields. The allowlist is the only way a field gets into a line: no
//! attribute is copied and then removed, so a new attribute Claude Code adds is dropped until
//! someone names it here.
//!
//! Must not know: sockets, files, what the numbers are used for.

use ccworld_json::{Value, parse};

/// The event this collector keeps, as Claude Code's monitoring page names it.
const EVENT: &str = "claude_code.api_request";

/// The same event without the product prefix, which `event.name` carries in some versions.
const EVENT_SHORT: &str = "api_request";

/// The longest text value kept; a longer one is left out, not cut, so a kept value is always
/// whole. Ids and model names are far shorter.
const MAX_TEXT: usize = 256;

/// The longest `job` kept.
const MAX_JOB: usize = 128;

/// How an attribute's value is read.
#[derive(Clone, Copy)]
enum Kind {
    /// `stringValue`.
    Text,
    /// A whole, non-negative number.
    Whole,
}

/// The attributes written, in the order written. `ts` and `job` do not come from the record's
/// own attributes and are added around these.
const FIELDS: [(&str, Kind); 17] = [
    ("session.id", Kind::Text),
    ("request_id", Kind::Text),
    ("model", Kind::Text),
    ("query_source", Kind::Text),
    ("agent.name", Kind::Text),
    ("skill.name", Kind::Text),
    ("agent_id", Kind::Text),
    ("parent_agent_id", Kind::Text),
    ("speed", Kind::Text),
    ("effort", Kind::Text),
    ("input_tokens", Kind::Whole),
    ("output_tokens", Kind::Whole),
    ("cache_read_tokens", Kind::Whole),
    ("cache_creation_tokens", Kind::Whole),
    ("cache_creation_5m_tokens", Kind::Whole),
    ("cache_creation_1h_tokens", Kind::Whole),
    ("cost_usd_micros", Kind::Whole),
];

/// One `api_request` event, ready to be written.
#[derive(Debug, PartialEq, Eq)]
pub struct Record {
    /// Its `request_id`, if it had a non-empty one: what a repeated event is told by.
    pub request_id: Option<String>,
    /// The line to write, a compact JSON object with no newline.
    pub line: String,
}

/// The body is not an OTLP JSON export: not UTF-8, not JSON, or not shaped like one.
#[derive(Debug, PartialEq, Eq)]
pub struct Malformed;

/// The `api_request` events of one export body, in order. Other events, unknown fields and
/// records that are not objects are skipped; a body that is not a JSON object, or whose
/// `resourceLogs` is not an array, is `Malformed`, and then nothing is kept.
pub fn records(body: &[u8]) -> Result<Vec<Record>, Malformed> {
    let text = std::str::from_utf8(body).map_err(|_| Malformed)?;
    let root = parse(text).map_err(|_| Malformed)?;
    if root.as_object().is_none() {
        return Err(Malformed);
    }
    let Some(resources) = root.get("resourceLogs") else {
        return Ok(Vec::new());
    };
    let resources = resources.as_array().ok_or(Malformed)?;
    let mut kept = Vec::new();
    for resource in resources {
        let attributes = list(resource.get_path(&["resource", "attributes"]));
        let job = find(attributes, "job")
            .and_then(text_of)
            .filter(|job| job.len() <= MAX_JOB);
        for scope in list(resource.get("scopeLogs")) {
            for record in list(scope.get("logRecords")) {
                if let Some(event) = event(record, job) {
                    kept.push(event);
                }
            }
        }
    }
    Ok(kept)
}

/// The items of a JSON array, or none for anything else.
fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).unwrap_or(&[])
}

/// The `value` of the attribute named `key`, the first if there are several.
fn find<'a>(attributes: &'a [Value], key: &str) -> Option<&'a Value> {
    attributes
        .iter()
        .find(|a| a.get("key").and_then(Value::as_str) == Some(key))
        .and_then(|a| a.get("value"))
}

/// The text of an OTLP `AnyValue`.
fn text_of(any: &Value) -> Option<&str> {
    any.get("stringValue").and_then(Value::as_str)
}

/// A whole number written as a JSON string (as OTLP JSON writes 64-bit integers) or as a
/// JSON number.
fn count(value: &Value) -> Option<u64> {
    match value {
        Value::String(digits) => digits.parse().ok(),
        number => number.as_u64(),
    }
}

/// A whole number from an `AnyValue`: `intValue` as a string or a number, a whole
/// `doubleValue`, or digits in a `stringValue`, so all of them give the same line.
fn whole(any: &Value) -> Option<u64> {
    ["intValue", "doubleValue", "stringValue"]
        .iter()
        .find_map(|form| any.get(form).and_then(count))
}

/// Whether the record is an `api_request`. Its `eventName` decides when it has a non-empty
/// one: a record that names another event is never rescued by what its body or attributes
/// say. Without one, its body text or its `event.name` attribute decides.
fn is_api_request(record: &Value, attributes: &[Value]) -> bool {
    let named = |name: Option<&str>| matches!(name, Some(EVENT | EVENT_SHORT));
    match record
        .get("eventName")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
    {
        Some(name) => named(Some(name)),
        None => {
            named(record.get("body").and_then(text_of))
                || named(find(attributes, "event.name").and_then(text_of))
        }
    }
}

/// The line for one log record, or `None` when it is another event.
fn event(record: &Value, job: Option<&str>) -> Option<Record> {
    let attributes = list(record.get("attributes"));
    if !is_api_request(record, attributes) {
        return None;
    }
    let mut members: Vec<(String, Value)> = Vec::new();
    let nanos = ["timeUnixNano", "observedTimeUnixNano"]
        .iter()
        .find_map(|name| record.get(name).and_then(count).filter(|n| *n > 0));
    if let Some(nanos) = nanos {
        members.push(("ts".to_string(), Value::from(nanos / 1_000_000)));
    }
    for (name, kind) in FIELDS {
        let Some(any) = find(attributes, name) else {
            continue;
        };
        let value = match kind {
            Kind::Text => text_of(any)
                .filter(|text| text.len() <= MAX_TEXT)
                .map(Value::from),
            Kind::Whole => whole(any).map(Value::from),
        };
        if let Some(value) = value {
            members.push((name.to_string(), value));
        }
    }
    if let Some(job) = job {
        members.push(("job".to_string(), Value::from(job)));
    }
    let request_id = members
        .iter()
        .find(|(name, _)| name == "request_id")
        .and_then(|(_, value)| value.as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_string);
    Some(Record {
        request_id,
        line: Value::Object(members).to_compact(),
    })
}

#[cfg(test)]
mod tests;
