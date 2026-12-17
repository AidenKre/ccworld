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

/// A path to find among held ones, looked over once so that each comparison is short.
pub(super) struct Probe<'a> {
    path: &'a Path,
    bytes: &'a [u8],
    /// The bytes from here on hold no doubled slash and no component that starts with `.`;
    /// past the end when the path ends in a slash.
    plain_from: usize,
}

impl<'a> Probe<'a> {
    /// The probe of `path`.
    pub(super) fn new(path: &'a Path) -> Probe<'a> {
        let bytes = path.as_os_str().as_bytes();
        let plain_from = if bytes.ends_with(b"/") {
            usize::MAX
        } else {
            bytes
                .windows(2)
                .rposition(|w| matches!(w, [b'/', b'/' | b'.']))
                .map_or(0, |at| at + 1)
        };
        Probe {
            path,
            bytes,
            plain_from,
        }
    }
}

/// How the path of `folder` and `name` orders against the probe's, as two paths do, without
/// building it. A name that is no component of its own (empty, `.`, `..`) builds it.
pub(super) fn compare(folder: &[u8], name: &[u8], probe: &Probe<'_>) -> Ordering {
    if matches!(name, b"" | b"." | b"..") {
        return join(folder, name).as_ref().cmp(probe.path);
    }
    let file = probe.bytes;
    // Folders equal byte for byte up to a separator are equal as components, so only what
    // follows is looked at: a path that has the folder in front takes one step, not one for
    // each of its folders.
    let same = common(folder, file);
    let from = file
        .get(..same)
        .and_then(|head| head.iter().rposition(|&b| b == b'/'))
        .map_or(0, |i| i + 1);
    let rests = (folder.get(from..), file.get(from..));
    if let (Some(f), Some(p)) = rests
        && from >= probe.plain_from
        && !matches!(p.first(), None | Some(b'.' | b'/'))
        && !name.contains(&b'/')
        && plain_folder(f)
    {
        return ordered_joined(f, name, p);
    }
    let name = Component::Normal(OsStr::from_bytes(name));
    // A `.` or `/` that begins either side would be read otherwise than within the whole
    // path, so such a pair is walked whole.
    match rests {
        (Some(f), Some(p)) if !begins_oddly(f) && !begins_oddly(p) => walk(f, name, p),
        _ => walk(folder, name, file),
    }
}

/// How many bytes `a` and `b` have in common at the start, eight at a time.
fn common(a: &[u8], b: &[u8]) -> usize {
    let mut at = 0;
    for (x, y) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0) {
        let differ = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
        if differ != 0 {
            return at + usize::try_from(differ.trailing_zeros() / 8).unwrap_or_default();
        }
        at += 8;
    }
    let (a, b) = (
        a.get(at..).unwrap_or_default(),
        b.get(at..).unwrap_or_default(),
    );
    at + a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Whether `folder`, as [`split`] ends it, is plain components each followed by one slash,
/// none starting with `.`.
fn plain_folder(folder: &[u8]) -> bool {
    folder.is_empty()
        || folder.ends_with(b"/")
            && !matches!(folder.first(), Some(b'.' | b'/'))
            && !folder.windows(2).any(|w| matches!(w, [b'/', b'/' | b'.']))
}

/// How `a` orders against `b` when each is plain: as bytes do, except that a `/` is below
/// every other byte (the component ended) and a side that has ended is below the other.
fn ordered(a: &[u8], b: &[u8]) -> Ordering {
    match a.iter().zip(b).find(|(x, y)| x != y) {
        Some((b'/', _)) => Ordering::Less,
        Some((_, b'/')) => Ordering::Greater,
        Some((x, y)) => x.cmp(y),
        None => a.len().cmp(&b.len()),
    }
}

/// [`ordered`] for `folder` and `name` joined against `file`, without joining them.
fn ordered_joined(folder: &[u8], name: &[u8], file: &[u8]) -> Ordering {
    let Some((head, tail)) = file.split_at_checked(folder.len()) else {
        return ordered(folder, file);
    };
    ordered(folder, head).then_with(|| ordered(name, tail))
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

/// What [`compare`] was before it read plain paths by their bytes.
#[cfg(test)]
fn compare_by_components(folder: &[u8], name: &[u8], file: &Path) -> Ordering {
    if matches!(name, b"" | b"." | b"..") {
        return join(folder, name).as_ref().cmp(file);
    }
    let name = Component::Normal(OsStr::from_bytes(name));
    let file = file.as_os_str().as_bytes();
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

#[cfg(test)]
mod tests;
