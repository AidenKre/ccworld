//! What the keeper's hooks read from Claude Code and print back to it: the send a payload
//! describes, the answer that allows one, and the context given with a prompt.
//!
//! Must not know: the state directory, which approvals count, or how a session's state is
//! found. No message text is returned from anything read here.

use std::path::Path;

use ccworld_json::Value;
use ccworld_json::write::quote;

use super::settings_gen::SEND_TOOL;
use crate::events::{is_token, valid_session_id};
use crate::text::{clean, truncate};

/// The answer to a `PermissionRequest` that lets the call run without a prompt.
pub const ALLOW: &str = r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#;

/// The printed status line, newline included, is at most this many characters: a hook's context
/// is cut at about 10,000 (docs/decisions/0025).
pub const MAX_STATUS_CHARS: usize = 8_000;

/// The most characters [`usage_note`] takes, so that the status line, which has its own limit,
/// is never cut to make room for it.
pub const MAX_NOTE_CHARS: usize = 1_000;

/// The most characters of context [`prompt_context`] passes on: under 9,000, well inside the
/// 10,000 or so at which Claude Code cuts (docs/decisions/0025). The status line and the
/// usage note each fit in their own part of it.
pub const MAX_CONTEXT_CHARS: usize = MAX_STATUS_CHARS + MAX_NOTE_CHARS - 1;

/// The most cells kept of a target; Claude Code takes no longer one.
const MAX_TARGET: usize = 300;

/// A message the keeper sent: whom to, and Claude Code's id for it. Never its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Send {
    /// The address it was sent to, usually a session's name, cleaned, without a trailing
    /// ` [ref]` or trailing spaces (docs/decisions/0069). When the name before the ref cleans to
    /// nothing, the whole address, ref included, is the target and there is no ref.
    pub target: String,
    /// The ref cut from the end of the address, which picks one of several sessions of one
    /// name.
    pub reference: Option<String>,
    /// The message's id, if the result named one.
    pub msg_id: Option<String>,
}

/// Whether the payload is about a call of `SendMessage`. Anything unreadable is no.
#[must_use]
pub fn is_send(payload: &str) -> bool {
    send_call(payload).is_some()
}

/// What a `PostToolUse` payload says was sent: `None` unless it is a `SendMessage` with a
/// target whose result does not say it failed.
///
/// The id is looked for as `tool_response.msg_id` and kept only if it is a token
/// ([`is_token`]), so that no other text can take its place.
#[must_use]
pub fn sent(payload: &str) -> Option<Send> {
    let call = send_call(payload)?;
    let response = call.get("tool_response");
    let member = |key: &str| response.and_then(|r| r.get(key));
    if member("success").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let to = call.get("tool_input")?.get("to")?.as_str()?;
    let (name, reference) = split_ref(to);
    let named = clean(name);
    // A name that cleans to nothing would lose the send; `to` whole still says where it went.
    let (target, reference) = if named.trim().is_empty() {
        (clean(to), None)
    } else {
        (named, reference)
    };
    let target = truncate(target.trim_end(), MAX_TARGET);
    if target.is_empty() {
        return None;
    }
    let msg_id = member("msg_id")
        .and_then(Value::as_str)
        .filter(|id| is_token(id))
        .map(str::to_string);
    Some(Send {
        target,
        reference: reference.map(str::to_string),
        msg_id,
    })
}

/// `to` split into the name and a trailing ` [ref]`, the form Claude Code takes to pick one of
/// several sessions of one name (docs/decisions/0069). Split only when the brackets end `to`,
/// follow a space, hold a token ([`is_token`]) and leave a name of more than spaces; any other
/// `to` is all name. A name that itself ends in a space and a bracketed token is split too.
fn split_ref(to: &str) -> (&str, Option<&str>) {
    to.strip_suffix(']')
        .and_then(|inner| inner.rsplit_once(" ["))
        .filter(|(name, r)| is_token(r) && !name.trim().is_empty())
        .map_or((to, None), |(name, r)| (name, Some(r)))
}

/// The id of the session a hook's payload comes from, if it is one ([`valid_session_id`]).
#[must_use]
pub fn session_id(payload: &str) -> Option<String> {
    let root = ccworld_json::parse(payload).ok()?;
    let id = root.get("session_id")?.as_str()?;
    valid_session_id(id).then(|| id.to_owned())
}

/// The sentence that tells the keeper where ccworld's token usage summary is, so that a keeper
/// whose instructions predate it can still be asked about token use. `None` when `file` is not
/// plain printable text or the sentence would pass [`MAX_NOTE_CHARS`]: a path that had to be
/// cleaned would name a file that is not there.
#[must_use]
pub fn usage_note(file: &Path) -> Option<String> {
    let path = file.to_str().filter(|p| clean(p) == *p)?;
    let note = format!(
        "ccworld's token usage summary, just refreshed, is the file {path}. When you are asked \
         about token use, usage or the size of transcripts, you may read that one file."
    );
    (note.chars().count() < MAX_NOTE_CHARS).then_some(note)
}

/// The answer to a `UserPromptSubmit` that adds `text` to what the model reads, cut to
/// [`MAX_CONTEXT_CHARS`] characters. One line of JSON, however long `text` was.
#[must_use]
pub fn prompt_context(text: &str) -> String {
    let kept: String = text.chars().take(MAX_CONTEXT_CHARS).collect();
    format!(
        r#"{{"hookSpecificOutput":{{"hookEventName":"UserPromptSubmit","additionalContext":{}}}}}"#,
        quote(&kept)
    )
}

/// The payload, if it parses and names `SendMessage` as its tool.
fn send_call(payload: &str) -> Option<Value> {
    ccworld_json::parse(payload)
        .ok()
        .filter(|root| root.get("tool_name").and_then(Value::as_str) == Some(SEND_TOOL))
}

#[cfg(test)]
mod tests;
