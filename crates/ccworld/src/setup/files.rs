//! What `setup` keeps and takes away around its edits (ADR 0007): the images a restore needs,
//! private to the user because settings may hold API keys (the first `before` image is never
//! replaced, so a second install cannot lose the pristine copy), and the removal of a settings
//! file ccworld itself created. The guarded write is [`crate::claude::settings_write`].
//!
//! Must not know: terminal bytes, or what the settings say.

use crate::claude::settings_write::{
    PRIVATE, check_unchanged, link_new, read_whole, resolve_target, sync_dir,
};
use crate::sys::{TEMP_SEQ, create_temp, ensure_private_dir, write_atomic};
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

const BEFORE_JSON: &str = "settings.before.json";
const BEFORE_ABSENT: &str = "settings.before.absent";
const AFTER_JSON: &str = "settings.after.json";

/// Removes the file at [`resolve_target`]`(path)` if it still holds `expected`, which must be
/// ccworld's own after-image; otherwise changes nothing and fails as
/// [`write_settings`](crate::claude::settings_write::write_settings) does.
///
/// A `path` that is a symlink is refused with `Unsupported`, changing nothing: deleting the
/// file a dotfile manager links to would leave a dangling link, so the caller takes its edits
/// out with [`write_settings`](crate::claude::settings_write::write_settings) instead.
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
    /// Setup must call this before [`write_settings`](crate::claude::settings_write::write_settings)
    /// changes the file, or the pristine copy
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
