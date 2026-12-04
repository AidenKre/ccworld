//! ccworld: entry point. The only place that reads the real environment, arguments, clock,
//! standard streams, tty-ness, the running binary and the user id; everything else is in
//! `commands`, which is tested without any of them.

use std::collections::BTreeMap;
use std::io::{self, IsTerminal};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::ExitCode;

use ccworld::clock::now_ms;
use ccworld::commands::{Ctx, run_args};

/// Standard input, unlocked: term reads it on a thread of its own, which a lock held here
/// would block for good, so no key would ever arrive.
fn stdin() -> io::Stdin {
    io::stdin()
}

fn main() -> ExitCode {
    // Not `args()` or `vars()`: those panic on text that is not UTF-8, and the hook and the
    // status line must run whatever the environment holds.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let env: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    // The home directory's owner is this user; without one nothing is written anyway.
    let uid = env
        .get("HOME")
        .and_then(|h| std::fs::metadata(h).ok())
        .map_or(u32::MAX, |m| m.uid());
    let mut ctx = Ctx {
        env,
        stdin: &mut stdin(),
        stdout: &mut io::stdout().lock(),
        stderr: &mut io::stderr().lock(),
        now_ms: &now_ms,
        exe: std::env::current_exe().unwrap_or_default(),
        uid,
        stdin_tty: io::stdin().is_terminal(),
        stdout_tty: io::stdout().is_terminal(),
        proc_exists: Path::new("/proc/stat").is_file(),
        open: &ccworld_term::open,
        end_by_signal: &ccworld_term::end_by_signal,
    };
    ExitCode::from(run_args(&args, &mut ctx))
}

#[cfg(test)]
mod tests {
    use ccworld::commands::{Ctx, run_args};
    use std::collections::BTreeMap;
    use std::io;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn the_input_handed_to_the_commands_does_not_hold_the_stdin_lock() {
        let _held = super::stdin();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            drop(io::stdin().lock());
            tx.send(()).ok();
        });
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn the_version_flag_writes_name_and_version_on_one_line() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let clock = || 0;
        let open = |_: &ccworld_term::OpenArgs| -> io::Result<Box<dyn ccworld_term::Terminal>> {
            Err(io::Error::other("not wanted"))
        };
        let mut ctx = Ctx {
            env: BTreeMap::default(),
            stdin: &mut io::empty(),
            stdout: &mut out,
            stderr: &mut err,
            now_ms: &clock,
            exe: PathBuf::default(),
            uid: 0,
            stdin_tty: false,
            stdout_tty: false,
            proc_exists: false,
            open: &open,
            end_by_signal: &|_| {},
        };
        assert_eq!(run_args(&["--version".to_string()], &mut ctx), 0);
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text, format!("ccworld {}\n", env!("CARGO_PKG_VERSION")));
    }
}
