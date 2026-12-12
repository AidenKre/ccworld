//! Hand-written OTLP JSON and a store in a scratch directory, for the tests of this module.
//! Every value is invented; the dropped email carries the value `fake-email-value`.

use super::http::{Limits, handle};
use super::store::{FILE, Store};
use crate::testutil::{PATIENCE, TempDir, watched};
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

/// A store in a fresh directory under `dir`, and the path of its file.
///
/// # Panics
///
/// If the directory cannot be made.
pub fn open_store(dir: &TempDir) -> (Store, PathBuf) {
    let uid = std::fs::metadata(dir.path()).unwrap().uid();
    let telemetry = dir.path().join("state/telemetry");
    (Store::open(&telemetry, uid).unwrap(), telemetry.join(FILE))
}

/// `handle` on a thread of its own, with `stream` and `store` handed back when it returns. A
/// request loop that never ends (a read that stops using up input) fails the test after
/// `PATIENCE` and does not hold it, and a mutation run with it, until a timeout.
///
/// # Panics
///
/// If `handle` panics or has not returned in time.
pub fn handle_within<S: Read + Write + Send + 'static>(
    mut stream: S,
    limits: &Limits,
    mut store: Store,
) -> (S, Store) {
    let limits = *limits;
    watched(move || {
        handle(&mut stream, &limits, &mut store);
        (stream, store)
    })
    .finish(PATIENCE)
}

/// The lines of the file at `path`.
///
/// # Panics
///
/// If it cannot be read.
pub fn lines_of(path: &std::path::Path) -> Vec<String> {
    crate::testutil::read(path)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

/// An attribute with a text value.
pub fn text(key: &str, value: &str) -> String {
    format!(r#"{{"key":"{key}","value":{{"stringValue":"{value}"}}}}"#)
}

/// An attribute whose value is given as the JSON of an `AnyValue`.
pub fn any(key: &str, value: &str) -> String {
    format!(r#"{{"key":"{key}","value":{value}}}"#)
}

/// A whole-number attribute written the way OTLP JSON writes a 64-bit integer, as a string.
pub fn int(key: &str, n: u64) -> String {
    any(key, &format!(r#"{{"intValue":"{n}"}}"#))
}

/// The attributes of an `api_request` that are kept, for the request `id`.
pub fn kept(id: &str) -> Vec<String> {
    vec![
        text("event.name", "claude_code.api_request"),
        text("session.id", "sess-1"),
        text("request_id", id),
        text("model", "model-a"),
        text("query_source", "main"),
        text("agent.name", "agent-x"),
        text("skill.name", "skill-y"),
        text("agent_id", "a-1"),
        text("parent_agent_id", "p-1"),
        text("speed", "fast"),
        text("effort", "high"),
        int("input_tokens", 11),
        int("output_tokens", 22),
        int("cache_read_tokens", 33),
        int("cache_creation_tokens", 44),
        int("cache_creation_5m_tokens", 55),
        int("cache_creation_1h_tokens", 66),
        int("cost_usd_micros", 777),
    ]
}

/// Attributes the collector must never write.
pub fn dropped() -> Vec<String> {
    vec![
        text("user.email", "fake-email-value"),
        text("user.id", "uid-fake"),
        text("user.account_uuid", "acct-uuid-fake"),
        text("user.account_id", "acct-id-fake"),
        text("organization.id", "org-fake"),
        text("host.name", "host-fake"),
        text("host.arch", "arch-fake"),
        text("workspace.host_paths", "paths-fake"),
        text("prompt", "prompt-fake-text"),
        text("tool_input", "tool-fake-text"),
        text("terminal.type", "terminal-fake"),
    ]
}

/// The line `kept("req-1")` makes.
pub const KEPT_LINE: &str = concat!(
    r#"{"ts":1700000000123,"session.id":"sess-1","request_id":"req-1","model":"model-a","#,
    r#""query_source":"main","agent.name":"agent-x","skill.name":"skill-y","agent_id":"a-1","#,
    r#""parent_agent_id":"p-1","speed":"fast","effort":"high","input_tokens":11,"#,
    r#""output_tokens":22,"cache_read_tokens":33,"cache_creation_tokens":44,"#,
    r#""cache_creation_5m_tokens":55,"cache_creation_1h_tokens":66,"cost_usd_micros":777}"#
);

/// A log record with these attributes, stamped 1700000000123456789 ns.
pub fn record(attributes: &[String]) -> String {
    format!(
        r#"{{"timeUnixNano":"1700000000123456789","severityNumber":9,"attributes":[{}]}}"#,
        attributes.join(",")
    )
}

/// An export body with these log records in one scope of one resource, which carries `job`
/// when given.
pub fn body(job: Option<&str>, records: &[String]) -> String {
    let resource = job.map_or_else(
        || {
            r#"{"attributes":[{"key":"service.name","value":{"stringValue":"fake-service"}}]}"#
                .to_string()
        },
        |job| {
            format!(
                r#"{{"attributes":[{},{}]}}"#,
                text("service.name", "fake-service"),
                text("job", job)
            )
        },
    );
    format!(
        r#"{{"resourceLogs":[{{"resource":{resource},"scopeLogs":[{{"scope":{{"name":"fake-scope"}},"logRecords":[{}]}}],"schemaUrl":"fake"}}]}}"#,
        records.join(",")
    )
}

/// A complete export body: one `api_request` for `id` with the kept and the dropped
/// attributes.
pub fn api_request_body(id: &str) -> String {
    let mut attributes = kept(id);
    attributes.extend(dropped());
    body(Some("job-a"), &[record(&attributes)])
}
