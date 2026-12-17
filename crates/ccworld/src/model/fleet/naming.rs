//! The display names of a fleet's live sessions: worked out from the files, the transcript
//! branches and the renames, and kept until one of them changes.
//!
//! Must not know: the UI, how a name is cut to fit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Fleet;
use crate::claude::sessions::SessionFile;
use crate::model::names::{NameInput, base_name, display_names};
use crate::text;

impl Fleet {
    /// What the naming rules need to know about live session `id`, whose file is `f` and whose
    /// working directory cleaned for display is `cwd`.
    fn name_input<'a>(&'a self, id: &'a str, f: &'a SessionFile, cwd: &'a Path) -> NameInput<'a> {
        NameInput {
            id,
            cwd,
            claude_name: f.name.as_deref(),
            name_source: f.name_source.as_deref(),
            branch: self.facts.get(id).and_then(|x| x.branch.as_deref()),
            custom: self.custom.get(id).map(String::as_str),
            started_ms: f.started_at_ms.unwrap_or(u64::MAX),
        }
    }

    /// Display names of the live sessions but the keeper's, by id: a ship is not told apart
    /// from a session that is not drawn as one. Worked out afresh, whatever is kept.
    pub(super) fn compute_names(&self) -> BTreeMap<String, String> {
        let ships = || self.files.iter().filter(|(_, f)| !self.is_keeper(f));
        let cwds: BTreeMap<&String, PathBuf> =
            ships().map(|(id, f)| (id, display_cwd(f))).collect();
        let inputs: Vec<NameInput> = ships()
            .map(|(id, f)| self.name_input(id, f, &cwds[id]))
            .collect();
        display_names(&inputs)
    }

    /// Works the kept names out again if something they are made from changed.
    pub(super) fn keep_names(&mut self) {
        if self.names_stale {
            self.names = self.compute_names();
            self.names_stale = false;
        }
    }

    /// The display name of live session `id`.
    #[must_use]
    pub fn name_of(&self, id: &str) -> Option<String> {
        self.names.get(id).cloned()
    }

    /// The name the rename editor starts from for live session `id`: its rename, else Claude's
    /// name, else its folder, before clashes are told apart and before any cut for the screen.
    #[must_use]
    pub fn edit_name_of(&self, id: &str) -> Option<String> {
        let (id, f) = self.files.get_key_value(id)?;
        Some(base_name(&self.name_input(id, f, &display_cwd(f))))
    }
}

/// The session's working directory as it may be stored and drawn (R22).
pub(super) fn display_cwd(file: &SessionFile) -> PathBuf {
    PathBuf::from(text::clean(&file.cwd.to_string_lossy()))
}
