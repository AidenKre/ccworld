//! Tests for what the tick keeps tidy: renames carried by `/clear` and saved hourly, and the
//! notifier pruned once a minute.

use super::*;

/// Gives process `pid` the new session id `id` after a `/clear` announced at `ts_ms`.
fn clear_to(r: &Rig, pid: u32, id: &str, ts_ms: u64) {
    r.session(pid, id);
    r.event(&EventLine {
        ts_ms,
        event: "SessionStart".into(),
        session_id: id.to_owned(),
        source: Some("clear".to_owned()),
        ..EventLine::default()
    });
}

/// Gives pid 71 the new session id `s2` after a `/clear`.
fn clear_to_s2(r: &Rig) {
    clear_to(r, 71, "s2", START + 500);
}

#[test]
fn a_clear_carry_is_written_to_the_names_file() {
    let r = rig("run-carry");
    let path = r.paths.names_file();
    NamesFile::load(path.clone())
        .set("s1", Some("boat"), BORN)
        .unwrap();
    r.session(71, "s1");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    clear_to_s2(&r);
    app.tick(&mut src, &mut term, START + 1_000).unwrap();
    let saved = NamesFile::load(path);
    assert_eq!(saved.get("s2"), Some("boat"));
    assert_eq!(saved.get("s1"), None);
    assert_eq!(app.flash(START + 1_000), None);
}

#[test]
fn a_carry_that_cannot_be_saved_flashes() {
    let r = rig("run-nocarry");
    let path = r.dir.path().join("sub/names.json");
    fs::create_dir_all(r.dir.path().join("sub")).unwrap();
    NamesFile::load(path.clone())
        .set("s1", Some("boat"), BORN)
        .unwrap();
    r.session(71, "s1");
    let (mut app, mut src, mut term) = (Rig::app_at(path), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    fs::remove_dir_all(r.dir.path().join("sub")).unwrap();
    r.dir.write("sub", "a regular file");
    clear_to_s2(&r);
    app.tick(&mut src, &mut term, START + 1_000).unwrap();
    let flash = app.flash(START + 1_000).unwrap_or_default();
    assert!(flash.starts_with("could not save the name: "), "{flash}");
}

#[test]
fn renames_are_saved_once_an_hour() {
    let r = rig("run-hourly");
    let path = r.paths.names_file();
    r.session(11, "a");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(path.exists(), "the first tick marks live renames seen");
    fs::remove_file(&path).unwrap();
    app.tick(&mut src, &mut term, START + NAMES_SAVE_MS - 1)
        .unwrap();
    assert!(!path.exists());
    app.tick(&mut src, &mut term, START + NAMES_SAVE_MS)
        .unwrap();
    assert!(path.exists());
    assert_eq!(app.names_saved_ms, Some(START + NAMES_SAVE_MS));
    assert_eq!(app.flash(START + NAMES_SAVE_MS), None);
}

#[test]
fn a_failed_hourly_save_flashes() {
    let r = rig("run-nohourly");
    let blocker = r.dir.write("blocker", "a regular file");
    let (mut app, mut src, mut term) = (
        Rig::app_at(blocker.join("names.json")),
        r.sources(),
        r.term(),
    );
    app.tick(&mut src, &mut term, START + NAMES_SAVE_MS)
        .unwrap();
    let flash = app.flash(START + NAMES_SAVE_MS).unwrap_or_default();
    assert!(flash.starts_with("could not save the names: "), "{flash}");
}

#[test]
fn the_notifier_is_pruned_once_a_minute() {
    let r = rig("run-prune");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    let hits: Vec<Transition> = (0..300)
        .map(|n| Transition::PlanLimitHit {
            limit: PlanLimit {
                window: "5h".to_owned(),
                resets_at_s: n,
                hit_ms: START,
            },
            since_ms: START,
        })
        .collect();
    let empty = app.fleet.view(START);
    assert_eq!(app.notifier.decide(&hits, &empty).len(), 300);
    app.tick(&mut src, &mut term, START + 60_000 - 1).unwrap();
    assert_eq!(app.notifier.keys_len(), 300);
    app.tick(&mut src, &mut term, START + 60_000).unwrap();
    assert!(app.notifier.keys_len() < 300);
    assert_eq!(app.pruned_ms, START + 60_000);
}

#[test]
fn a_clear_keeps_the_selection_and_the_open_editor_on_the_same_ship() {
    let r = rig("run-clear-selection");
    r.session(11, "a");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    assert_eq!(app.selection.get(), Some("a"));
    r.session(12, "b");
    r.ev("b", START + 900, "PermissionRequest");
    app.tick(&mut src, &mut term, START + 1_000).unwrap();
    assert_eq!(
        app.selection.get(),
        Some("a"),
        "b is blocked, a stays chosen"
    );
    app.handle(&Input::Key(Key::Char('r')), &mut term, START + 1_000);
    app.handle(&Input::Key(Key::Char('z')), &mut term, START + 1_000);
    app.pending_switch.insert(11, "a".to_owned());
    clear_to(&r, 11, "a2", START + 1_500);
    app.tick(&mut src, &mut term, START + 2_000).unwrap();
    assert_eq!(app.selection.get(), Some("a2"));
    assert_eq!(app.rename.as_ref().map(|e| e.id.as_str()), Some("a2"));
    assert_eq!(app.pending_switch.get(&11).map(String::as_str), Some("a2"));
    let path = r.paths.names_file();
    app.handle(&Input::Key(Key::Enter), &mut term, START + 2_000);
    let saved = NamesFile::load(path);
    assert!(saved.get("a2").is_some_and(|n| n.ends_with('z')));
    assert_eq!(saved.get("a"), None);
}

#[test]
fn an_open_rename_is_dropped_when_its_session_ends_and_kept_while_it_lives() {
    let r = rig("run-rename-ends");
    let path = r.paths.names_file();
    r.session(71, "s1");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    app.handle(&Input::Key(Key::Char('r')), &mut term, START);
    app.handle(&Input::Key(Key::Char('z')), &mut term, START);
    app.tick(&mut src, &mut term, START + 1_000).unwrap();
    assert!(app.rename.is_some(), "a live session keeps its editor");
    fs::remove_file(r.dir.path().join(".claude/sessions/71.json")).unwrap();
    app.tick(&mut src, &mut term, START + 2_000).unwrap();
    assert_eq!(app.rename, None);
    app.handle(&Input::Key(Key::Enter), &mut term, START + 2_000);
    assert_eq!(NamesFile::load(path).get("s1"), None);
}

#[test]
fn an_open_rename_survives_its_ship_being_hidden_by_the_cap_and_saves_to_it() {
    let r = rig("run-rename-hidden");
    let path = r.paths.names_file();
    r.session(71, "s1");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    app.handle(&Input::Key(Key::Char('r')), &mut term, START);
    app.handle(&Input::Key(Key::Char('z')), &mut term, START);
    for pid in 72..84 {
        r.session(pid, &format!("t{pid}"));
    }
    app.tick(&mut src, &mut term, START + 1_000).unwrap();
    let hidden = app.fleet.view(START + 1_000).hidden;
    assert_eq!(hidden, BTreeSet::from(["s1".to_owned()]));
    app.tick(&mut src, &mut term, START + 2_000).unwrap();
    let editor = app.rename.as_ref().unwrap();
    assert_eq!(editor.id, "s1");
    assert!(editor.buffer.ends_with('z'), "{:?}", editor.buffer);
    app.handle(&Input::Key(Key::Enter), &mut term, START + 2_000);
    assert_eq!(app.rename, None);
    let saved = NamesFile::load(path);
    assert!(saved.get("s1").is_some_and(|n| n.ends_with('z')));
    for pid in 72..84 {
        assert_eq!(saved.get(&format!("t{pid}")), None);
    }
}
