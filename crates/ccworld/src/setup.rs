//! The `setup` subcommand: adds ccworld's hooks to Claude Code's settings and takes them out
//! again.
//!
//! Every change is listed and confirmed first. Install saves the exact bytes before and after
//! so that remove can put the file back byte for byte (ADR 0007); when that is not possible
//! it removes ccworld's entries structurally and says the file was reformatted.
//!
//! Must not know: terminal bytes.

pub mod files;

use crate::claude::settings::{self, MAX_SETTINGS};
use crate::claude::settings_write::write_settings;
use crate::paths::Paths;
use crate::sys::{read_capped_bytes, run_with_deadline};
use crate::text;
use ccworld_json::Value;
use files::{Before, Images, delete_settings};
use std::fs;
use std::io::{self, BufRead, ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

/// Far past what `claude --version` takes, so that only a hung one is given up on.
const VERSION_DEADLINE: Duration = Duration::from_secs(10);

/// What the user asked `ccworld setup` to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SetupArgs {
    /// Take ccworld's changes out instead of adding them.
    pub remove: bool,
    /// Apply without asking; a status line is wrapped only if one exists, and none is added.
    pub yes: bool,
}

/// What `run_setup` needs from the outside, so it never reads the environment itself.
pub struct SetupEnv<'a> {
    /// Where Claude Code's settings and ccworld's backups live.
    pub paths: &'a Paths,
    /// The user id that must own the backup directory.
    pub uid: u32,
    /// The running ccworld binary, written into the hook commands as given.
    pub exe: &'a Path,
    /// The system temp directory, a place no installed binary should live.
    pub temp_dir: &'a Path,
    /// What `claude --version` prints, `None` if that cannot be learned; asked only by install.
    pub claude_version: &'a dyn Fn() -> Option<String>,
    /// What the terminal still needs before ccworld can switch windows, `None` if nothing.
    pub terminal_step: Option<&'static str>,
}

/// What `program --version` prints; `None` if there is no program, it cannot be run, it fails
/// or it takes too long.
pub fn claude_version(program: Option<&Path>) -> Option<String> {
    let program = program?.to_str()?;
    let run = run_with_deadline(program, &["--version"], None, VERSION_DEADLINE).ok()?;
    (run.status == Some(0)).then(|| String::from_utf8_lossy(&run.stdout).into_owned())
}

/// The settings file as read: its parsed value and its bytes (`None`: there is no file).
type Loaded = (Value, Option<Vec<u8>>);

/// Runs setup (or its removal), talking through `input` and `out`; returns the exit code:
/// 0 when done, declined or already in the wanted state, 1 when the settings or the binary
/// path cannot be edited safely or a write failed. Nothing is changed in the 1 cases.
pub fn run_setup(
    args: SetupArgs,
    env: &SetupEnv,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> io::Result<i32> {
    let path = env.paths.settings_file();
    let loaded =
        read_current(&path).and_then(|bytes| Ok((parse_settings(bytes.as_deref())?, bytes)));
    let loaded = match loaded {
        Ok(loaded) => loaded,
        Err(reason) => {
            let message = format!("{}: {reason}; nothing was changed", path.display());
            return refuse(out, &message);
        }
    };
    if args.remove {
        remove_flow(args, env, loaded, input, out)
    } else {
        install_flow(args, env, loaded, input, out)
    }
}

/// Prints `message` and returns the failure exit code.
fn refuse(out: &mut dyn Write, message: &str) -> io::Result<i32> {
    writeln!(out, "{message}")?;
    Ok(1)
}

/// Writes `question` and reads one line; only `y` or `yes` (any case) is a yes.
fn ask(input: &mut dyn BufRead, out: &mut dyn Write, question: &str) -> io::Result<bool> {
    write!(out, "{question} [y/N] ")?;
    out.flush()?;
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(matches!(line.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// The settings file's bytes, `None` if there is no file.
fn read_current(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match read_capped_bytes(path, MAX_SETTINGS) {
        Ok(None) if fs::symlink_metadata(path).is_ok() => {
            Err("it is too large or not a regular file".to_string())
        }
        Ok(bytes) => Ok(bytes),
        Err(e) => Err(format!("it cannot be read ({e})")),
    }
}

/// The settings as a value (`{}` for no file), or why they are not safe to edit.
fn parse_settings(bytes: Option<&[u8]>) -> Result<Value, String> {
    let Some(bytes) = bytes else {
        return Ok(Value::Object(Vec::new()));
    };
    let text = std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8 text".to_string())?;
    let value = ccworld_json::parse(text).map_err(|e| format!("it is not valid JSON ({e})"))?;
    match &value {
        Value::Object(_) if value.duplicate_keys() => {
            Err("it has the same key twice in one object".to_string())
        }
        Value::Object(_) => Ok(value),
        _ => Err("it is not a JSON object".to_string()),
    }
}

/// `value` as the bytes a setup writes: pretty JSON with a trailing newline.
fn render(value: &Value) -> Vec<u8> {
    let mut text = value.to_pretty();
    text.push('\n');
    text.into_bytes()
}

/// True if `value` holds anything ccworld's install adds.
fn has_ours(value: &Value, exe: &str) -> bool {
    !settings::remove(value, exe).changes.is_empty()
}

fn print_edit(out: &mut dyn Write, edit: &settings::Edit) -> io::Result<()> {
    for note in &edit.notes {
        writeln!(out, "Note: {}", text::clean(note))?;
    }
    for change in &edit.changes {
        writeln!(out, "  {}", text::clean(change))?;
    }
    Ok(())
}

/// Warns about a binary in a build or temp directory: it is deleted without anyone noticing,
/// and every hook then fails.
fn warn_exe(out: &mut dyn Write, env: &SetupEnv) -> io::Result<()> {
    let in_target = env.exe.components().any(|c| c.as_os_str() == "target");
    if in_target || env.exe.starts_with(env.temp_dir) {
        writeln!(
            out,
            "Warning: {} is in a build or temporary directory; the hooks stop working when it \
             is deleted. Install ccworld somewhere permanent and run setup again from there.",
            env.exe.display()
        )?;
    }
    Ok(())
}

/// Says what only the person can do before ccworld switches windows, if anything.
fn print_terminal_step(out: &mut dyn Write, env: &SetupEnv) -> io::Result<()> {
    if let Some(step) = env.terminal_step {
        writeln!(out, "Still to do: {step}")?;
    }
    Ok(())
}

/// Says why the hook only a newer Claude Code knows is not among the changes.
fn note_left_out(out: &mut dyn Write, version: Option<&str>) -> io::Result<()> {
    let found = version.map_or_else(
        || "`claude --version` gave no answer".to_string(),
        |v| format!("`claude --version` says {}", text::clean(v.trim())),
    );
    writeln!(
        out,
        "The Interrupt hook is left out: it needs Claude Code 2.1.335 or later, and {found}. \
         An interrupted session shows as rested a few seconds later without it; run setup again \
         after updating Claude Code."
    )
}

/// Said before the question to add a status line where there is none.
const NO_STATUS_LINE: &str =
    "You have no status line, and only a status line is told your plan usage (claude.ai plans).";

/// Said instead of that question under `--yes`, which adds nothing unasked.
const NOT_ADDED: &str = "No status line added, so ccworld cannot show your plan usage: run \
     `ccworld setup` without --yes to be asked.";

/// Whether to give `install` its status-line flag: a status line that is already ccworld's is
/// refreshed without asking, the user's own is wrapped and a missing one added on a yes.
fn wrap_choice(
    args: SetupArgs,
    (value, exe): (&Value, &str),
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> io::Result<bool> {
    let Some(line) = value.get("statusLine") else {
        return offer_statusline(args, (value, exe), input, out);
    };
    let command = line.get("command").and_then(Value::as_str);
    let kind = line.get("type").and_then(Value::as_str);
    let Some(command) = command.filter(|_| kind == Some("command")) else {
        return Ok(false);
    };
    if args.yes || settings::original_statusline(command, exe).is_some() {
        return Ok(true);
    }
    writeln!(out, "Your status line runs: {}", text::clean(command))?;
    ask(
        input,
        out,
        "Also wrap your status line so ccworld can show plan usage?",
    )
}

/// Asks whether to add a status line that only reads the plan usage. Nothing is said where it
/// could not work: with hooks disabled Claude Code runs no status line either, and settings
/// whose hooks cannot be edited have to be mended first.
fn offer_statusline(
    args: SetupArgs,
    (value, exe): (&Value, &str),
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> io::Result<bool> {
    let notes = settings::install(value, exe, false).notes;
    if settings::hooks_disabled(value) || notes.iter().any(|n| n.starts_with("leave hook")) {
        return Ok(false);
    }
    if args.yes {
        writeln!(out, "{NOT_ADDED}")?;
        return Ok(false);
    }
    writeln!(out, "{NO_STATUS_LINE}")?;
    ask(
        input,
        out,
        "Add a status line that prints nothing? Claude Code keeps an empty row for it.",
    )
}

fn install_flow(
    args: SetupArgs,
    env: &SetupEnv,
    (value, current): Loaded,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> io::Result<i32> {
    let path = env.paths.settings_file();
    let exe = match settings::valid_exe(env.exe) {
        Ok(exe) => exe,
        Err(reason) => return refuse(out, &format!("{reason}; nothing was changed")),
    };
    warn_exe(out, env)?;
    let wrap = wrap_choice(args, (&value, exe), input, out)?;
    let version = (env.claude_version)();
    let later = version.as_deref().is_some_and(settings::knows_later_events);
    let install = if later {
        settings::install
    } else {
        settings::install_without_later
    };
    let edit = install(&value, exe, wrap);
    print_edit(out, &edit)?;
    if !later {
        note_left_out(out, version.as_deref())?;
    }
    let disabled = settings::hooks_disabled(&value);
    if disabled {
        writeln!(
            out,
            "Claude Code runs no hooks while `disableAllHooks` is true; setup does not change \
             that key, so remove it from the settings yourself."
        )?;
    }
    // A skipped hook means ccworld is not set up; a skipped status line leaves the hooks working.
    let hooks_skipped = edit.notes.iter().any(|n| n.starts_with("leave hook"));
    if edit.changes.is_empty() {
        if hooks_skipped {
            let message = format!(
                "ccworld is not set up in {}: its hooks were skipped (see above); fix them and \
                 run setup again",
                path.display()
            );
            return refuse(out, &message);
        }
        // With hooks disabled the note above already says why ccworld is not working.
        if !disabled && edit.notes.is_empty() {
            writeln!(out, "ccworld is already set up in {}", path.display())?;
        } else if !disabled {
            writeln!(out, "Nothing was changed in {}.", path.display())?;
        }
        print_terminal_step(out, env)?;
        return Ok(0);
    }
    let question = format!("Apply these changes to {}?", path.display());
    if !args.yes && !ask(input, out, &question)? {
        writeln!(out, "Nothing changed.")?;
        return Ok(0);
    }
    let bytes = render(&edit.value);
    let written = Images::open(&env.paths.setup_dir(), env.uid).and_then(|images| {
        keep_images(&images, (&value, exe), current.as_deref())?;
        write_settings(&path, current.as_deref(), &bytes)?;
        Ok(images)
    });
    let images = match written {
        Ok(images) => images,
        Err(e) => {
            let message = format!("{}: {e}; nothing was changed", path.display());
            return refuse(out, &message);
        }
    };
    if let Err(e) = images.save_after(&bytes) {
        let message = format!(
            "{}: the settings were written, but the restore image was not saved ({e}); \
             `ccworld setup --remove` will still work but reformat the file",
            path.display()
        );
        return refuse(out, &message);
    }
    if hooks_skipped {
        writeln!(
            out,
            "Done, but some hooks were skipped (see above), so ccworld is only partly set up."
        )?;
        return Ok(1);
    }
    writeln!(
        out,
        "Done. New Claude Code sessions use the hooks; restart running ones."
    )?;
    print_terminal_step(out, env)?;
    writeln!(out, "Run `ccworld setup --remove` before uninstalling.")?;
    Ok(0)
}

/// Decides which `before` image the next restore will use, before the file changes: the
/// first one is kept while the file is still what ccworld last wrote; otherwise the images
/// are dropped and, if the file holds none of ours, the file as it is now becomes the
/// pristine copy.
fn keep_images(
    images: &Images,
    (value, exe): (&Value, &str),
    current: Option<&[u8]>,
) -> io::Result<()> {
    let intact = images.before()?.is_some() && images.after()?.as_deref() == current;
    if intact && current.is_some() {
        return Ok(());
    }
    images.clear()?;
    if has_ours(value, exe) {
        return Ok(());
    }
    let before = current.map_or(Before::Absent, |bytes| Before::Bytes(bytes.to_vec()));
    images.save_before(&before)?;
    Ok(())
}

fn remove_flow(
    args: SetupArgs,
    env: &SetupEnv,
    (value, current): Loaded,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> io::Result<i32> {
    let path = env.paths.settings_file();
    let exe = settings::valid_exe(env.exe).unwrap_or_default();
    let edit = settings::remove(&value, exe);
    print_edit(out, &edit)?;
    if edit.changes.is_empty() {
        writeln!(out, "ccworld is not set up in {}", path.display())?;
        return Ok(0);
    }
    let question = format!("Remove these changes from {}?", path.display());
    if !args.yes && !ask(input, out, &question)? {
        writeln!(out, "Nothing changed.")?;
        return Ok(0);
    }
    let restored = Images::open(&env.paths.setup_dir(), env.uid).and_then(|images| {
        let exact = restore_exactly(&images, (&path, exe), current.as_deref())?;
        if !exact {
            write_settings(&path, current.as_deref(), &render(&edit.value))?;
        }
        Ok((images, exact))
    });
    let (images, exact) = match restored {
        Ok(done) => done,
        Err(e) => {
            let message = format!("{}: {e}; nothing was changed", path.display());
            return refuse(out, &message);
        }
    };
    if let Err(e) = images.clear() {
        let message = format!(
            "{}: ccworld's changes were removed, but the saved copies were not deleted ({e})",
            path.display()
        );
        return refuse(out, &message);
    }
    if exact {
        writeln!(out, "Done. {} is back as it was.", path.display())?;
    } else {
        writeln!(
            out,
            "Done. {} was changed since setup, so it was reformatted with only ccworld's \
             entries taken out.",
            path.display()
        )?;
    }
    Ok(0)
}

/// Puts the saved `before` image back if the file is still what the last install wrote and
/// the image holds nothing of ccworld's; `false`, changing nothing, if it cannot.
fn restore_exactly(
    images: &Images,
    (path, exe): (&Path, &str),
    current: Option<&[u8]>,
) -> io::Result<bool> {
    let (Some(before), Some(after)) = (images.before()?, images.after()?) else {
        return Ok(false);
    };
    if current != Some(after.as_slice()) {
        return Ok(false);
    }
    match before {
        Before::Bytes(bytes) => {
            let trusted = parse_settings(Some(&bytes)).is_ok_and(|v| !has_ours(&v, exe));
            if trusted {
                write_settings(path, current, &bytes)?;
            }
            Ok(trusted)
        }
        Before::Absent => match delete_settings(path, &after) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::Unsupported => Ok(false),
            Err(e) => Err(e),
        },
    }
}

#[cfg(test)]
mod tests;
