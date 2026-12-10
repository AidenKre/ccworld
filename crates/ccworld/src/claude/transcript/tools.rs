//! Finds the tool calls of an `assistant` line and the tool results of a `user` line: each
//! call's id, tool name and, for a `Read`, a hash of the file it reads; each result's call id
//! and size. Never the input, the result's text or a path.
//!
//! Must not know: which files to read, what a history keeps, pixels.

use ccworld_json::{Value, parse};

use super::line_type;
use super::marks::is_kept_name;
use crate::clock::parse_iso_ms;
use crate::tokens::id_hash;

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

/// The `message.content` items of `type` `kind` in `line`, a line of type `line_kind`, with
/// the line's time. Nothing for another line, a damaged one or one without a time.
fn items(line: &str, line_kind: &str, kind: &str) -> Option<(Vec<Value>, u64)> {
    // Most lines hold no such item, and a cheap look spares parsing them.
    if line_type(line) != Some(line_kind) || !line.contains(kind) {
        return None;
    }
    let v = parse(line).ok()?;
    let ts_ms = parse_iso_ms(v.get("timestamp")?.as_str()?)?;
    let content = v.get_path(&["message", "content"])?.as_array()?;
    let found = content
        .iter()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some(kind))
        .cloned()
        .collect();
    Some((found, ts_ms))
}

/// The tool calls `line` makes: the `tool_use` items of an `assistant` line.
pub fn calls(line: &str) -> Vec<ToolCall> {
    let Some((found, ts_ms)) = items(line, "assistant", "tool_use") else {
        return Vec::new();
    };
    found
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.to_owned();
            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
            let file = (name == READ_TOOL)
                .then(|| item.get_path(&["input", "file_path"])?.as_str())
                .flatten()
                .map(id_hash);
            Some(ToolCall {
                id,
                name: if is_kept_name(name) { name } else { UNKNOWN }.to_owned(),
                file,
                ts_ms,
            })
        })
        .collect()
}

/// The tool results `line` carries: the `tool_result` items of a `user` line.
pub fn results(line: &str) -> Vec<ToolResult> {
    let Some((found, ts_ms)) = items(line, "user", "tool_result") else {
        return Vec::new();
    };
    found
        .iter()
        .filter_map(|item| {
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
        .collect()
}

#[cfg(test)]
mod tests;
