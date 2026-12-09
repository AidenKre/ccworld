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

/// A launcher over a temporary home, with a `claude` on its PATH, whose tab opener is `open_tab`.
fn launcher_in(tmp: &TempDir, open_tab: TabFn) -> Launcher {
    fs::create_dir_all(tmp.path().join(".git")).unwrap();
    tmp.write("bin/claude", "");
    let text = |path: PathBuf| path.to_str().unwrap().to_string();
    let env = BTreeMap::from([
        ("HOME".to_string(), text(tmp.path().join("home"))),
        ("PATH".to_string(), text(tmp.path().join("bin"))),
        ("TMPDIR".to_string(), text(tmp.path().to_path_buf())),
    ]);
    Launcher {
        paths: Paths::from_env(&env).unwrap(),
        env,
        uid: fs::metadata(tmp.path()).unwrap().uid(),
        proc_exists: false,
        exe: PathBuf::from("/opt/tools/ccworld"),
        open_tab,
        focus_tab: focuses,
        command_start: Arc::default(),
    }
}

/// A tab opener that says it focused a tab that was already there.
fn refocuses(_: &TabRequest, plan: &mut dyn FnMut() -> Result<TabProgram, String>) -> Answer {
    plan().map_err(Reason::Refused)?;
    Ok(Outcome::Focused)
}

fn fails(_: &TabRequest, _: &mut dyn FnMut() -> Result<TabProgram, String>) -> Answer {
    Err(Reason::Failed(
        "kitty said /work/ada/secret and a prompt".to_string(),
    ))
}

#[test]
fn an_attempt_and_its_answer_are_written_with_the_folder_and_the_outcome() {
    use crate::debug::Level;
    use crate::debug::capture::capture;
    let tmp = TempDir::new("keeper-launch-log");
    let work = tmp.path().join("work").join("kpxk1m-harbour");
    fs::create_dir_all(work.join(".git")).unwrap();
    let profile = Profile::new(work);
    let got = capture(Level::Info, || {
        for open in [opens as TabFn, refocuses, fails] {
            let launcher = launcher_in(&tmp, open);
            launcher.start(&profile, 1_700_000_000_000).recv().ok();
        }
    });
    let opens = got.find("keeper", "open", "kpxk1m-harbour");
    assert_eq!(opens.len(), 3, "{opens:?}");
    assert!(
        opens[0].ends_with(r#""fields":{"folder":"kpxk1m-harbour","safe":true}}"#),
        "{opens:?}"
    );
    let answers = got.find("keeper", "answer", "outcome");
    let tail = |l: &str| l.split(r#""level":"#).nth(1).unwrap().to_string();
    let wanted = [
        r#""info","area":"keeper","event":"answer","fields":{"outcome":"opened"}}"#,
        r#""info","area":"keeper","event":"answer","fields":{"outcome":"focused"}}"#,
        r#""warn","area":"keeper","event":"answer","fields":{"outcome":"not_opened","reason":"failed"}}"#,
    ];
    for want in wanted {
        assert!(
            answers.iter().any(|l| tail(l).ends_with(want)),
            "{want}: {answers:?}"
        );
    }
    let text = got.text();
    for private in ["secret", "kitty said", "prompt"] {
        assert!(!text.contains(private), "{private}: {text}");
    }
}

#[test]
fn every_reason_has_its_own_name_and_no_words() {
    let all = [
        Reason::Unsupported,
        Reason::RemoteOff("why".to_string()),
        Reason::Elsewhere,
        Reason::Unrecorded,
        Reason::Unmarked("why".to_string()),
        Reason::Failed("why".to_string()),
        Reason::Refused("why".to_string()),
    ];
    let names: Vec<&str> = all.iter().map(reason_name).collect();
    assert_eq!(
        names,
        [
            "unsupported",
            "remote_off",
            "elsewhere",
            "unrecorded",
            "unmarked",
            "failed",
            "refused"
        ]
    );
}
