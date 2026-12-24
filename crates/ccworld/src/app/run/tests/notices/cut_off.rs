//! A session the plan limit cut off, over whole ticks: the top bar, the label, the focus check
//! and the visit that clears it.

use super::*;
use crate::claude::sessions::transcript_candidates;
use crate::ui::text::{detail_lines, ship_label};

const RESET_S: u64 = START / 1000 + 60;

/// Session "a" (pid 11), idle, whose transcript ends in a rejected quota.
fn cut_off_rig(name: &str) -> Rig {
    let r = rig(name);
    r.hooks();
    r.dir.write(
        ".claude/sessions/11.json",
        &format!(
            r#"{{"pid":11,"sessionId":"a","cwd":"/srv/a","startedAt":{BORN},"status":"idle","statusUpdatedAt":{BORN}}}"#
        ),
    );
    let path = transcript_candidates(&r.paths.projects_dir(), "/srv/a".as_ref(), "a")[0].clone();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let line = format!(
        r#"{{"type":"assistant","timestamp":"2023-11-14T22:13:10.000Z","isApiErrorMessage":true,"error":"rate_limit","quotaLimits":{{"status":"rejected","rateLimitType":"five_hour","resetsAt":{RESET_S}}},"message":{{"model":"<synthetic>","content":[]}}}}"#
    );
    fs::write(path, line + "\n").unwrap();
    r
}

#[test]
fn a_cut_off_session_is_shown_asked_after_and_cleared_by_looking_at_it() {
    let r = cut_off_rig("run-cut-off");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    let limited = |a: &Activity| matches!(a, Activity::Limited { .. });
    assert!(limited(&activity(&app, "a", START)));
    app.tick(&mut src, &mut term, START + 61_000).unwrap();
    assert_eq!(term.fake.focus_asks, Vec::<Vec<u32>>::new());
    let late = START + 181_000;
    app.tick(&mut src, &mut term, late).unwrap();
    assert!(matches!(activity(&app, "a", late), Activity::CutOff { .. }));
    assert!(row0(term.fake.frames.last().unwrap()).contains("1 need you"));
    let view = app.fleet.view(late);
    let words = |segs: Vec<(String, crate::ui::text::Tone)>| -> String {
        segs.into_iter().map(|(text, _)| text).collect()
    };
    let label = words(ship_label(&view.ships[0], late));
    assert_eq!(label, "a cut off");
    let (line, _) = detail_lines(
        &view.ships[0],
        &view,
        late,
        LocalTime::new(&|_| 0, 0, app.prefs().hours),
    );
    let line = words(line);
    assert!(
        line.starts_with("cut off by the plan limit, which lifted 2m ago"),
        "{line}"
    );
    assert_eq!(term.fake.focus_asks, [vec![11]]);
    app.handle(&Input::Focused { pids: vec![11] }, &mut term, late);
    app.tick(&mut src, &mut term, late + TICK_MS).unwrap();
    assert!(matches!(
        activity(&app, "a", late + TICK_MS),
        Activity::Anchored { .. }
    ));
    assert!(row0(term.fake.frames.last().unwrap()).contains("0 need you"));
}
