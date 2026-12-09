//! Opening the keeper on a thread of its own, over a fake tab opener, in a temp directory that
//! is its own repository.

use std::fs;
use std::os::unix::fs::MetadataExt;

use ccworld_term::{Outcome, Reason};

use super::*;
use crate::testutil::TempDir;

/// A tab opener that asks what to start and says it opened a tab.
fn opens(_: &TabRequest, plan: &mut dyn FnMut() -> Result<TabProgram, String>) -> Answer {
    plan().map_err(Reason::Refused)?;
    Ok(Outcome::Opened)
}

/// A focus that finds no tab.
fn focuses(request: &TabRequest) -> Answer {
    Err(Reason::Unmarked(request.mark.to_string()))
}

#[test]
fn a_launcher_opens_the_keeper_away_from_the_caller() {
    let tmp = TempDir::new("keeper-launcher");
    fs::create_dir(tmp.path().join(".git")).unwrap();
    tmp.write("bin/claude", "");
    let work = tmp.path().join("work");
    fs::create_dir_all(work.join(".git")).unwrap();
    let text = |path: PathBuf| path.to_str().unwrap().to_string();
    let env = BTreeMap::from([
        ("HOME".to_string(), text(tmp.path().join("home"))),
        ("PATH".to_string(), text(tmp.path().join("bin"))),
        ("TMPDIR".to_string(), text(tmp.path().to_path_buf())),
    ]);
    let paths = Paths::from_env(&env).unwrap();
    let settings = paths.state_dir.join("keeper-settings.json");
    let launcher = Launcher {
        paths,
        env,
        uid: fs::metadata(tmp.path()).unwrap().uid(),
        proc_exists: false,
        exe: PathBuf::from("/opt/tools/ccworld"),
        open_tab: opens,
        focus_tab: focuses,
        command_start: Arc::default(),
    };
    let profile = Profile::new(work);
    let answer = launcher.start(&profile, 1_700_000_000_000).recv().unwrap();
    assert_eq!(answer, Ok(Outcome::Opened));
    assert!(settings.exists());
    let mut nowhere = launcher.clone();
    nowhere.env.remove("PATH");
    let answer = nowhere.start(&profile, 1_700_000_000_000).recv().unwrap();
    let why = "claude was not found on PATH".to_string();
    assert_eq!(answer, Err(Reason::Refused(why)));
}
