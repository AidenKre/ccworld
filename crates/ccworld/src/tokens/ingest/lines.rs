//! What one transcript line adds to the history: a reply's tokens and what they went to, a
//! compaction, the folder a session works in, and the prompt the requests after it belong to.
//!
//! Must not know: which files there are, budgets, the file format of the history, pixels.

use std::collections::BTreeMap;
use std::path::Path;

use super::FileMeta;
use super::notes::{note_folder, note_repo};
use crate::claude::transcript::marks::{Starter, helper_meta, prompt};
use crate::claude::transcript::usage::{ReplyReader, compaction};
use crate::tokens::spend::Helper;
use crate::tokens::{History, Ledger, count, count_compaction, id_hash};

/// Counts what `line`, read from `file` by `reader`, adds into `history`; whether any total
/// changed. `started` holds the latest prompt's starter of the file's own stream and of its
/// inline sidechain, and is moved on by a prompt line. `helper` is the helper whose file it
/// is, if it is a subagent's.
pub(super) fn take(
    into: &mut Into<'_>,
    file: &FileMeta,
    reader: &mut ReplyReader,
    started: &mut [Starter; 2],
    helper: Option<&Helper>,
    line: &str,
) -> bool {
    let (history, ledger) = (&mut *into.history, &mut *into.ledger);
    let Some(reply) = reader.line(line) else {
        if let Some(mark) = compaction(line) {
            return count_compaction(history, ledger, &file.path, &file.session, &mark);
        }
        if let Some(p) = prompt(line) {
            started[usize::from(p.sidechain && !file.subagent)] = p.starter;
        }
        return false;
    };
    let admitted = count(history, ledger, &file.path, &file.session, &reply);
    if !admitted {
        return false;
    }
    let stream = usize::from(reply.subagent && !file.subagent);
    history.add_spend(&file.session, &reply, started[stream], helper);
    if let Some(folder) = reply.cwd_folder {
        note_folder(history, &file.session, folder);
    }
    if let Some(cwd) = reply.cwd {
        note_repo(history, into.looked_in, &file.session, cwd);
    }
    true
}

/// What a line is counted into: the history, the ledger, and where the repository of each
/// session was last looked for.
pub(super) struct Into<'a> {
    /// The totals.
    pub(super) history: &'a mut History,
    /// The ids that make counting exactly-once.
    pub(super) ledger: &'a mut Ledger,
    /// By session, the working directory its repository was last looked for in.
    pub(super) looked_in: &'a mut BTreeMap<String, String>,
}

/// The helper whose transcript is at `path`: known by a hash of its file name, with the kind
/// and model its meta file gives.
pub(super) fn helper(path: &Path) -> Helper {
    let name = path.file_name().map(|n| n.to_string_lossy());
    let meta = helper_meta(path);
    Helper {
        key: format!("{:016x}", id_hash(name.as_deref().unwrap_or(""))),
        label: meta.label,
        model: meta.model,
    }
}
