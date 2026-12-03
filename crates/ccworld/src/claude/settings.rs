//! Edits Claude Code's `settings.json` value: adds ccworld's hooks and status-line wrapper,
//! removes exactly what it added, and says whether the hooks are installed. All of it is pure
//! on a parsed value; reading is capped and writing happens elsewhere.
//!
//! Must not know: state rules, pixels, how the file is written or backed up.

use ccworld_json::Value;
use std::path::Path;

/// The events ccworld listens to, each with the matcher it needs (`None` for all).
pub const HOOK_EVENTS: [(&str, Option<&str>); 14] = [
    ("SessionStart", None),
    ("SessionEnd", None),
    ("UserPromptSubmit", None),
    ("PermissionRequest", None),
    ("Notification", None),
    ("Stop", None),
    ("StopFailure", None),
    ("SubagentStart", None),
    ("SubagentStop", None),
    ("PreCompact", None),
    ("PostCompact", None),
    ("PostToolUse", None),
    ("PostToolUseFailure", None),
    ("PreToolUse", Some("AskUserQuestion|ExitPlanMode")),
];

/// Seconds a hook may run; Claude Code's default of 600 would let a wedged hook live.
pub const HOOK_TIMEOUT_S: u64 = 10;

/// The most bytes of a settings file that are read.
pub const MAX_SETTINGS: u64 = 1024 * 1024;

/// `exe` as text if it is safe to put in a hook command, else the reason it is not.
pub fn valid_exe(exe: &Path) -> Result<&str, String> {
    let text = exe.to_str().ok_or("the path of ccworld is not UTF-8")?;
    if text.is_empty() {
        return Err("the path of ccworld is empty".to_string());
    }
    if text.chars().any(|c| c == '\'' || c.is_control()) {
        return Err("the path of ccworld holds a quote or a control character".to_string());
    }
    Ok(text)
}

/// `s` as one POSIX shell word in single quotes.
pub fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The one word `s` stands for in a POSIX shell (quotes and backslashes undone); `None` if it
/// is not exactly one word.
pub fn shell_unquote(s: &str) -> Option<String> {
    let (word, rest) = next_word(s)?;
    rest.trim().is_empty().then_some(word)
}

/// The first word of `s` and what follows it; `None` if there is none or a quote is open.
fn next_word(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    if s.is_empty() {
        return None;
    }
    let (mut word, mut quoted, mut escaped) = (String::new(), false, false);
    for (i, c) in s.char_indices() {
        if escaped {
            word.push(c);
            escaped = false;
        } else if quoted {
            if c == '\'' {
                quoted = false;
            } else {
                word.push(c);
            }
        } else if c == '\'' {
            quoted = true;
        } else if c == '\\' {
            escaped = true;
        } else if c.is_whitespace() {
            return Some((word, s.get(i..)?));
        } else {
            word.push(c);
        }
    }
    (!quoted && !escaped).then_some((word, ""))
}

fn split_words(cmd: &str) -> Option<Vec<String>> {
    let (mut words, mut rest) = (Vec::new(), cmd);
    while !rest.trim().is_empty() {
        let (word, tail) = next_word(rest)?;
        words.push(word);
        rest = tail;
    }
    Some(words)
}

/// The command a hook entry runs.
pub fn hook_command(exe: &str) -> String {
    format!("{} hook", shell_quote(exe))
}

/// The command for the status line: ccworld alone, or wrapping `original` as one argument.
pub fn statusline_command(exe: &str, original: Option<&str>) -> String {
    let head = format!("{} statusline", shell_quote(exe));
    match original {
        Some(original) => format!("{head} -- {}", shell_quote(original)),
        None => head,
    }
}

fn words_are_ours(words: &[String], sub: &str) -> bool {
    let named = words
        .first()
        .is_some_and(|w| Path::new(w).file_name().is_some_and(|n| n == "ccworld"));
    named && words.get(1).is_some_and(|w| w == sub)
}

/// True if `cmd` runs a program named `ccworld` with `sub` as its subcommand.
pub fn is_ccworld_command(cmd: &str, sub: &str) -> bool {
    split_words(cmd).is_some_and(|words| words_are_ours(&words, sub))
}

/// For a status-line command: `Some(original)` if it is ccworld's wrapper (`original` is what
/// it wraps, `None` if it wraps nothing), `None` if the command is not ccworld's.
pub fn original_statusline(cmd: &str) -> Option<Option<String>> {
    let words = split_words(cmd)?;
    if !words_are_ours(&words, "statusline") {
        return None;
    }
    match &words[2..] {
        [] => Some(None),
        [dashes, original] if dashes == "--" => Some(Some(original.clone())),
        _ => None,
    }
}

fn command_of(handler: &Value) -> Option<&str> {
    handler.get("command")?.as_str()
}

fn is_ours(handler: &Value) -> bool {
    command_of(handler).is_some_and(|c| is_ccworld_command(c, "hook"))
}

fn handlers_mut(group: &mut Value) -> Option<&mut Vec<Value>> {
    match group.get_mut("hooks")? {
        Value::Array(handlers) => Some(handlers),
        _ => None,
    }
}

fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn new_group(matcher: Option<&str>, cmd: &str) -> Value {
    let handler = object(vec![
        ("type", "command".into()),
        ("command", cmd.into()),
        ("async", Value::Bool(true)),
        ("timeout", Value::Number(HOOK_TIMEOUT_S.to_string())),
    ]);
    let mut members = Vec::new();
    if let Some(m) = matcher {
        members.push(("matcher", m.into()));
    }
    members.push(("hooks", Value::Array(vec![handler])));
    object(members)
}

fn install_event(
    groups: &mut Vec<Value>,
    (event, matcher): (&str, Option<&str>),
    cmd: &str,
    log: &mut Vec<String>,
) {
    for handler in groups.iter_mut().filter_map(handlers_mut).flatten() {
        if is_ours(handler) {
            if command_of(handler) != Some(cmd) {
                handler.set("command", cmd.into());
                log.push(format!("update hook {event}: {cmd}"));
            }
            return;
        }
    }
    groups.push(new_group(matcher, cmd));
    log.push(format!(
        "add hook {event}: {cmd} (async, {HOOK_TIMEOUT_S} s timeout)"
    ));
}

fn install_hooks(out: &mut Value, exe: &str, log: &mut Vec<String>) {
    let cmd = hook_command(exe);
    if out.get("hooks").is_none() {
        out.set("hooks", Value::Object(Vec::new()));
    }
    let Some(hooks @ Value::Object(_)) = out.get_mut("hooks") else {
        log.push("leave hooks alone: \"hooks\" is not an object".to_string());
        return;
    };
    for (event, matcher) in HOOK_EVENTS {
        if hooks.get(event).is_none() {
            hooks.set(event, Value::Array(Vec::new()));
        }
        match hooks.get_mut(event) {
            Some(Value::Array(groups)) => install_event(groups, (event, matcher), &cmd, log),
            _ => log.push(format!("leave hook {event} alone: it is not a list")),
        }
    }
}

fn install_statusline(out: &mut Value, exe: &str, wrap: bool, log: &mut Vec<String>) {
    let Some(line) = out.get("statusLine") else {
        if wrap {
            let command = statusline_command(exe, None);
            let line = object(vec![
                ("type", "command".into()),
                ("command", command.as_str().into()),
            ]);
            out.set("statusLine", line);
            log.push("wrap status line: none set, ccworld adds its own".to_string());
        }
        return;
    };
    let current = line.get("command").and_then(Value::as_str);
    let Some(current) = current.map(str::to_string) else {
        if wrap {
            log.push("leave status line alone: it has no command to wrap".to_string());
        }
        return;
    };
    let (new, entry) = match original_statusline(&current) {
        Some(original) => (
            statusline_command(exe, original.as_deref()),
            format!("update status line: {current}"),
        ),
        None if wrap => (
            statusline_command(exe, Some(&current)),
            format!("wrap status line: {current}"),
        ),
        None => return,
    };
    if new != current {
        if let Some(line) = out.get_mut("statusLine") {
            line.set("command", new.as_str().into());
        }
        log.push(entry);
    }
}

/// `settings` with ccworld's hooks (and, if `wrap_statusline`, its status-line wrapper) added,
/// and one sentence for each change. Idempotent: an entry already there is kept, its command
/// moved to `exe` if that differs. A value that is not an object is returned unchanged.
pub fn install(settings: &Value, exe: &str, wrap_statusline: bool) -> (Value, Vec<String>) {
    let mut out = settings.clone();
    if !matches!(out, Value::Object(_)) {
        let note = "settings.json is not a JSON object, so nothing was changed";
        return (out, vec![note.to_string()]);
    }
    let mut log = Vec::new();
    install_hooks(&mut out, exe, &mut log);
    install_statusline(&mut out, exe, wrap_statusline, &mut log);
    (out, log)
}

/// Takes ccworld's handlers out of `groups`, and the groups they leave empty; true if any went.
fn strip_event(groups: &mut Vec<Value>, event: &str, log: &mut Vec<String>) -> bool {
    let mut removed_any = false;
    groups.retain_mut(|group| {
        let Some(handlers) = handlers_mut(group) else {
            return true;
        };
        let before = handlers.len();
        handlers.retain(|h| {
            let ours = is_ours(h);
            if ours {
                let cmd = command_of(h).unwrap_or_default();
                log.push(format!("remove hook {event}: {cmd}"));
            }
            !ours
        });
        let removed = handlers.len() != before;
        removed_any |= removed;
        !(removed && handlers.is_empty())
    });
    removed_any
}

fn remove_hooks(out: &mut Value, log: &mut Vec<String>) {
    let Some(Value::Object(events)) = out.get_mut("hooks") else {
        return;
    };
    let (mut touched, mut emptied) = (false, Vec::new());
    for (event, groups) in events.iter_mut() {
        if let Value::Array(groups) = groups
            && strip_event(groups, event, log)
        {
            touched = true;
            if groups.is_empty() {
                emptied.push(event.clone());
            }
        }
    }
    events.retain(|(event, _)| !emptied.contains(event));
    if touched && events.is_empty() {
        out.remove("hooks");
    }
}

fn remove_statusline(out: &mut Value, log: &mut Vec<String>) {
    let line = out.get("statusLine");
    let current = line.and_then(|l| l.get("command")).and_then(Value::as_str);
    match current.and_then(original_statusline) {
        Some(Some(original)) => {
            if let Some(line) = out.get_mut("statusLine") {
                line.set("command", original.as_str().into());
            }
            log.push(format!("restore status line: {original}"));
        }
        Some(None) => {
            out.remove("statusLine");
            log.push("remove status line: ccworld had added it".to_string());
        }
        None => {}
    }
}

/// `settings` without what [`install`] added, and one sentence for each change.
pub fn remove(settings: &Value) -> (Value, Vec<String>) {
    let mut out = settings.clone();
    let mut log = Vec::new();
    remove_hooks(&mut out, &mut log);
    remove_statusline(&mut out, &mut log);
    (out, log)
}

fn event_has_ours(settings: &Value, event: &str) -> bool {
    let event = settings.get("hooks").and_then(|h| h.get(event));
    let groups = event.and_then(Value::as_array);
    groups.is_some_and(|groups| {
        groups.iter().any(|g| {
            let handlers = g.get("hooks").and_then(Value::as_array);
            handlers.is_some_and(|hs| hs.iter().any(is_ours))
        })
    })
}

/// True if every event of [`HOOK_EVENTS`] has a ccworld hook.
pub fn hooks_installed(settings: &Value) -> bool {
    HOOK_EVENTS
        .iter()
        .all(|(event, _)| event_has_ours(settings, event))
}

/// [`hooks_installed`] for the file at `path`; false if it is missing, too big, not a regular
/// file or not JSON.
pub fn read_hooks_installed(path: &Path) -> bool {
    let text = crate::sys::read_capped(path, MAX_SETTINGS).ok().flatten();
    text.and_then(|t| ccworld_json::parse(&t).ok())
        .is_some_and(|value| hooks_installed(&value))
}

#[cfg(test)]
mod tests;
