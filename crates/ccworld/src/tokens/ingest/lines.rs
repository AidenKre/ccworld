//! What one transcript line adds to the history: a reply's tokens and what they went to, a
//! compaction, the folder a session works in, and the prompt the requests after it belong to.
//!
//! Must not know: which files there are, budgets, the file format of the history, pixels.

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;

use super::FileMeta;
use super::notes::{note_folder, note_repo};
use crate::claude::transcript::marks::{Starter, helper_meta, prompt};
use crate::claude::transcript::tools;
use crate::claude::transcript::usage::{ReplyReader, compaction};
use crate::tokens::spend::{Helper, UNKNOWN};
use crate::tokens::{History, Ledger, count, count_compaction, id_hash};

/// Counts what `line`, read from `file` by `reader`, adds into `history`; whether any total
/// changed. `started` holds the latest prompt's starter of the file's own stream and of its
/// inline sidechain, and is moved on by a prompt line. `helper` is the helper whose file it
/// is, if it is a subagent's. `calls` holds the names of the calls read lately from the file,
/// for the results that follow them.
pub(super) fn take(
    into: &mut Into<'_>,
    file: &FileMeta,
    reader: &mut ReplyReader,
    started: &mut [Starter; 2],
    helper: Option<&Helper>,
    calls: &mut RecentCalls,
    line: &str,
) -> bool {
    let used_tools = take_tools(into, file, calls, line);
    let (history, ledger) = (&mut *into.history, &mut *into.ledger);
    let Some(reply) = reader.line(line) else {
        if let Some(mark) = compaction(line) {
            return count_compaction(history, ledger, into.path, file.session(), &mark)
                || used_tools;
        }
        if let Some(p) = prompt(line) {
            started[usize::from(p.sidechain && !file.subagent)] = p.starter;
        }
        return used_tools;
    };
    let admitted = count(history, ledger, into.path, file.session(), &reply);
    if !admitted {
        return used_tools;
    }
    let stream = usize::from(reply.subagent && !file.subagent);
    history.add_spend(file.session(), &reply, started[stream], helper);
    if let Some(folder) = reply.cwd_folder {
        note_folder(history, file.session(), folder);
    }
    if let (true, Some(cwd)) = (into.find_repos, reply.cwd) {
        note_repo(history, into.looked_in, file.session(), cwd);
    }
    true
}

/// How many calls a file's reader remembers the tool of. A result follows its call within a
/// few lines; calls made at once are a few dozen at the most.
const REMEMBERED_CALLS: usize = 256;

/// The tool name of each call read lately from one file, newest last. A reader resumed part
/// way has forgotten them: a result whose call is not here counts under `unknown`.
#[derive(Default)]
pub(super) struct RecentCalls(VecDeque<(String, String)>);

impl RecentCalls {
    fn note(&mut self, id: &str, name: &str) {
        self.0.push_back((id.to_owned(), name.to_owned()));
        if self.0.len() > REMEMBERED_CALLS {
            self.0.pop_front();
        }
    }

    fn name(&self, id: &str) -> &str {
        let found = self.0.iter().rev().find(|(seen, _)| seen == id);
        found.map_or(UNKNOWN, |(_, name)| name.as_str())
    }
}

/// Counts the tool calls and results of `line`, each once however many files hold a copy of
/// it; whether any was counted.
fn take_tools(into: &mut Into<'_>, file: &FileMeta, calls: &mut RecentCalls, line: &str) -> bool {
    let mut counted = false;
    for call in tools::calls(line) {
        calls.note(&call.id, &call.name);
        if into
            .ledger
            .admit_key(into.path, &format!("tool_use {}", call.id))
        {
            into.history.add_tool_call(file.session(), &call);
            counted = true;
        }
    }
    for result in tools::results(line) {
        if into
            .ledger
            .admit_key(into.path, &format!("tool_result {}", result.id))
        {
            let name = calls.name(&result.id);
            into.history.add_tool_result(file.session(), name, &result);
            counted = true;
        }
    }
    counted
}

/// What a line is counted into: the history, the ledger, where the repository of each
/// session was last looked for, and whether to look for it at all.
pub(super) struct Into<'a> {
    /// The totals.
    pub(super) history: &'a mut History,
    /// The ids that make counting exactly-once.
    pub(super) ledger: &'a mut Ledger,
    /// By session, the working directory its repository was last looked for in.
    pub(super) looked_in: &'a mut BTreeMap<String, String>,
    /// Whether a reply's working directory is searched for its repository; off, no directory
    /// is touched (see `Collector::find_repos`).
    pub(super) find_repos: bool,
    /// The path of the file being read.
    pub(super) path: &'a Path,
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
