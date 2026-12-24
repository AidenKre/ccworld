//! Reads the JSON a Claude Code hook receives and keeps small cleaned fields,
//! and the transcript path exactly as sent or not at all.
//!
//! Must not know: state rules, pixels.

use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use ccworld_json::{Value, parse};

use crate::claude::repo::place_of;
use crate::events::name::HookEvent;
use crate::events::{EventLine, MAX_TRANSCRIPT, is_token, valid_session_id};
use crate::paths::fnv1a;
use crate::text::clean;

/// The `source` of a prompt that another session sent.
pub const PEER_SOURCE: &str = "peer";

/// Whether `text` is JSON the parser accepts, whatever it says.
#[must_use]
pub fn is_json(text: &str) -> bool {
    parse(text).is_ok()
}

/// Turns one hook payload into the line ccworld stores, stamped `now_ms`.
///
/// `None` if `text` is not a JSON object with a string `hook_event_name` that is not empty
/// once cleaned and a `session_id` that passes [`valid_session_id`]. Large bodies (the
/// prompt, `tool_input`, `last_assistant_message`, `compact_summary`) are never kept: only
/// [`summarize_tool`]'s line, or a notification's `message`, or a failure's
/// `error_details`, becomes `detail`. A `UserPromptSubmit` whose prompt is a message from
/// another session is given `source` [`PEER_SOURCE`], with the sender's name as `detail` and
/// its mode as `note`; the message itself is not kept. Every string kept has been through
/// [`clean`] except `transcript_path`, which is kept exactly as sent (emoji and combining marks
/// included) or dropped when it holds a control character or has more than [`MAX_TRANSCRIPT`]
/// chars; it names a file, so it is never altered or cut, and never drawn.
#[must_use]
pub fn event_from_hook_json(text: &str, now_ms: u64) -> Option<EventLine> {
    let root = parse(text).ok()?;
    let event = clean(root.get("hook_event_name")?.as_str()?);
    let session_id = root.get("session_id")?.as_str()?;
    if event.is_empty() || !valid_session_id(session_id) {
        return None;
    }
    let s = |key: &str| root.get(key).and_then(Value::as_str).map(clean);
    let tool = s("tool_name");
    let summary = tool
        .as_deref()
        .zip(root.get("tool_input"))
        .and_then(|(tool, input)| summarize_tool(tool, input));
    let tasks = root
        .get("background_tasks")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let mut line = EventLine {
        ts_ms: now_ms,
        seq: 0,
        event: event.as_str().into(),
        session_id: session_id.to_string(),
        agent_id: s("agent_id"),
        tool,
        tool_use_id: s("tool_use_id"),
        detail: summary
            .or_else(|| s("message"))
            .or_else(|| s("error_details")),
        note: s("notification_type"),
        error: s("error"),
        source: s("source").or_else(|| s("reason")).or_else(|| s("trigger")),
        background_tasks: count(tasks.len()),
        background_jobs: count(tasks.iter().filter(|task| is_job(task)).count()),
        transcript_path: root
            .get("transcript_path")
            .and_then(Value::as_str)
            .filter(|path| {
                path.chars().count() <= MAX_TRANSCRIPT && !path.chars().any(char::is_control)
            })
            .map(str::to_string),
        file: None,
        place: None,
    };
    if line.event == HookEvent::PostToolUse {
        (line.file, line.place) = edited(&root).unwrap_or_default();
    }
    let peer = (line.event == HookEvent::UserPromptSubmit)
        .then(|| root.get("prompt").and_then(Value::as_str))
        .flatten()
        .and_then(peer_sender);
    if let Some(sender) = peer {
        line.source = Some(PEER_SOURCE.to_string());
        line.detail = sender.name;
        line.note = sender.mode;
    }
    Some(line)
}

/// The `type`s of a background task that is an agent (code.claude.com/docs/en/hooks, Stop
/// input).
const AGENT_TASKS: [&str; 4] = ["subagent", "teammate", "workflow", "cloud session"];

/// Whether a background task is known not to be an agent. One with no `type` is taken for an
/// agent, which asks nothing of the person.
fn is_job(task: &Value) -> bool {
    let kind = task.get("type").and_then(Value::as_str);
    kind.is_some_and(|kind| !AGENT_TASKS.contains(&kind))
}

/// A count as a `u32`, saturating.
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The hashes of the file an edit tool changed, as ([`EventLine::file`], [`EventLine::place`]);
/// `None` for any other tool, or without an absolute path. A relative path is taken from the
/// payload's `cwd`. A file in a repository is hashed with the links above it resolved, so two
/// sessions that reach it by different names agree.
fn edited(root: &Value) -> Option<(Option<u64>, Option<u64>)> {
    let tool = root.get("tool_name")?.as_str()?;
    if !matches!(tool, "Edit" | "Write" | "MultiEdit" | "NotebookEdit") {
        return None;
    }
    let input = root.get("tool_input")?;
    let field = |key: &str| input.get(key).and_then(Value::as_str);
    let named = field("file_path").or_else(|| field("notebook_path"))?;
    let cwd = root.get("cwd").and_then(Value::as_str).unwrap_or("");
    let path = plain(&Path::new(cwd).join(named));
    if named.is_empty() || !path.is_absolute() {
        return None;
    }
    let hash = |path: &Path| fnv1a(path.as_os_str().as_bytes());
    let Some(found) = place_of(&path) else {
        return Some((Some(hash(&path)), None));
    };
    // No path holds a NUL, so it parts the two without ambiguity.
    let mut place = found.main.into_os_string();
    place.push("\0");
    place.push(&found.inside);
    Some((
        Some(hash(&found.copy.join(&found.inside))),
        Some(hash(Path::new(&place))),
    ))
}

/// `path` without its `.` and `..` parts, by the names alone.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// Who sent a message that arrived as a prompt.
struct Sender {
    name: Option<String>,
    mode: Option<String>,
}

/// The sender, if `prompt` is wrapped as Claude Code wraps another session's message:
/// `<cross-session-message from-name=".." from-mode="..">`, the text, and the closing tag.
/// A prompt that only mentions the tag is not one.
fn peer_sender(prompt: &str) -> Option<Sender> {
    let rest = prompt.strip_prefix("<cross-session-message")?;
    if !rest.starts_with([' ', '\t', '>'])
        || !prompt.trim_end().ends_with("</cross-session-message>")
    {
        return None;
    }
    // No value holds a `>`, so the opening tag ends at the first one and the text, which may
    // look like attributes, is never searched.
    let (tag, _) = rest.split_once('>')?;
    if tag.contains('\n') {
        return None;
    }
    let value = |name: &str| {
        let (_, after) = tag.split_once(&format!(" {name}=\""))?;
        let (value, _) = after.split_once('"')?;
        Some(clean(value)).filter(|value| !value.is_empty())
    };
    Some(Sender {
        name: value("from-name"),
        mode: value("from-mode"),
    })
}

/// One short cleaned line saying what a call of `tool` with `input` does, or `None` for a
/// tool without one or an input missing the field.
///
/// Bash: the first non-blank line of `command`. Edit, Write, Read, `MultiEdit`, `NotebookEdit`: the
/// file name of `file_path` or `notebook_path`. Glob, Grep: `pattern`. `WebFetch`: `url`.
/// `WebSearch`: `query`. Task, Agent: `description`. `AskUserQuestion`: the first question.
#[must_use]
pub fn summarize_tool(tool: &str, input: &Value) -> Option<String> {
    let field = |key: &str| input.get(key).and_then(Value::as_str);
    let text = match tool {
        "Bash" => field("command")?
            .lines()
            .find(|line| !line.trim().is_empty())?,
        "Edit" | "Write" | "Read" | "MultiEdit" | "NotebookEdit" => {
            let path = field("file_path").or_else(|| field("notebook_path"))?;
            Path::new(path).file_name()?.to_str()?
        }
        "Glob" | "Grep" => field("pattern")?,
        "WebFetch" => field("url")?,
        "WebSearch" => field("query")?,
        "Task" | "Agent" => field("description")?,
        "AskUserQuestion" => input
            .get("questions")?
            .as_array()?
            .first()?
            .get("question")?
            .as_str()?,
        _ => return None,
    };
    Some(clean(text))
}

/// Finds `hook_event_name` and `session_id` in the first bytes of a payload too large to
/// parse, as `(event, session)`.
///
/// A plain scan for the first `"key":"value"` of each (spaces allowed after the colon); both
/// values must be tokens ([`is_token`]) and the session must pass [`valid_session_id`].
/// Inside a JSON string every quote is escaped, so a key quoted in a prompt never matches.
#[must_use]
pub fn scan_header(prefix: &[u8]) -> Option<(String, String)> {
    let event = scan_value(prefix, "hook_event_name").filter(|e| is_token(e))?;
    let session = scan_value(prefix, "session_id").filter(|s| valid_session_id(s))?;
    Some((event, session))
}

/// Finds the top-level `agent_id` in the first bytes of a payload too large to parse, by the
/// same scan as [`scan_header`]; it must be a token ([`is_token`]).
///
/// Only a match before `hook_event_name` counts: Claude Code sends `agent_id` ahead of it,
/// and a later one may belong to a nested object such as `tool_input`.
#[must_use]
pub fn scan_agent_id(prefix: &[u8]) -> Option<String> {
    let (event_at, _) = find_key(prefix, "hook_event_name")?;
    scan_value(prefix.get(..event_at)?, "agent_id").filter(|a| is_token(a))
}

/// Where the first `"key":` in `bytes` starts, and where it ends.
fn find_key(bytes: &[u8], key: &str) -> Option<(usize, usize)> {
    let needle = format!("\"{key}\":");
    let at = bytes
        .windows(needle.len())
        .position(|w| w == needle.as_bytes())?;
    Some((at, at + needle.len()))
}

/// The string after the first `"key":` in `bytes`, up to the next quote.
fn scan_value(bytes: &[u8], key: &str) -> Option<String> {
    let (_, after) = find_key(bytes, key)?;
    let rest = bytes.get(after..)?;
    let rest = rest.get(rest.iter().position(|b| !b" \t\r\n".contains(b))?..)?;
    let rest = rest.strip_prefix(b"\"")?;
    let end = rest.iter().position(|&b| b == b'"')?;
    let value = std::str::from_utf8(rest.get(..end)?).ok()?;
    Some(value.to_string())
}

#[cfg(test)]
mod tests;
