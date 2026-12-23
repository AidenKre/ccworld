//! What reading a reply tells the history about its session beyond tokens: the folder and the
//! repository of its working directory.
//!
//! Must not know: files of the history, budgets, how lines are read.

use std::collections::BTreeMap;
use std::path::Path;

use crate::claude::repo;
use crate::tokens::{History, Label};

/// Looks for the repository of `session` in `cwd`, unless that is where it last looked, and
/// keeps its name. A directory with none leaves the name held.
pub(super) fn note_repo(
    history: &mut History,
    looked_in: &mut BTreeMap<String, String>,
    session: &str,
    cwd: String,
) {
    if looked_in.get(session) == Some(&cwd) {
        return;
    }
    if let Some(repo) = repo::name_of(Path::new(&cwd)) {
        history.set_repo(session, &repo);
    }
    looked_in.insert(session.to_owned(), cwd);
}

/// Sets the folder of `session` when it is not that already.
pub(super) fn note_folder(history: &mut History, session: &str, folder: String) {
    let known = history.sessions.get(session);
    if known.is_none_or(|held| held.label.folder != folder) {
        history.label(
            session,
            &Label {
                folder,
                ..Label::default()
            },
        );
    }
}
