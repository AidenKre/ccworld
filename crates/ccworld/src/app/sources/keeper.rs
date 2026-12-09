//! Which live session is the keeper: the one in the process the keeper's tab was launched as,
//! as the launch record says (docs/decisions/0043). Never by name or folder.
//!
//! Must not know: where the record is or how it is written, how start times are found.

use std::collections::BTreeMap;

use ccworld_term::tab::Launched;

use crate::claude::sessions::SessionFile;

/// Seconds a process may seem to have started after the record was written: a start time
/// worked out from `ps` elapsed time is whole seconds and may round up.
pub const SLACK_S: u64 = 2;

/// The pid of the keeper among the session `files`, given the last `launch` and the start
/// second of each live process in `starts`.
///
/// With a pid on record, that process is the keeper while it is alive, has a session file and
/// started by the time the record was written: a later process with the same pid is another
/// session. Its session id may have changed since (`/clear`, resume). While the pid is not
/// known, the session that still has the launched id is the keeper.
#[must_use]
pub fn keeper_pid(
    launch: Option<&Launched>,
    files: &[SessionFile],
    starts: &BTreeMap<u32, u64>,
) -> Option<u32> {
    let launch = launch?;
    let Some(pid) = launch.pid else {
        return files
            .iter()
            .find(|f| f.session_id == launch.session)
            .map(|f| f.pid);
    };
    let started = *starts.get(&pid)?;
    let ours = started <= launch.written_s.saturating_add(SLACK_S);
    (ours && files.iter().any(|f| f.pid == pid)).then_some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const WRITTEN_S: u64 = 1_000;

    fn file(pid: u32, id: &str) -> SessionFile {
        SessionFile {
            pid,
            session_id: id.to_owned(),
            cwd: PathBuf::from("/work/keeper"),
            name: Some("keeper".to_owned()),
            name_source: None,
            status: None,
            started_at_ms: None,
            status_updated_at_ms: None,
        }
    }

    fn launch(pid: Option<u32>) -> Launched {
        Launched {
            session: "launched".to_owned(),
            pid,
            written_s: WRITTEN_S,
        }
    }

    fn starts(pairs: &[(u32, u64)]) -> BTreeMap<u32, u64> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn the_recorded_process_is_the_keeper_whatever_its_session_id_now_is() {
        let files = [file(10, "other"), file(20, "after-clear")];
        let live = starts(&[(10, 900), (20, 990)]);
        assert_eq!(keeper_pid(Some(&launch(Some(20))), &files, &live), Some(20));
    }

    #[test]
    fn a_process_that_started_after_the_record_is_another_with_the_same_pid() {
        let files = [file(20, "launched")];
        let at = |start| keeper_pid(Some(&launch(Some(20))), &files, &starts(&[(20, start)]));
        assert_eq!(at(WRITTEN_S + SLACK_S), Some(20), "within the slack");
        assert_eq!(at(WRITTEN_S + SLACK_S + 1), None, "a reused pid");
    }

    #[test]
    fn a_recorded_process_that_is_gone_or_has_no_session_is_no_keeper() {
        let files = [file(10, "launched")];
        let none = keeper_pid(Some(&launch(Some(20))), &files, &starts(&[(10, 900)]));
        assert_eq!(
            none, None,
            "dead: the launched id in another process is not taken"
        );
        let none = keeper_pid(Some(&launch(Some(20))), &files, &starts(&[(20, 900)]));
        assert_eq!(none, None, "alive but no session file");
    }

    #[test]
    fn without_a_pid_the_session_with_the_launched_id_is_the_keeper() {
        let files = [file(10, "other"), file(30, "launched")];
        assert_eq!(
            keeper_pid(Some(&launch(None)), &files, &starts(&[])),
            Some(30)
        );
        assert_eq!(
            keeper_pid(Some(&launch(None)), &files[..1], &starts(&[])),
            None
        );
    }

    #[test]
    fn with_no_launch_on_record_no_session_is_the_keeper_whatever_its_name() {
        let files = [file(10, "keeper")];
        assert_eq!(keeper_pid(None, &files, &starts(&[(10, 900)])), None);
    }
}
