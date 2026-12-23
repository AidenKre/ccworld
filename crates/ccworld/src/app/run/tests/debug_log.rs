//! Tests that a tick writes what the sessions did to the debug log, with sessions written by
//! hand in a temporary directory, and that nothing a session carries reaches the file.

use super::*;
use crate::debug::Level;
use crate::debug::capture::{HOME, capture};

#[test]
fn a_session_that_comes_changes_and_goes_is_written_in_that_order_with_no_private_text() {
    let r = rig("run-debug-log");
    let id = "tkxk8m01-0000-4000-8000-000000000001";
    let cwd = format!("{HOME}/secret-project");
    let text = format!(
        r#"{{"pid":51,"sessionId":"{id}","cwd":"{cwd}","name":"Quokka Audit","startedAt":{BORN},"status":"busy"}}"#
    );
    r.dir.write(".claude/sessions/51.json", &text);
    let prompt = "please delete the production database";
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let got = capture(Level::Trace, || {
        app.tick(&mut src, &mut term, START + 200).unwrap();
        r.event(&EventLine {
            ts_ms: START + 300,
            event: "Stop".to_owned(),
            session_id: id.to_owned(),
            detail: Some(prompt.to_owned()),
            ..EventLine::default()
        });
        app.tick(&mut src, &mut term, START + 1_400).unwrap();
        fs::remove_file(r.paths.sessions_dir().join("51.json")).unwrap();
        app.tick(&mut src, &mut term, START + 2_600).unwrap();
    });
    let short = "tkxk8m01";
    let added = got.find("sessions", "added", short);
    assert_eq!(added.len(), 1, "{:?}", got.lines);
    assert!(
        added[0].ends_with(r#""fields":{"id":"tkxk8m01","state":"working","reason":"found"}}"#),
        "{added:?}"
    );
    let state = got.find("sessions", "state", short);
    assert_eq!(state.len(), 1, "{state:?}");
    assert!(state[0].contains(r#""from":"working","to":"done","reason":"Stop""#));
    let removed = got.find("sessions", "removed", short);
    assert_eq!(removed.len(), 1, "{removed:?}");
    assert!(removed[0].ends_with(r#""from":"done","reason":"file_gone"}}"#));
    let order = |event| {
        got.lines
            .iter()
            .position(|l| l.contains(&format!(r#""event":"{event}""#)) && l.contains(short))
            .unwrap()
    };
    assert!(order("added") < order("state") && order("state") < order("removed"));
    assert_eq!(got.find("sessions", "poll", "").len().min(1), 1);
    let all = got.text();
    for private in [
        "secret-project",
        HOME,
        "Quokka",
        "production",
        "0000-4000",
        &r.paths.home.display().to_string(),
    ] {
        assert!(!all.contains(private), "{private}");
    }
}

#[test]
fn a_killed_session_whose_file_stays_is_removed_as_process_gone() {
    let r = rig("run-debug-killed");
    r.session(53, "klxk9m01-killed");
    let killed = Rc::new(Cell::new(false));
    let probe: Probe = {
        let killed = Rc::clone(&killed);
        Box::new(move |pids, _| {
            let alive = pids.iter().filter(|_| !killed.get());
            Some(alive.map(|&p| (p, BORN / 1000)).collect())
        })
    };
    let uid = fs::metadata(&r.paths.home).unwrap().uid();
    let slow = Slow::new(r.paths.clone(), uid);
    let mut src = Sources::new(r.paths.clone(), probe, true, slow);
    let (mut app, mut term) = (r.app(), r.term());
    let got = capture(Level::Info, || {
        app.tick(&mut src, &mut term, START + 200).unwrap();
        killed.set(true);
        app.tick(&mut src, &mut term, START + 2_600).unwrap();
        r.ev("klxk9m01-killed", START + 2_700, "Stop");
        app.tick(&mut src, &mut term, START + 3_800).unwrap();
    });
    assert_eq!(app.fleet.pending_ids(), 0, "its late events are not held");
    let removed = got.find("sessions", "removed", "klxk9m01");
    assert_eq!(removed.len(), 1, "{:?}", got.lines);
    assert!(
        removed[0].ends_with(r#""reason":"process_gone"}}"#),
        "{removed:?}"
    );
}

#[test]
fn with_the_log_off_a_tick_draws_the_same_frame() {
    let r = rig("run-debug-same");
    r.session(52, "same-frame");
    r.hooks();
    let frames = |level: Option<Level>| {
        let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
        let mut tick = || {
            for at in [200, 400, 600] {
                app.tick(&mut src, &mut term, START + at).unwrap();
            }
        };
        match level {
            Some(level) => drop(capture(level, tick)),
            None => tick(),
        }
        term.fake.frames
    };
    let off = crate::debug::capture::exclusive();
    let plain = frames(None);
    drop(off);
    assert_eq!(plain, frames(Some(Level::Trace)));
}
