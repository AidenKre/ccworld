//! ccworld: entry point. The only place that reads the real environment, arguments, clock,
//! standard streams, tty-ness, the running binary and the user id, and that replaces the
//! process; everything else is in `commands`, which is tested without any of them.

use std::collections::BTreeMap;
use std::io::{self, IsTerminal};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::ExitCode;

use ccworld::allocator;
use ccworld::clock::now_ms;
use ccworld::commands::{Ctx, run_args};
use ccworld::sys::replace_process;

/// Standard input, unlocked: term reads it on a thread of its own, which a lock held here
/// would block for good, so no key would ever arrive.
fn stdin() -> io::Stdin {
    io::stdin()
}

/// The directories tried, in order, for a probe file.
const PROBE_DIRS: [&str; 2] = ["/tmp", "/var/tmp"];

/// The user id this process runs as, or `u32::MAX` (which owns nothing, so nothing is
/// written) when it cannot be told.
///
/// The standard library has no `getuid` and `unsafe` is forbidden. On Linux `/proc/self` is
/// owned by the process's own user and reading its metadata writes nothing. Elsewhere the id
/// is the owner of a file this process has just created, in `$TMPDIR` and then in the
/// fixed temp directories, because one unwritable `$TMPDIR` must not leave every hook
/// without a state directory it may use. `$HOME`'s owner is the last resort only, since it
/// would be wrong under `sudo -E`.
fn user_id(env: &BTreeMap<String, String>) -> u32 {
    let temp = env.get("TMPDIR").filter(|d| !d.is_empty());
    let dirs: Vec<&Path> = temp
        .map(String::as_str)
        .into_iter()
        .chain(PROBE_DIRS)
        .map(Path::new)
        .collect();
    let home = env.get("HOME").filter(|h| !h.is_empty());
    find_user_id(Path::new("/proc/self"), &dirs, home.map(Path::new))
}

/// The owner of `proc_self`, else of a probe file made in the first of `dirs` that takes
/// one, else of `home`.
fn find_user_id(proc_self: &Path, dirs: &[&Path], home: Option<&Path>) -> u32 {
    std::fs::metadata(proc_self)
        .map(|m| m.uid())
        .ok()
        .or_else(|| dirs.iter().find_map(|d| probe_owner(d)))
        .or_else(|| home.and_then(|h| std::fs::metadata(h).map(|m| m.uid()).ok()))
        .unwrap_or(u32::MAX)
}

/// The owner of a file created and removed again in `dir`.
fn probe_owner(dir: &Path) -> Option<u32> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let probe = dir.join(format!(".ccworld-uid-{}-{nanos}", std::process::id()));
    // `create_new` refuses an existing path, a planted link included.
    let owner = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&probe)
        .and_then(|f| f.metadata())
        .map(|m| m.uid());
    // Removal can fail only if the file is already gone; a stray empty file is harmless.
    std::fs::remove_file(&probe).ok();
    owner.ok()
}

/// Starts this program again, once, where [`allocator::restart_wanted`] says so, and keeps the
/// variables of such a start from every child.
fn save_memory(args: &[String]) {
    let has = |name: &str| std::env::var_os(name).is_some();
    ccworld_term::hide_from_children(allocator::not_for_children(&has));
    let (stdin_tty, stdout_tty) = (io::stdin().is_terminal(), io::stdout().is_terminal());
    let macos = cfg!(target_os = "macos");
    if allocator::restart_wanted(macos, &has, args, stdin_tty, stdout_tty)
        && let Ok(exe) = std::env::current_exe().and_then(std::path::absolute)
    {
        let command_line: Vec<_> = std::env::args_os().collect();
        // It comes back only if it failed, and then this process carries on as it is.
        replace_process(&exe, &command_line, &allocator::ADDED);
    }
}

fn main() -> ExitCode {
    // Not `args()` or `vars()`: those panic on text that is not UTF-8, and the hook and the
    // status line must run whatever the environment holds.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    // First, while no thread runs and nothing has been written or opened.
    save_memory(&args);
    let env: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
        .collect();
    let uid = user_id(&env);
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
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn the_user_id_is_the_process_s_even_when_home_belongs_to_another_user() {
        let probe = std::env::temp_dir().join(format!("ccw-uid-{}", std::process::id()));
        std::fs::write(&probe, "").unwrap();
        let mine = std::fs::metadata(&probe).unwrap().uid();
        std::fs::remove_file(&probe).unwrap();
        // The root directory is owned by root, not by the unprivileged user running tests.
        let env = BTreeMap::from([("HOME".to_string(), "/".to_string())]);
        assert_eq!(super::user_id(&env), mine);
    }

    /// A directory made for one test, with the owner of the files made in it.
    fn scratch(tag: &str) -> (PathBuf, u32) {
        let dir = std::env::temp_dir().join(format!("ccw-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let owner = std::fs::metadata(&dir).unwrap().uid();
        (dir, owner)
    }

    #[test]
    fn an_unusable_temp_directory_does_not_hide_the_user_id() {
        let (dir, mine) = scratch("uid-none");
        let missing = dir.join("missing");
        let env = BTreeMap::from([("TMPDIR".to_string(), missing.display().to_string())]);
        assert_eq!(super::user_id(&env), mine);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_user_id_comes_from_the_first_place_that_answers() {
        let (dir, mine) = scratch("uid-order");
        let missing = dir.join("missing");
        let gone: &[&Path] = &[&missing];
        // The process directory first, whatever the rest says.
        assert_eq!(super::find_user_id(&dir, gone, None), mine);
        // Then the first directory that takes a probe file, skipping one that does not.
        let dirs: &[&Path] = &[&missing, &dir];
        assert_eq!(super::find_user_id(&missing, dirs, None), mine);
        // Then the home directory, and when nothing answers, nobody.
        assert_eq!(
            super::find_user_id(&missing, gone, Some(dir.as_path())),
            mine
        );
        assert_eq!(
            super::find_user_id(&missing, gone, Some(missing.as_path())),
            u32::MAX
        );
        assert_eq!(super::find_user_id(&missing, &[], None), u32::MAX);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_probe_file_leaves_nothing_behind() {
        let (dir, mine) = scratch("uid-probe");
        assert_eq!(super::probe_owner(&dir), Some(mine));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        assert_eq!(super::probe_owner(&dir.join("missing")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
        assert_eq!(
            text,
            format!(
                "ccworld {} ({})\n",
                env!("CARGO_PKG_VERSION"),
                ccworld::build::BUILD
            )
        );
    }
}
