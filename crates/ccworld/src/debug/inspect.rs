//! Reading the log back for people: where it is, and its last lines.
//!
//! Must not know: how lines are written beyond their names and shape.

use std::path::Path;

use super::files::list;
use super::line::{printable, readable};
use crate::sys::read_capped_bytes;

/// The most bytes read from one log file; the writer's cap is far below it.
const READ_CAP: u64 = 16 << 20;

/// Where the log is kept and which file is the newest, as two lines of text.
pub fn path_report(dir: &Path) -> String {
    let newest = list(dir)
        .pop()
        .map_or_else(|| "none yet".to_string(), |p| p.display().to_string());
    format!("directory: {}\nnewest: {newest}", dir.display())
}

/// The last `count` lines of the log in `dir`, oldest first, readable and safe to print (no
/// control characters but tabs), going back through older files when the newest has too few. A
/// file that cannot be read is skipped.
pub fn tail(dir: &Path, count: usize) -> Vec<String> {
    let mut newest_first: Vec<String> = Vec::new();
    for path in list(dir).iter().rev() {
        if newest_first.len() >= count {
            break;
        }
        let Ok(Some(bytes)) = read_capped_bytes(path, READ_CAP) else {
            continue;
        };
        // A byte that is not text (a line cut in the middle of a character, say) spoils only
        // its own line.
        let text = String::from_utf8_lossy(&bytes);
        let missing = count - newest_first.len();
        newest_first.extend(
            text.lines()
                .rev()
                .take(missing)
                .map(|line| printable(&readable(line))),
        );
    }
    newest_first.reverse();
    newest_first
}

#[cfg(test)]
mod tests;
