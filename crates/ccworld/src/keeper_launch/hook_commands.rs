//! The shell commands that fill the slots of the keeper's three hooks (docs/decisions/0032):
//! each names this ccworld and the hook it runs.
//!
//! Must not know: what a hook does with its payload.

use std::path::Path;

use crate::claude::settings::{shell_quote, valid_exe};
use crate::claude::settings_gen::HookCommands;

/// The hook commands for a keeper started in `directory` by the ccworld at `exe`. The error
/// is a plain reason: `exe` cannot go into a command ([`valid_exe`]), or `directory` is not
/// an absolute path in UTF-8.
pub fn commands(exe: &Path, directory: &Path) -> Result<HookCommands, String> {
    let exe = shell_quote(valid_exe(exe)?);
    let directory = directory
        .to_str()
        .filter(|_| directory.is_absolute())
        .ok_or("the keeper's directory is not an absolute path in UTF-8")?;
    Ok(HookCommands {
        approval: format!("{exe} keeper-hook approval {}", shell_quote(directory)),
        status: format!("{exe} keeper-hook status {}", shell_quote(directory)),
        send_record: format!("{exe} keeper-hook sent"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hook_commands_quote_the_program_and_the_directory() {
        let got = commands(Path::new("/opt/a b/ccworld"), Path::new("/work/it's")).unwrap();
        assert_eq!(
            got,
            HookCommands {
                approval: r"'/opt/a b/ccworld' keeper-hook approval '/work/it'\''s'".to_string(),
                status: r"'/opt/a b/ccworld' keeper-hook status '/work/it'\''s'".to_string(),
                send_record: "'/opt/a b/ccworld' keeper-hook sent".to_string(),
            }
        );
        assert!(commands(Path::new(""), Path::new("/work")).is_err());
        let reason = commands(Path::new("/ccworld"), Path::new("work")).unwrap_err();
        assert!(reason.contains("absolute"), "{reason}");
    }
}
