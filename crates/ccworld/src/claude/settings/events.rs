//! The hook events ccworld asks Claude Code for: those its rules need, and those that only make
//! a state show sooner and are installed without being required, and only for a Claude Code that
//! knows them.
//!
//! Must not know: how a settings file is edited, what the state rules do with an event.

/// The events ccworld listens to, each with the matcher it needs (`None` for all). Every one must
/// carry ccworld's hook for the hooks to count as installed.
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

/// Events installed beside [`HOOK_EVENTS`] but not required by the installed check: an install
/// made before one was added still counts as installed, and without the event the state shows
/// as it did before, only later. `Interrupt` (Claude Code 2.1.335 and later) ends a turn that
/// fires no `Stop` (docs/decisions/0171); an older one warns about the name at every start.
pub const LATER_EVENTS: [(&str, Option<&str>); 1] = [("Interrupt", None)];

/// The first Claude Code that knows every one of [`LATER_EVENTS`].
const LATER_SINCE: [u64; 3] = [2, 1, 335];

/// False for an event Claude Code runs synchronously whatever the entry says: `Interrupt`.
pub(super) fn runs_async(event: &str) -> bool {
    event != "Interrupt"
}

/// True only when `printed`, the output of `claude --version`, names a Claude Code that knows
/// the [`LATER_EVENTS`]; anything that cannot be read as such a version is `false`.
#[must_use]
pub fn knows_later_events(printed: &str) -> bool {
    let Some(number) = printed.trim().strip_suffix(" (Claude Code)") else {
        return false;
    };
    let parts: Result<Vec<u64>, _> = number.split('.').map(str::parse).collect();
    parts.is_ok_and(|parts| parts.len() == LATER_SINCE.len() && parts >= LATER_SINCE.to_vec())
}
