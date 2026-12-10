//! Parses what follows `keeper-hook`: which of the keeper's hooks to run.
//!
//! Must not know: what a hook does.

use std::path::PathBuf;

/// Which of the keeper's hooks to run (docs/decisions/0032).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeeperHook {
    /// `PermissionRequest`: allow a send whose approval was saved.
    Approval {
        /// Where the keeper was started.
        directory: PathBuf,
    },
    /// `UserPromptSubmit`: give the status of the sessions.
    Status {
        /// Where the keeper was started; none for a hook command made without it.
        directory: Option<PathBuf>,
    },
    /// `PostToolUse`: record what was sent.
    Sent,
    /// Arguments that name none of these: nothing is done.
    Unknown,
}

/// The hook named by what follows `keeper-hook`. Never an error: the command must exit 0
/// whatever it is given.
pub fn keeper_hook(rest: &[String]) -> KeeperHook {
    match rest {
        [name, directory] if name == "approval" => KeeperHook::Approval {
            directory: PathBuf::from(directory),
        },
        [name] if name == "status" => KeeperHook::Status { directory: None },
        [name, directory] if name == "status" => KeeperHook::Status {
            directory: Some(PathBuf::from(directory)),
        },
        [name] if name == "sent" => KeeperHook::Sent,
        _ => KeeperHook::Unknown,
    }
}
