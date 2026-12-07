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
    // Double quotes are read because a hand-edited command may use them and the shell runs it.
    let (mut word, mut quote, mut escaped) = (String::new(), None, false);
    for (i, c) in s.char_indices() {
        if escaped {
            // Inside double quotes a backslash only escapes these; elsewhere it keeps itself.
            if quote == Some('"') && !matches!(c, '\\' | '"' | '$' | '`') {
                word.push('\\');
            }
            word.push(c);
            escaped = false;
        } else if quote.is_some() {
            if quote == Some(c) {
                quote = None;
            } else if c == '\\' && quote == Some('"') {
                escaped = true;
            } else {
                word.push(c);
            }
        } else if c == '\'' || c == '"' {
            quote = Some(c);
        } else if c == '\\' {
            escaped = true;
        } else if c.is_whitespace() {
            return Some((word, s.get(i..)?));
        } else {
            word.push(c);
        }
    }
    (quote.is_none() && !escaped).then_some((word, ""))
}

fn split_words(cmd: &str) -> Option<Vec<String>> {
    let (mut words, mut rest) = (Vec::new(), cmd);
    // Every word takes at least one byte, so a command has no more words than bytes. The bound
    // keeps a `next_word` that does not move on (as cargo-mutants' replacements of it returning
    // a fixed tail do) from pushing words until the memory runs out, which took CI runners down.
    while !rest.trim().is_empty() && words.len() <= cmd.len() {
        let (word, tail) = next_word(rest)?;
        words.push(word);
        rest = tail;
    }
    rest.trim().is_empty().then_some(words)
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

fn words_are_ours(words: &[String], sub: &str, exe: &str) -> bool {
    let named = words.first().is_some_and(|w| {
        (!exe.is_empty() && w == exe) || Path::new(w).file_name().is_some_and(|n| n == "ccworld")
    });
    named && words.get(1).is_some_and(|w| w == sub)
}

/// True if `cmd` runs a program named `ccworld`, or the binary at `exe` under whatever name
/// it has, with `sub` as its subcommand. An empty `exe` matches only the name `ccworld`.
pub fn is_ccworld_command(cmd: &str, sub: &str, exe: &str) -> bool {
    split_words(cmd).is_some_and(|words| words.len() == 2 && words_are_ours(&words, sub, exe))
}

/// For a status-line command: `Some(original)` if it is ccworld's wrapper (`original` is what
/// it wraps, `None` if it wraps nothing), `None` if the command is not ccworld's (see
/// [`is_ccworld_command`] for `exe`).
pub fn original_statusline(cmd: &str, exe: &str) -> Option<Option<String>> {
    let words = split_words(cmd)?;
    if !words_are_ours(&words, "statusline", exe) {
        return None;
    }
    // The CLI joins every word after `--` with single spaces, so this does too.
    match &words[2..] {
        [] => Some(None),
        [dashes, rest @ ..] if dashes == "--" => Some((!rest.is_empty()).then(|| rest.join(" "))),
        _ => None,
    }
}

fn command_of(handler: &Value) -> Option<&str> {
    handler.get("command")?.as_str()
}

fn is_ours(handler: &Value, exe: &str) -> bool {
    command_of(handler).is_some_and(|c| is_ccworld_command(c, "hook", exe))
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

/// Sets the fields of a ccworld handler to what [`install`] writes; true if any differed.
fn refresh(handler: &mut Value, cmd: &str) -> bool {
    let wanted = [
        ("command", Value::from(cmd)),
        ("async", Value::Bool(true)),
        ("timeout", Value::Number(HOOK_TIMEOUT_S.to_string())),
    ];
    let mut changed = false;
    for (key, value) in wanted {
        if handler.get(key) != Some(&value) {
            handler.set(key, value);
            changed = true;
        }
    }
    changed
}

fn install_event(
    groups: &mut Vec<Value>,
    (event, matcher): (&str, Option<&str>),
    (cmd, exe): (&str, &str),
    log: &mut Log,
) {
    let mut found = false;
    let mut moved = false;
    groups.retain_mut(|group| {
        let right = matcher_fits(group, matcher);
        let Some(handlers) = handlers_mut(group) else {
            return true;
        };
        if !right {
            // A handler under another matcher would miss the events it needs or receive ones it
            // does not, and the matcher belongs to the user's other handlers there, so ours moves out.
            let before = handlers.len();
            handlers.retain(|h| !is_ours(h, exe));
            let taken = handlers.len() != before;
            moved |= taken;
            return !(taken && handlers.is_empty());
        }
        for handler in handlers.iter_mut().filter(|h| is_ours(h, exe)) {
            found = true;
            if refresh(handler, cmd) {
                log.changes.push(format!("update hook {event}: {cmd}"));
            }
        }
        true
    });
    if found && moved {
        log.changes.push(format!(
            "remove hook {event}: {cmd} (a copy under another matcher)"
        ));
    }
    if !found {
        groups.push(new_group(matcher, cmd));
        let verb = if moved { "move" } else { "add" };
        let note = format!("{verb} hook {event}: {cmd} (async, {HOOK_TIMEOUT_S} s timeout)");
        log.changes.push(note);
    }
}

/// True if `group` selects exactly the events `wanted` asks for; Claude Code reads a missing
/// matcher, `""` and `"*"` alike as "all".
fn matcher_fits(group: &Value, wanted: Option<&str>) -> bool {
    let have = group.get("matcher").and_then(Value::as_str);
    match wanted {
        Some(_) => have == wanted,
        None => matches!(have, None | Some("" | "*")),
    }
}

fn install_hooks(out: &mut Value, exe: &str, log: &mut Log) {
    let cmd = hook_command(exe);
    if out.get("hooks").is_none() {
        out.set("hooks", Value::Object(Vec::new()));
    }
    let Some(hooks @ Value::Object(_)) = out.get_mut("hooks") else {
        log.notes
            .push("leave hooks alone: \"hooks\" is not an object".to_string());
        return;
    };
    for (event, matcher) in HOOK_EVENTS {
        if hooks.get(event).is_none() {
            hooks.set(event, Value::Array(Vec::new()));
        }
        match hooks.get_mut(event) {
            Some(Value::Array(groups)) => install_event(groups, (event, matcher), (&cmd, exe), log),
            _ => log
                .notes
                .push(format!("leave hook {event} alone: it is not a list")),
        }
    }
}

fn install_statusline(out: &mut Value, exe: &str, wrap: bool, log: &mut Log) {
    let Some(line) = out.get("statusLine") else {
        if wrap {
            let command = statusline_command(exe, None);
            let line = object(vec![
                ("type", "command".into()),
                ("command", command.as_str().into()),
            ]);
            out.set("statusLine", line);
            log.changes
                .push("wrap status line: none set, ccworld adds its own".to_string());
        }
        return;
    };
    let is_command = line.get("type").and_then(Value::as_str) == Some("command");
    let current = line.get("command").and_then(Value::as_str);
    let Some(current) = current.map(str::to_string) else {
        if wrap {
            log.notes
                .push("leave status line alone: it has no command to wrap".to_string());
        }
        return;
    };
    let (new, entry) = match original_statusline(&current, exe) {
        Some(original) => (
            statusline_command(exe, original.as_deref()),
            format!("update status line: {current}"),
        ),
        None if !is_command => {
            let note = "leave status line alone: its type is not \"command\"";
            log.notes.push(note.to_string());
            return;
        }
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
        log.changes.push(entry);
    }
}

/// What an edit produced.
#[derive(Debug, PartialEq)]
pub struct Edit {
    /// The edited settings (the input, unchanged, if nothing was edited).
    pub value: Value,
    /// One plain sentence for each change made; empty when the edit was a no-op.
    pub changes: Vec<String>,
    /// Reasons something was left alone; they are not changes.
    pub notes: Vec<String>,
}

/// The sentences gathered while editing.
#[derive(Default)]
struct Log {
    changes: Vec<String>,
    notes: Vec<String>,
}

/// An edit that changes nothing, with the reason, if `settings` is not safe to edit.
fn refusal(settings: &Value) -> Option<Edit> {
    let reason = match settings {
        Value::Object(_) if settings.duplicate_keys() => {
            "settings.json has duplicate keys, so ccworld will not edit it"
        }
        Value::Object(_) => return None,
        _ => "settings.json is not a JSON object, so nothing was changed",
    };
    Some(Edit {
        value: settings.clone(),
        changes: Vec::new(),
        notes: vec![reason.to_string()],
    })
}

/// `settings` with ccworld's hooks (and, if `wrap_statusline`, its status-line wrapper) added.
/// Idempotent: every ccworld entry already there is refreshed to `exe` and the current
/// timeout, and only a real difference is a change. A value that is not an object, or has
/// duplicate keys, is returned unchanged with a note.
pub fn install(settings: &Value, exe: &str, wrap_statusline: bool) -> Edit {
    if let Some(refused) = refusal(settings) {
        return refused;
    }
    let mut value = settings.clone();
    let mut log = Log::default();
    install_hooks(&mut value, exe, &mut log);
    install_statusline(&mut value, exe, wrap_statusline, &mut log);
    Edit {
        value,
        changes: log.changes,
        notes: log.notes,
    }
}

/// Takes ccworld's handlers out of `groups`, and the groups they leave empty; true if any went.
fn strip_event(groups: &mut Vec<Value>, event: &str, exe: &str, log: &mut Log) -> bool {
    let mut removed_any = false;
    groups.retain_mut(|group| {
        let Some(handlers) = handlers_mut(group) else {
            return true;
        };
        let before = handlers.len();
        handlers.retain(|h| {
            let ours = is_ours(h, exe);
            if ours {
                let cmd = command_of(h).unwrap_or_default();
                log.changes.push(format!("remove hook {event}: {cmd}"));
            }
            !ours
        });
        let removed = handlers.len() != before;
        removed_any |= removed;
        !(removed && handlers.is_empty())
    });
    removed_any
}

fn remove_hooks(out: &mut Value, exe: &str, log: &mut Log) {
    let Some(Value::Object(events)) = out.get_mut("hooks") else {
        return;
    };
    let (mut touched, mut emptied) = (false, Vec::new());
    for (event, groups) in events.iter_mut() {
        if let Value::Array(groups) = groups
            && strip_event(groups, event, exe, log)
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

fn remove_statusline(out: &mut Value, exe: &str, log: &mut Log) {
    let line = out.get("statusLine");
    let current = line.and_then(|l| l.get("command")).and_then(Value::as_str);
    match current.and_then(|c| original_statusline(c, exe)) {
        Some(Some(original)) => {
            if let Some(line) = out.get_mut("statusLine") {
                line.set("command", original.as_str().into());
            }
            log.changes.push(format!("restore status line: {original}"));
        }
        Some(None) => {
            out.remove("statusLine");
            log.changes
                .push("remove status line: ccworld had added it".to_string());
        }
        None => {}
    }
}

/// `settings` without what [`install`] added by a binary at `exe` or named `ccworld`. Refuses
/// like [`install`] does.
pub fn remove(settings: &Value, exe: &str) -> Edit {
    if let Some(refused) = refusal(settings) {
        return refused;
    }
    let mut value = settings.clone();
    let mut log = Log::default();
    remove_hooks(&mut value, exe, &mut log);
    remove_statusline(&mut value, exe, &mut log);
    Edit {
        value,
        changes: log.changes,
        notes: log.notes,
    }
}

fn event_has_ours(settings: &Value, (event, matcher): (&str, Option<&str>), exe: &str) -> bool {
    let event = settings.get("hooks").and_then(|h| h.get(event));
    let groups = event.and_then(Value::as_array);
    groups.is_some_and(|groups| {
        groups.iter().filter(|g| matcher_fits(g, matcher)).any(|g| {
            let handlers = g.get("hooks").and_then(Value::as_array);
            handlers.is_some_and(|hs| hs.iter().any(|h| is_ours(h, exe)))
        })
    })
}

/// True if `disableAllHooks` is true, so Claude Code runs no hook whatever the file lists.
pub fn hooks_disabled(settings: &Value) -> bool {
    settings.get("disableAllHooks").and_then(Value::as_bool) == Some(true)
}

/// True if every event of [`HOOK_EVENTS`] has a ccworld hook, the binary at `exe` counting
/// under whatever name it has (see [`is_ccworld_command`]), and hooks are not disabled.
pub fn hooks_installed(settings: &Value, exe: &str) -> bool {
    !hooks_disabled(settings)
        && HOOK_EVENTS
            .iter()
            .all(|&entry| event_has_ours(settings, entry, exe))
}

/// [`hooks_installed`] for the file at `path`; false if it is missing, too big, not a regular
/// file or not JSON.
pub fn read_hooks_installed(path: &Path, exe: &str) -> bool {
    let text = crate::sys::read_capped(path, MAX_SETTINGS).ok().flatten();
    text.and_then(|t| ccworld_json::parse(&t).ok())
        .is_some_and(|value| hooks_installed(&value, exe))
}

#[cfg(test)]
mod quote_tests;
#[cfg(test)]
mod tests;
