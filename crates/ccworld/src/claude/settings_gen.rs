//! How the keeper's `claude` is started: the `--settings` JSON and command-line arguments of a
//! keeper profile, with safety on unless the profile opts out. [`rules`] expires the approval
//! Claude Code saves for it, and [`run_record`] says since when ccworld has been running.
//!
//! Must not know: how a process is started, terminal bytes, or what the hook commands do.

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

/// The flags that would undo safety (docs/decisions/0026). A Claude Code flag that loosens
/// permissions or adds tools belongs here.
const UNDOES_SAFETY: [&str; 9] = [
    "--settings",
    "--setting-sources",
    "--tools",
    "--allowedTools",
    "--allowed-tools",
    "--permission-mode",
    "--dangerously-skip-permissions",
    "--allow-dangerously-skip-permissions",
    "--mcp-config",
];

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
    /// An argument of the profile would undo safety.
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
/// With safety on (docs/decisions/0026), `Err` when the name, the model or an extra argument
/// is a flag that would undo it, or the notes path could allow more than that one file. With
/// safety off nothing is refused and nothing restricted.
pub fn generate(profile: &Profile, hooks: &HookCommands) -> Result<Launch, Refused> {
    let mut args = Vec::new();
    let mut members = Vec::new();
    let mut events = Vec::new();
    if profile.safety {
        let given = [&profile.name, &profile.model];
        if let Some(arg) = given
            .into_iter()
            .chain(&profile.extra_args)
            .find(|arg| undoes_safety(arg))
        {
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

/// Whether `arg`, alone or as `--flag=value`, is a flag that would undo safety.
fn undoes_safety(arg: &str) -> bool {
    let flag = arg.split_once('=').map_or(arg, |(flag, _)| flag);
    UNDOES_SAFETY.contains(&flag)
}

/// The rule that allows editing `notes`: `Edit`, because Claude Code rejects a `Write` rule,
/// and `//`, which is how a rule spells an absolute path.
///
/// `None` unless the rule can cover that one file only: a pattern character or a trailing `/`
/// would widen it, and a keeper that can edit a file under `.claude` could write its own
/// approval.
fn edit_rule(notes: &Path) -> Option<String> {
    let text = notes.to_str()?;
    let narrow = notes.is_absolute()
        && !text.contains(|c: char| c.is_control() || "*?[]{}()\\".contains(c))
        && !text.ends_with(|c: char| c == '/' || c.is_whitespace())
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
