//! Finds the tool calls of an `assistant` line and the tool results of a `user` line: each
//! call's id, tool name and, for a `Read`, a hash of the file it reads; each result's call id
//! and size. Never the input, the result's text or a path.
//!
//! Must not know: which files to read, what a history keeps, pixels.

use ccworld_json::{Value, parse};

use super::line_type;
use super::marks::is_kept_name;
use crate::clock::parse_iso_ms;
use crate::paths::fnv1a;

/// The tool whose repeated calls on one file are counted.
pub const READ_TOOL: &str = "Read";

/// What a tool name that is not kept is shown as.
const UNKNOWN: &str = "unknown";

/// One tool call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
    /// The call's `id`, which its result names.
    pub id: String,
    /// The tool's name if it is a kept name, else `unknown`.
    pub name: String,
    /// For a `Read`, the hash of its `file_path`.
    pub file: Option<u64>,
    /// When the line was written, in milliseconds since the epoch.
    pub ts_ms: u64,
}

/// One tool result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolResult {
    /// The `tool_use_id` of the call it answers.
    pub id: String,
    /// Its size in bytes: of the text, or of the content as compact JSON when it is not one
    /// string.
    pub bytes: u64,
    /// When the line was written, in milliseconds since the epoch.
    pub ts_ms: u64,
}

/// What `keep` makes of each `message.content` item of `type` `kind` in `line`, a line of type
/// `line_kind`, given the line's time. Nothing for another line, a damaged one or one without
/// a time. The items are looked at where they are, so that a result's whole content is not
/// copied to be measured.
fn items<T>(
    line: &str,
    line_kind: &str,
    kind: &str,
    keep: impl Fn(&Value, u64) -> Option<T>,
) -> Vec<T> {
    // Most lines hold no such item, and a cheap look spares parsing them.
    if line_type(line) != Some(line_kind) || !line.contains(kind) {
        return Vec::new();
    }
    let Ok(v) = parse(line) else {
        return Vec::new();
    };
    let found = v
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(parse_iso_ms)
        .zip(
            v.get_path(&["message", "content"])
                .and_then(Value::as_array),
        );
    let Some((ts_ms, content)) = found else {
        return Vec::new();
    };
    content
        .iter()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some(kind))
        .filter_map(|item| keep(item, ts_ms))
        .collect()
}

/// The tool calls `line` makes: the `tool_use` items of an `assistant` line.
pub fn calls(line: &str) -> Vec<ToolCall> {
    items(line, "assistant", "tool_use", |item, ts_ms| {
        let id = item.get("id")?.as_str()?.to_owned();
        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
        let file = (name == READ_TOOL)
            .then(|| item.get_path(&["input", "file_path"])?.as_str())
            .flatten()
            .map(|path| fnv1a(path.as_bytes()));
        Some(ToolCall {
            id,
            name: if is_kept_name(name) { name } else { UNKNOWN }.to_owned(),
            file,
            ts_ms,
        })
    })
}

/// The tool results `line` carries: the `tool_result` items of a `user` line.
pub fn results(line: &str) -> Vec<ToolResult> {
    items(line, "user", "tool_result", |item, ts_ms| {
        let id = item.get("tool_use_id")?.as_str()?.to_owned();
        let bytes = match item.get("content") {
            None => 0,
            Some(Value::String(text)) => text.len(),
            Some(other) => other.to_compact().len(),
        };
        Some(ToolResult {
            id,
            bytes: u64::try_from(bytes).unwrap_or(u64::MAX),
            ts_ms,
        })
    })
}

#[cfg(test)]
mod tests;
