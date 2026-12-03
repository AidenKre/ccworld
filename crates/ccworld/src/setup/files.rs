//! The edits `setup` makes to files, each shown first and restorable byte for byte (ADR 0007).
//!
//! Writes the user's `settings.json` at the file a symlink points to, so a dotfile manager's
//! link survives; refuses a read-only target; and checks just before the rename that nobody
//! (Claude Code writes this file too) changed it since it was read. Keeps the images a restore
//! needs, private to the user because settings may hold API keys: the first `before` image is
//! never replaced, so a second install cannot lose the pristine copy.
//!
//! Must not know: terminal bytes, or what the settings say beyond refusing duplicate keys.

use crate::sys::{TEMP_SEQ, create_temp, ensure_private_dir, read_capped_bytes, write_atomic};
use std::fs::{self, File, Permissions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The largest settings file or image read whole: far above any real settings file.
const MAX_SETTINGS: u64 = 16 << 20;

/// The mode of a settings file that did not exist, and of every image.
const PRIVATE: u32 = 0o600;

/// What a write finds when the file is not the one its edit started from.
const RACE: &str = "settings changed while editing, run again";

const BEFORE_JSON: &str = "settings.before.json";
const BEFORE_ABSENT: &str = "settings.before.absent";
const AFTER_JSON: &str = "settings.after.json";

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
fn create_new_from(tmp: &Path, target: &Path) -> io::Result<()> {
    if link_new(tmp, target)? {
        return Ok(());
    }
    let message = format!("{RACE}: {} was created meanwhile", target.display());
    Err(io::Error::new(ErrorKind::AlreadyExists, message))
}

/// Removes the file at [`resolve_target`]`(path)` if it still holds `expected`, which must be
/// ccworld's own after-image; otherwise changes nothing and fails as [`write_settings`] does.
///
/// A `path` that is a symlink is refused with `Unsupported`, changing nothing: deleting the
/// file a dotfile manager links to would leave a dangling link, so the caller takes its edits
/// out with [`write_settings`] instead.
pub fn delete_settings(path: &Path, expected: &[u8]) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        let message = format!("{} is a symlink; it is not deleted", path.display());
        return Err(io::Error::new(ErrorKind::Unsupported, message));
    }
    let target = resolve_target(path)?;
    check_unchanged(path, &target, Some(expected))?;
    fs::remove_file(&target)?;
    sync_dir(&target)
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
fn check_unchanged(path: &Path, target: &Path, expected: Option<&[u8]>) -> io::Result<()> {
    if resolve_target(path)? != target || read_whole(target)?.as_deref() != expected {
        return Err(io::Error::other(RACE));
    }
    Ok(())
}

/// The bytes of `path`, `None` if nothing is there; `InvalidData` if something is there that
/// cannot be read whole, so it is never mistaken for absence.
fn read_whole(path: &Path) -> io::Result<Option<Vec<u8>>> {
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
fn sync_dir(file: &Path) -> io::Result<()> {
    File::open(file.parent().ok_or(ErrorKind::InvalidInput)?)?.sync_all()
}

/// Writes `bytes` to `path` whole, only if nothing is there yet: `false`, changing nothing, if
/// something is.
///
/// The bytes are synced in a temp file and then hard-linked into place, which fails rather
/// than replaces, so a crash mid-write never leaves a partial copy under the final name.
fn publish_new(path: &Path, bytes: &[u8]) -> io::Result<bool> {
    let name = path.file_name().ok_or(ErrorKind::InvalidInput)?;
    let (tmp, mut file) = create_temp(path, name, PRIVATE, &TEMP_SEQ)?;
    let linked = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| link_new(&tmp, path));
    // The link, if made, holds the bytes; a temp name left behind is not worth failing for.
    fs::remove_file(&tmp).ok();
    if !linked? {
        return Ok(false);
    }
    sync_dir(path)?;
    Ok(true)
}

/// Hard-links `tmp` to `path`, which fails rather than replaces: `false` if something is at
/// `path`.
fn link_new(tmp: &Path, path: &Path) -> io::Result<bool> {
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

/// The settings file as it was before ccworld first changed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Before {
    /// The file held these bytes.
    Bytes(Vec<u8>),
    /// There was no file.
    Absent,
}

/// The images of the settings file a restore needs, kept in one private directory:
/// `settings.before.json` or `settings.before.absent`, and `settings.after.json`.
pub struct Images {
    /// The directory, checked private by [`Images::open`].
    dir: PathBuf,
}

impl Images {
    /// Creates `dir` if needed and checks it is a directory of `uid`'s that nobody else can
    /// write (see [`ensure_private_dir`]).
    pub fn open(dir: &Path, uid: u32) -> io::Result<Images> {
        ensure_private_dir(dir, uid)?;
        Ok(Images {
            dir: dir.to_path_buf(),
        })
    }

    /// The saved `before` image; `None` if none was saved.
    pub fn before(&self) -> io::Result<Option<Before>> {
        if fs::symlink_metadata(self.dir.join(BEFORE_ABSENT)).is_ok() {
            return Ok(Some(Before::Absent));
        }
        Ok(read_whole(&self.dir.join(BEFORE_JSON))?.map(Before::Bytes))
    }

    /// The saved `after` image: the bytes the last install wrote. `None` if none was saved.
    pub fn after(&self) -> io::Result<Option<Vec<u8>>> {
        read_whole(&self.dir.join(AFTER_JSON))
    }

    /// Saves `before` (mode 0600) unless a `before` image exists: `false`, changing nothing,
    /// if one does, so the first, pristine copy is the one kept.
    ///
    /// Setup must call this before [`write_settings`] changes the file, or the pristine copy
    /// is lost. Fails, naming the directory, on a file system without hard links.
    pub fn save_before(&self, before: &Before) -> io::Result<bool> {
        if self.before()?.is_some() {
            return Ok(false);
        }
        match before {
            Before::Bytes(bytes) => publish_new(&self.dir.join(BEFORE_JSON), bytes),
            Before::Absent => publish_new(&self.dir.join(BEFORE_ABSENT), b""),
        }
    }

    /// Saves `bytes` as the `after` image (mode 0600), replacing any earlier one in one step.
    pub fn save_after(&self, bytes: &[u8]) -> io::Result<()> {
        let path = self.dir.join(AFTER_JSON);
        write_atomic(&path, bytes, PRIVATE)?;
        sync_dir(&path)
    }

    /// Removes every image; images already gone are not an error.
    pub fn clear(&self) -> io::Result<()> {
        for name in [BEFORE_JSON, BEFORE_ABSENT, AFTER_JSON] {
            match fs::remove_file(self.dir.join(name)) {
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
