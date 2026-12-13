//! A path held as the folder it is in and its file name, so that the many files of one folder
//! say the folder once. The two parts joined are the path byte for byte.
//!
//! Must not know: records, blocks, cursors.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Component, Path, PathBuf};

/// `path` cut after its last `/`: the folder with its separator, and what follows, the name.
/// Either may be empty.
pub(super) fn split(path: &[u8]) -> (&[u8], &[u8]) {
    let at = path.iter().rposition(|&b| b == b'/').map_or(0, |i| i + 1);
    path.split_at(at)
}

fn as_path(bytes: &[u8]) -> &Path {
    Path::new(OsStr::from_bytes(bytes))
}

/// The path of a `folder` and `name` from [`split`]; a copy only when both are there.
pub(super) fn join<'a>(folder: &'a [u8], name: &'a [u8]) -> Cow<'a, Path> {
    if name.is_empty() {
        return Cow::Borrowed(as_path(folder));
    }
    if folder.is_empty() {
        return Cow::Borrowed(as_path(name));
    }
    let mut bytes = Vec::with_capacity(folder.len() + name.len());
    bytes.extend_from_slice(folder);
    bytes.extend_from_slice(name);
    Cow::Owned(PathBuf::from(OsString::from_vec(bytes)))
}

/// How the path of `folder` and `name` orders against `file`, as two paths do, without
/// building it. A name that is no component of its own (empty, `.`, `..`) builds it.
pub(super) fn compare(folder: &[u8], name: &[u8], file: &Path) -> Ordering {
    if matches!(name, b"" | b"." | b"..") {
        return join(folder, name).as_ref().cmp(file);
    }
    let name = Component::Normal(OsStr::from_bytes(name));
    let file = file.as_os_str().as_bytes();
    // Folders equal byte for byte up to a separator are equal as components, so only what
    // follows is walked: a path that has the folder in front takes one step, not one for each
    // of its folders. A `.` or `/` that then begins either side would be read otherwise than
    // within the whole path, so such a pair is walked whole.
    let same = folder.iter().zip(file).take_while(|(a, b)| a == b).count();
    let from = file
        .get(..same)
        .and_then(|head| head.iter().rposition(|&b| b == b'/'))
        .map_or(0, |i| i + 1);
    let rests = (folder.get(from..), file.get(from..));
    match rests {
        (Some(f), Some(p)) if !begins_oddly(f) && !begins_oddly(p) => walk(f, name, p),
        _ => walk(folder, name, file),
    }
}

fn begins_oddly(rest: &[u8]) -> bool {
    matches!(rest.first(), Some(b'.' | b'/'))
}

/// The components of `folder` and `name` against those of `file`.
fn walk(folder: &[u8], name: Component<'_>, file: &[u8]) -> Ordering {
    as_path(folder)
        .components()
        .chain(std::iter::once(name))
        .cmp(as_path(file).components())
}

#[cfg(test)]
mod tests;
