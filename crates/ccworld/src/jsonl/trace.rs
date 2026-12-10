//! What a reader of a followed file tells the debug log when it cannot read the file or meets
//! a line it cannot use: the file as a short hash, the line's place, and a kind, never the
//! line.
//!
//! Must not know: Claude Code's file formats; the caller says what is wrong with a line.

use std::io::{self, ErrorKind};
use std::path::Path;

use crate::debug::redact::file_id;
use crate::debug::{self, Level, field};

/// The file as the log names it.
fn named(path: &Path) -> String {
    file_id(&path.to_string_lossy())
}

/// Notes the outcome of a read of `path` for the log. The first failure, and a failure of
/// another kind, is written at warn under `area` as `read_failed` with the error's kind;
/// a file that stays unreadable is not written again each poll, and a read that works makes
/// the next failure count as a first.
pub(crate) fn read_result<T>(
    area: &str,
    path: &Path,
    failing: &mut Option<ErrorKind>,
    result: &io::Result<T>,
) {
    let now = result.as_ref().err().map(io::Error::kind);
    if now.is_some() && now != *failing {
        debug::log(Level::Warn, area, "read_failed", || {
            vec![
                field("file", named(path)),
                field("kind", format!("{:?}", now.unwrap_or(ErrorKind::Other))),
            ]
        });
    }
    *failing = now;
}

/// Writes that line `line` of `path` cannot be used, and what kind of trouble it is. The
/// line's text is never written.
pub(crate) fn bad_line(area: &str, path: &Path, line: u64, kind: &str) {
    debug::log(Level::Warn, area, "bad_line", || {
        vec![
            field("file", named(path)),
            field("line", line),
            field("kind", kind),
        ]
    });
}

#[cfg(test)]
mod tests;
