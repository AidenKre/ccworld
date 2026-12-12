//! Tests for where the sea ice starts, in the running app: a change on the settings screen
//! reaches the next frame's ice and the file, and a new app starts with it.

use super::*;

/// A rig whose one session reports the 5-hour window `pct` used.
fn used(name: &str, pct: u32) -> Rig {
    let r = rig(name);
    r.session(11, "a");
    r.hooks();
    let snap = StatuslineSnapshot {
        session_id: "a".into(),
        ts_ms: START,
        usage: Usage {
            five_hour: Some(UsageWindow {
                used_pct: pct,
                resets_at_s: START / 1000 + 3_600,
            }),
            seven_day: None,
        },
    };
    r.dir
        .write("state/statusline/a.json", &encode_snapshot(&snap));
    r
}

/// Ticks `app` until its ice shows `want` or ten seconds pass; the time reached.
fn ice_reaches(app: &mut App, src: &mut Sources, term: &mut Term, from: u64, want: u16) -> u64 {
    let mut now = from;
    app.tick(src, term, now).unwrap();
    while app.composer.ice_shown() != want && now < from + 10_000 {
        now += 200;
        app.tick(src, term, now).unwrap();
    }
    now
}

#[test]
fn the_default_start_leaves_the_sea_open_below_75_percent() {
    let r = used("ice-start-low", 70);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    ice_reaches(&mut app, &mut src, &mut term, START, 1);
    assert_eq!(app.composer.ice_shown(), 0);
    let r = used("ice-start-high", 80);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    ice_reaches(&mut app, &mut src, &mut term, START, 200);
    assert_eq!(app.composer.ice_shown(), 200);
}

#[test]
fn a_new_start_shows_on_the_next_frame_and_is_kept_across_a_restart() {
    let r = used("ice-start-set", 80);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.uid = fs::metadata(&r.paths.state_dir).unwrap().uid();
    ice_reaches(&mut app, &mut src, &mut term, START, 200);
    assert_eq!(app.composer.ice_shown(), 200);
    // The ice that grows in at the start no longer holds a changed start back by then.
    let now = START + 5_000;
    app.tick(&mut src, &mut term, now).unwrap();
    let down = [Key::Char('s'), Key::Char('j'), Key::Char('h')];
    press(&mut app, &mut term, &down, now);
    assert_eq!(app.prefs().ice_start, 70);
    app.tick(&mut src, &mut term, now + 200).unwrap();
    assert_eq!(app.composer.ice_shown(), 333);
    let text = crate::testutil::read(settings_path(&r)).unwrap();
    assert!(text.contains("\"ice_start\": 70"), "{text}");
    let (mut again, mut src, mut term) = (r.app(), r.sources(), r.term());
    assert_eq!(again.prefs().ice_start, 70);
    ice_reaches(&mut again, &mut src, &mut term, now + 400, 333);
    assert_eq!(again.composer.ice_shown(), 333);
}

#[test]
fn the_ice_grows_in_after_the_start_and_is_steady_after_four_seconds() {
    let r = used("ice-creeps-in", 99);
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let shown: Vec<u16> = (0..30)
        .map(|i| {
            app.tick(&mut src, &mut term, START + i * 200).unwrap();
            app.composer.ice_shown()
        })
        .collect();
    assert_eq!(shown[0], 0, "the first frame has no ice");
    assert!(shown.windows(2).all(|w| w[0] <= w[1]), "{shown:?}");
    assert_eq!(shown.iter().position(|&s| s == 960), Some(20), "{shown:?}");
    assert_eq!(shown[..4], [0, 0, 96, 96], "{shown:?}");
    assert!(shown[2..20].iter().all(|&s| 0 < s && s < 960), "{shown:?}");
}
