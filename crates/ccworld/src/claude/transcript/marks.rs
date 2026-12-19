//! Finds, in the lines of one transcript, what started the work the requests after it belong
//! to (a person, another session, a finished task), and reads the kind and model of a helper
//! from the meta file beside its transcript. Only kinds and names are taken: never the text
//! of a prompt, a path or a helper's description.
//!
//! Must not know: which files to read, what a history keeps, pixels.

use std::path::Path;

use ccworld_json::{Value, parse};

use super::{is_true, line_type};
use crate::sys::read_capped;

/// The largest meta file read, in bytes. Those looked at are a few hundred.
const MAX_META: u64 = 64 * 1024;

/// What started a run of requests, by the `origin.kind` of the prompt before them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Starter {
    /// `human`: a person typed it.
    User,
    /// `peer` without `handback`: another session asked.
    Session,
    /// `task-notification`, or `peer` with `handback`: a helper or task reported back.
    Task,
    /// Any other kind (`channel`, `coordinator`, one not known yet), or no prompt with an
    /// origin seen before the request in its stream.
    #[default]
    Other,
}

impl Starter {
    /// Every starter, in the order they are kept and printed.
    pub const ALL: [Starter; 4] = [
        Starter::User,
        Starter::Session,
        Starter::Task,
        Starter::Other,
    ];

    /// The name `tokens --json` prints it by.
    pub fn name(self) -> &'static str {
        match self {
            Starter::User => "user",
            Starter::Session => "session",
            Starter::Task => "task",
            Starter::Other => "other",
        }
    }

    /// Its place in [`Starter::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The starter at `index` of [`Starter::ALL`]; `None` past its end.
    pub fn at(index: usize) -> Option<Starter> {
        Starter::ALL.get(index).copied()
    }
}

/// A prompt that starts a run of requests: who sent it and whether it is in the inline
/// sidechain of a session's own file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prompt {
    /// Who sent it.
    pub starter: Starter,
    /// The line says `isSidechain`.
    pub sidechain: bool,
}

/// The prompt `line` marks: a `user` line, or an `attachment` line of type `queued_command`,
/// that carries an `origin` with a `kind`. `None` for every other line, among them the `user`
/// lines that carry tool results and no origin.
pub fn prompt(line: &str) -> Option<Prompt> {
    let kind = line_type(line)?;
    if kind != "user" && kind != "attachment" {
        return None;
    }
    // The key is spelled in the bytes or, escaped, with `\u`, which is the only escape that
    // makes a letter; most tool results have neither and are not worth parsing.
    if !line.contains("origin") && !line.contains("\\u") {
        return None;
    }
    let v = parse(line).ok()?;
    let origin = if kind == "user" {
        v.get("origin")?
    } else {
        let attachment = v.get("attachment")?;
        if attachment.get("type")?.as_str()? != "queued_command" {
            return None;
        }
        v.get("origin").or_else(|| attachment.get("origin"))?
    };
    let starter = match origin.get("kind")?.as_str()? {
        "human" => Starter::User,
        "peer" if origin.get("handback").is_some() => Starter::Task,
        "peer" => Starter::Session,
        "task-notification" => Starter::Task,
        _ => Starter::Other,
    };
    Some(Prompt {
        starter,
        sidechain: is_true(v.get("isSidechain")),
    })
}

/// What the meta file of a helper says of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HelperMeta {
    /// `agentType`, if it is a kept name.
    pub label: Option<String>,
    /// `model`, if it is a kept name.
    pub model: Option<String>,
}

/// The meta file beside the helper transcript `transcript`: `agent-<id>.meta.json` for
/// `agent-<id>.jsonl`. Nothing for a file that is missing, too large or not JSON.
pub fn helper_meta(transcript: &Path) -> HelperMeta {
    let path = transcript.with_extension("meta.json");
    let Ok(Some(text)) = read_capped(&path, MAX_META) else {
        return HelperMeta::default();
    };
    let Ok(v) = parse(&text) else {
        return HelperMeta::default();
    };
    let name = |key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .filter(|n| is_kept_name(n))
            .map(str::to_owned)
    };
    HelperMeta {
        label: name("agentType"),
        model: name("model"),
    }
}

/// Whether `name` is kept as a helper's label, a model or a tool: 1 to 64 bytes of ASCII
/// letters, digits and `._:@/-`. Any other is counted as `unknown`.
pub fn is_kept_name(name: &str) -> bool {
    super::usage::is_model_name(name)
}

#[cfg(test)]
mod tests;
