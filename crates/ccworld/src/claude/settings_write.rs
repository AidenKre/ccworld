//! The guarded write of a Claude Code settings file: at the file a symlink points to, never over
//! a read-only one or over a change made since it was read, and never with a key twice in one
//! object (docs/decisions/0007).
//!
//! Must not know: who asks for the write, what the settings say beyond refusing duplicate keys,
//! or where copies for a restore are kept.

use crate::sys::{TEMP_SEQ, create_temp, read_capped_bytes};
use std::fs::{self, File, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The largest settings file or image read whole: far above any real settings file.
pub(crate) const MAX_SETTINGS: u64 = 16 << 20;

/// The mode of a settings file that did not exist, and of every image.
pub(crate) const PRIVATE: u32 = 0o600;

/// What a write finds when the file is not the one its edit started from.
const RACE: &str = "settings changed while editing, run again";

/// The file a write to `path` changes: `path` with every link followed, or, when nothing is at
/// `path`, its name in its directory with links followed.
///
/// `Err` when the directory is missing or is not one, when `path` is a link to nothing, when
/// the target is not a regular file, and (`PermissionDenied`) when the target or its directory
/// has no owner write bit, as in the Nix store.
pub fn resolve_target(path: &Path) -> io::Result<PathBuf> {
    // Any other reason the path cannot be looked at resurfaces when its directory is.
    let target = if fs::symlink_metadata(path).is_ok() {
        fs::canonicalize(path)?
    } else {
        let name = path.file_name().ok_or(ErrorKind::InvalidInput)?;
        let parent = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        };
        fs::canonicalize(parent)?.join(name)
    };
    let dir = target.parent().ok_or(ErrorKind::InvalidInput)?;
    if fs::metadata(dir)?.mode() & 0o200 == 0 {
        return Err(read_only(dir));
    }
    // A target that cannot be looked at is left for the write itself to fail on.
    match fs::metadata(&target).ok() {
        Some(meta) if !meta.is_file() => Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("{} is not a regular file", target.display()),
        )),
        Some(meta) if meta.mode() & 0o200 == 0 => Err(read_only(&target)),
        _ => Ok(target),
    }
}

fn read_only(path: &Path) -> io::Error {
    let message = format!("{} is read-only", path.display());
    io::Error::new(ErrorKind::PermissionDenied, message)
}

/// Replaces the file at [`resolve_target`]`(path)` with `bytes`, keeping its mode (0600 for a
/// new file).
///
/// `expected` is what the edit started from (`None`: there was no file). If the file is
/// anything else just before it is replaced, or `path` now leads elsewhere, nothing changes
/// and the `Err` says "settings changed while editing, run again"; a file that appears in
/// place of an absent one is never overwritten (`AlreadyExists`). `bytes` must be JSON
/// (`InvalidData` otherwise). Settings with a key twice in one object, before or after, are
/// refused, because an edit to one copy of such a key may not be the copy Claude Code reads.
/// No temp file is left behind.
pub fn write_settings(path: &Path, expected: Option<&[u8]>, bytes: &[u8]) -> io::Result<()> {
    if let Some(expected) = expected {
        refuse_duplicate_keys(expected)?;
    }
    match std::str::from_utf8(bytes).map(ccworld_json::parse) {
        Ok(Ok(value)) if value.duplicate_keys() => return Err(duplicate_keys()),
        Ok(Ok(_)) => {}
        _ => {
            let message = "the new settings are not JSON; nothing was written";
            return Err(io::Error::new(ErrorKind::InvalidData, message));
        }
    }
    let target = resolve_target(path)?;
    // A target that is there but cannot be looked at fails the comparison before the rename.
    let mode = fs::metadata(&target).map_or(PRIVATE, |meta| meta.mode() & 0o7777);
    let name = target.file_name().ok_or(ErrorKind::InvalidInput)?;
    let (tmp, mut file) = create_temp(&target, name, PRIVATE, &TEMP_SEQ)?;
    let written = file
        .set_permissions(Permissions::from_mode(mode))
        .and_then(|()| file.write_all(bytes))
        .and_then(|()| file.sync_all())
        .and_then(|()| check_unchanged(path, &target, expected))
        .and_then(|()| match expected {
            Some(_) => fs::rename(&tmp, &target),
            None => create_new_from(&tmp, &target),
        });
    // After a rename the temp name is gone; after a link or a failure it is still there, and
    // the write's own result is the one worth reporting.
    fs::remove_file(&tmp).ok();
    written?;
    sync_dir(&target)
}

/// Puts `tmp` in place at `target` only if nothing is there, so a file Claude Code created
/// after the comparison is never overwritten.
pub(crate) fn create_new_from(tmp: &Path, target: &Path) -> io::Result<()> {
    if link_new(tmp, target)? {
        return Ok(());
    }
    let message = format!("{RACE}: {} was created meanwhile", target.display());
    Err(io::Error::new(ErrorKind::AlreadyExists, message))
}

fn refuse_duplicate_keys(bytes: &[u8]) -> io::Result<()> {
    let parsed = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| ccworld_json::parse(text).ok());
    if parsed.is_some_and(|value| value.duplicate_keys()) {
        return Err(duplicate_keys());
    }
    Ok(())
}

fn duplicate_keys() -> io::Error {
    let message = "settings have the same key twice in one object; remove one copy and run again";
    io::Error::new(ErrorKind::InvalidData, message)
}

/// `Ok` if `path` still leads to `target` and `target` holds `expected`.
pub(crate) fn check_unchanged(
    path: &Path,
    target: &Path,
    expected: Option<&[u8]>,
) -> io::Result<()> {
    if resolve_target(path)? != target || read_whole(target)?.as_deref() != expected {
        return Err(io::Error::other(RACE));
    }
    Ok(())
}

/// The bytes of `path`, `None` if nothing is there; `InvalidData` if something is there that
/// cannot be read whole, so it is never mistaken for absence.
pub(crate) fn read_whole(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match read_capped_bytes(path, MAX_SETTINGS)? {
        Some(bytes) => Ok(Some(bytes)),
        None if fs::symlink_metadata(path).is_ok() => Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("{} is too large or not a regular file", path.display()),
        )),
        None => Ok(None),
    }
}

/// Makes a rename or removal in `file`'s directory survive a crash.
pub(crate) fn sync_dir(file: &Path) -> io::Result<()> {
    File::open(file.parent().ok_or(ErrorKind::InvalidInput)?)?.sync_all()
}

/// Hard-links `tmp` to `path`, which fails rather than replaces: `false` if something is at
/// `path`.
pub(crate) fn link_new(tmp: &Path, path: &Path) -> io::Result<bool> {
    match fs::hard_link(tmp, path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => {
            let dir = path.parent().unwrap_or(path).display();
            let message = format!(
                "cannot hard-link a new file into {dir} ({e}); ccworld needs a file system \
                 there that supports hard links"
            );
            Err(io::Error::new(e.kind(), message))
        }
    }
}
