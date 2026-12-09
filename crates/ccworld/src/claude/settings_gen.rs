//! How the keeper's `claude` is started: the `--settings` JSON and command-line arguments of a
//! keeper profile, with safety on unless the profile opts out. [`rules`] reads and removes the
//! approval Claude Code saves for it, and [`run_record`] says which saved approvals belong to
//! the ccworld now running.
//!
//! Must not know: how a process is started, terminal bytes, or what the hook commands do.

mod interface;
pub mod rules;
pub mod run_record;

use super::settings::HOOK_TIMEOUT_S;
use ccworld_json::Value;
use std::ffi::OsString;
use std::fmt;
use std::path::{Component, Path, PathBuf};

/// The tool whose every use the keeper asks about, and the rule that names it.
pub const SEND_TOOL: &str = "SendMessage";

/// The tools a safe keeper has without a notes file.
const TOOLS: &str = "SendMessage,ListAgents";

/// The tools a safe keeper has with a notes file.
const TOOLS_WITH_NOTES: &str = "SendMessage,ListAgents,Read,Edit";

/// The extra arguments a safe keeper may be given, and whether each takes a value
/// (docs/decisions/0030). Everything else is refused, hidden flags included.
const ALLOWED: [(&str, Takes); 6] = [
    ("--effort", Takes::Value),
    ("--append-system-prompt", Takes::Value),
    ("--system-prompt", Takes::Value),
    ("--fallback-model", Takes::Value),
    ("--verbose", Takes::Nothing),
    ("--debug", Takes::MaybeValue),
];

/// What may follow an allowed flag.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    Nothing,
    Value,
    MaybeValue,
}

/// How the user wants the keeper started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    /// Where the session is started; [`rules::rule_file`] follows from it.
    pub directory: PathBuf,
    /// The value of `--model`.
    pub model: String,
    /// The session's name.
    pub name: String,
    /// Passed to `claude` after ccworld's own arguments.
    pub extra_args: Vec<String>,
    /// Whether every send is asked about and the keeper is restricted.
    pub safety: bool,
    /// The one file a safe keeper may edit without being asked.
    pub notes: Option<PathBuf>,
    /// A file whose first line is the id of a session of the user's own that is the keeper
    /// while it is alive (docs/decisions/0060). Nothing of the launch applies to it.
    pub session_file: Option<PathBuf>,
    /// A program and its arguments that the keeper key runs, as they are, in place of starting
    /// `claude` (docs/decisions/0061). Nothing of the launch applies to it, `safety` included.
    /// `None` only when the settings have no `command` at all; one that cannot be used is
    /// `Some(Err(why))`, and the key then refuses instead of launching anything.
    pub command: Option<Result<Vec<String>, String>>,
}

impl Profile {
    /// The default profile in `directory`: safety on, no notes, no extra arguments.
    pub fn new(directory: impl Into<PathBuf>) -> Profile {
        Profile {
            directory: directory.into(),
            model: "sonnet".to_string(),
            name: "keeper".to_string(),
            extra_args: Vec::new(),
            safety: true,
            notes: None,
            session_file: None,
            command: None,
        }
    }
}

/// The shell commands of the keeper's hooks, one slot each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookCommands {
    /// `PermissionRequest` on `SendMessage`: may answer `allow` for a saved approval. Left out
    /// with safety off.
    pub approval: String,
    /// `UserPromptSubmit`: gives the keeper the status of the other sessions.
    pub status: String,
    /// `PostToolUse` on `SendMessage`: records what was sent.
    pub send_record: String,
}

/// What starting the keeper takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    /// The JSON for `--settings`.
    pub settings: String,
    /// The arguments after `--settings`; see [`Launch::command_args`].
    pub args: Vec<String>,
    /// The profile turned safety off: the launcher should show that sends are not asked about.
    pub safety_off: bool,
}

impl Launch {
    /// Every argument for `claude`, given the file [`Launch::settings`] was written to.
    ///
    /// `--settings` comes first on purpose: after an extra argument `--`, Claude Code would
    /// read it as text, and the keeper would start without the ask rule.
    pub fn command_args(&self, settings_file: &Path) -> Vec<OsString> {
        let mut all = vec![OsString::from("--settings"), settings_file.into()];
        all.extend(self.args.iter().map(OsString::from));
        all
    }
}

/// Why a profile is not started as it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A safe keeper is not given this argument.
    Argument(String),
    /// The notes path cannot be named in a permission rule that covers that one file only.
    Notes(PathBuf),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Argument(arg) => {
                write!(f, "{arg} is not allowed while the keeper's safety is on")
            }
            Refused::Notes(path) => write!(
                f,
                "{} cannot be the keeper's notes file: it must be the absolute path of a file \
                 outside .claude, without pattern characters",
                path.display()
            ),
        }
    }
}

/// The settings and arguments for `profile`.
///
/// With safety on, `user`, the user's own settings, gives the status line and voice settings and
/// nothing else (docs/decisions/0044); with safety off it is not looked at, because Claude Code
/// loads it itself.
///
/// With safety on (docs/decisions/0030), `Err` when the name or the model starts with `-`, an
/// extra argument is not one of the allowed flags or its value, or the notes path could allow
/// more than that one file (an existing directory is looked for; nothing else is read). With
/// safety off nothing is refused and nothing restricted.
pub fn generate(
    profile: &Profile,
    hooks: &HookCommands,
    user: Option<&Value>,
) -> Result<Launch, Refused> {
    let mut args = Vec::new();
    let mut members = Vec::new();
    let mut events = Vec::new();
    if profile.safety {
        if let Some(arg) = refused_argument(profile) {
            return Err(Refused::Argument(arg.clone()));
        }
        let mut permissions = vec![("ask", Value::Array(vec![SEND_TOOL.into()]))];
        let mut tools = TOOLS;
        if let Some(notes) = &profile.notes {
            let rule = edit_rule(notes).ok_or_else(|| Refused::Notes(notes.clone()))?;
            permissions.push(("allow", Value::Array(vec![rule.into()])));
            tools = TOOLS_WITH_NOTES;
        }
        members.push(("permissions", object(permissions)));
        members.push(("autoMemoryEnabled", false.into()));
        members.extend(user.into_iter().flat_map(interface::carried));
        events.push(("PermissionRequest", hook(Some(SEND_TOOL), &hooks.approval)));
        args.extend(
            [
                "--setting-sources",
                "",
                "--tools",
                tools,
                "--strict-mcp-config",
                "--permission-mode",
                "default",
            ]
            .map(String::from),
        );
    }
    events.push(("UserPromptSubmit", hook(None, &hooks.status)));
    events.push(("PostToolUse", hook(Some(SEND_TOOL), &hooks.send_record)));
    members.push(("hooks", object(events)));
    args.extend(["--name", &profile.name, "--model", &profile.model].map(String::from));
    args.extend(profile.extra_args.iter().cloned());
    Ok(Launch {
        settings: object(members).to_compact(),
        args,
        safety_off: !profile.safety,
    })
}

/// The first argument of `profile` that a safe keeper is not given (docs/decisions/0030): a name
/// or model that starts with `-`, else an extra argument that is not an allowed flag or its
/// value. `None` with safety off. [`generate`] refuses a profile for this one.
pub fn refused_argument(profile: &Profile) -> Option<&String> {
    if !profile.safety {
        return None;
    }
    [&profile.name, &profile.model]
        .into_iter()
        .find(|value| value.starts_with('-'))
        .or_else(|| first_not_allowed(&profile.extra_args))
}

/// The notes file of `profile` that no rule can allow alone, for which [`generate`] refuses the
/// profile; `None` with safety off. Looks for a directory at the path and reads nothing.
pub fn refused_notes(profile: &Profile) -> Option<&Path> {
    let notes = profile.notes.as_deref().filter(|_| profile.safety)?;
    edit_rule(notes).is_none().then_some(notes)
}

/// The first of `args` that is neither an allowed flag nor the value of one. A flag that must
/// have a value and has none is itself returned.
///
/// A following argument that starts with `-` is never taken as a value: Claude Code looks for
/// some flags anywhere in its arguments.
fn first_not_allowed(args: &[String]) -> Option<&String> {
    let mut rest = args.iter().peekable();
    while let Some(arg) = rest.next() {
        let (flag, joined) = match arg.split_once('=') {
            Some((flag, _)) => (flag, true),
            None => (arg.as_str(), false),
        };
        let Some((_, takes)) = ALLOWED.iter().find(|(name, _)| *name == flag) else {
            return Some(arg);
        };
        if joined {
            if *takes == Takes::Nothing {
                return Some(arg);
            }
        } else if *takes != Takes::Nothing {
            let value = rest.next_if(|next| !next.starts_with('-'));
            if value.is_none() && *takes == Takes::Value {
                return Some(arg);
            }
        }
    }
    None
}

/// The rule that allows editing `notes`: `Edit`, because Claude Code rejects a `Write` rule,
/// and `//`, which is how a rule spells an absolute path.
///
/// `None` unless the rule can cover that one file only: a pattern character, a trailing `/`
/// or a directory at the path would widen it, and a keeper that can edit a file under
/// `.claude` could write its own approval.
fn edit_rule(notes: &Path) -> Option<String> {
    let text = notes.to_str()?;
    let narrow = notes.is_absolute()
        && !text.contains(|c: char| c.is_control() || "*?[]{}()\\".contains(c))
        && !text.ends_with(|c: char| c == '/' || c.is_whitespace())
        && !notes.is_dir()
        && !notes.components().any(|part| {
            part == Component::ParentDir || part.as_os_str().eq_ignore_ascii_case(".claude")
        });
    narrow.then(|| format!("Edit(//{})", text.trim_start_matches('/')))
}

/// The groups of one hook event: `command`, for tools matching `matcher`. Never `async`,
/// because Claude Code does not wait for the answer of an async hook.
fn hook(matcher: Option<&str>, command: &str) -> Value {
    let handler = object(vec![
        ("type", "command".into()),
        ("command", command.into()),
        ("timeout", HOOK_TIMEOUT_S.into()),
    ]);
    let mut group = Vec::new();
    if let Some(matcher) = matcher {
        group.push(("matcher", matcher.into()));
    }
    group.push(("hooks", Value::Array(vec![handler])));
    Value::Array(vec![object(group)])
}

fn object(members: Vec<(&str, Value)>) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests;
