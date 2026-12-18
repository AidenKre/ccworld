//! Reading a listed file's project folder and name straight from the bytes of its path, for
//! the paths the tree builds, which have no empty, `.` or `..` component.
//!
//! Must not know: what the parts are used for.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// A file's path cut into the parts the listing needs.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Parts<'a> {
    /// The path without its last component and the `/` before it.
    pub dir: &'a [u8],
    /// The second component below the projects folder: a session's file name, or the name of
    /// the session's folder.
    pub second: &'a [u8],
    /// The last component.
    pub name: &'a [u8],
    /// `second` is a folder: there are more than two components below the projects folder.
    pub deeper: bool,
}

/// The file `name` in the folder `dir` below `projects`, cut into parts, or `None` for every
/// folder whose components are not plain bytes between single slashes below `projects`, for a
/// name that is empty, `.`, `..` or holds a `/` (so the caller reads the path as components),
/// and for a file with fewer than two components below `projects`.
pub(super) fn split<'a>(projects: &Path, dir: &'a Path, name: &'a str) -> Option<Parts<'a>> {
    let (projects, dir) = (projects.as_os_str().as_bytes(), dir.as_os_str().as_bytes());
    // A projects folder written with a trailing slash (or as nothing) compares as components
    // otherwise than as bytes.
    if projects.is_empty() || projects.ends_with(b"/") {
        return None;
    }
    if matches!(name, "" | "." | "..") || name.contains('/') {
        return None;
    }
    let rest = dir.strip_prefix(projects)?.strip_prefix(b"/")?;
    let mut count = 0_usize;
    let mut second = None;
    for part in rest.split(|&b| b == b'/') {
        if matches!(part, b"" | b"." | b"..") {
            return None;
        }
        if count == 1 {
            second = Some(part);
        }
        count += 1;
    }
    Some(Parts {
        dir,
        second: second.unwrap_or(name.as_bytes()),
        name: name.as_bytes(),
        deeper: count > 1,
    })
}

/// The path of `bytes`, which the folders of a listing hold.
pub(super) fn path_of(bytes: &[u8]) -> &Path {
    Path::new(OsStr::from_bytes(bytes))
}

#[cfg(test)]
mod tests;
