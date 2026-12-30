//! Two sessions that edit one file are told of each other in the panel, and nobody else is.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ccworld::world::scrap;
use ccworld_term::{Key, Rgb};

use super::world::{PANEL_ROW, SID, World, sid, start};

/// A world with `harbour`, `lantern` and `anchorage` at work, and no ship's state foretold.
fn three() -> World {
    let mut w = World::new("busy", start() - 5_000, true);
    w.other_session(42, &sid(1), "lantern", "busy", start() - 5_000);
    w.other_session(43, &sid(2), "anchorage", "busy", start() - 5_000);
    w.is_unknown();
    w.tick_at(start());
    w.advance(1_000);
    w
}

/// Session `id` edits `path`, run from `cwd`, as Claude Code tells the hook.
fn edits(w: &World, id: &str, cwd: &Path, path: &str) {
    let cwd = cwd.display();
    w.hook(&format!(
        r#"{{"session_id":"{id}","cwd":"{cwd}","hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{{"file_path":"{path}","old_string":"a","new_string":"b"}},"tool_use_id":"toolu_01E"}}"#
    ));
}

/// The panel's top row once `name` is selected.
fn panel_of(w: &mut World, name: &str) -> String {
    let title = format!("╭─ {name} ");
    let keys = [Key::Right, Key::Left, Key::Down, Key::Up];
    for key in keys.iter().flat_map(|key| [*key; 3]) {
        if w.row(PANEL_ROW).starts_with(&title) {
            return w.row(PANEL_ROW);
        }
        w.press(key);
        w.advance(400);
    }
    panic!("{}", w.brief(&format!("{name} cannot be selected"), &[]));
}

/// A repository `quay` under `top` with a linked worktree beside it, both holding `src`.
fn repository(top: &Path) -> (PathBuf, PathBuf) {
    let (main, linked) = (top.join("quay"), top.join("quay-side"));
    let admin = main.join(".git/worktrees/side");
    fs::create_dir_all(&admin).unwrap();
    fs::create_dir_all(main.join("src")).unwrap();
    fs::create_dir_all(linked.join("src")).unwrap();
    fs::write(linked.join(".git"), format!("gitdir: {}", admin.display())).unwrap();
    (main, linked)
}

#[test]
fn one_path_edited_by_two_shows_in_both_panels_and_not_the_third() {
    let mut w = three();
    let cwd = Path::new("/srv/quay");
    edits(&w, SID, cwd, "/srv/quay/routes.rs");
    edits(&w, &sid(1), cwd, "routes.rs");
    w.advance(1_000);
    let own = panel_of(&mut w, "harbour");
    assert!(
        own.contains("── also edited by lantern: routes.rs, "),
        "{own}"
    );
    let theirs = panel_of(&mut w, "lantern");
    assert!(
        theirs.contains("── also edited by harbour: routes.rs, "),
        "{theirs}"
    );
    let third = panel_of(&mut w, "anchorage");
    assert!(!third.contains("edited"), "{third}");

    w.restart();
    w.is_unknown();
    w.tick_at(w.now.get() + 1_000);
    let again = panel_of(&mut w, "harbour");
    assert!(
        again.contains("── also edited by lantern: routes.rs, "),
        "{again}"
    );
    w.remove_session(42);
    w.is_unknown();
    w.advance(3_000);
    let alone = panel_of(&mut w, "harbour");
    assert!(!alone.contains("edited"), "{alone}");
}

#[test]
fn a_linked_worktree_shows_the_weak_line_but_not_for_a_lock_file() {
    let mut w = three();
    let tmp = w.prefs_path().parent().unwrap().to_path_buf();
    let (main, linked) = repository(&tmp);
    edits(&w, SID, &main, "Cargo.lock");
    edits(&w, &sid(1), &linked, "Cargo.lock");
    w.advance(1_000);
    let quiet = panel_of(&mut w, "harbour");
    assert!(!quiet.contains("edited"), "{quiet}");
    edits(&w, SID, &main, "src/routes.rs");
    edits(&w, &sid(1), &linked, "src/routes.rs");
    w.advance(1_000);
    let told = panel_of(&mut w, "harbour");
    assert!(
        told.contains("── lantern edited this in another worktree: routes.rs, "),
        "{told}"
    );
}

/// How many ships' pictures on the screen hold a pixel of `colour`.
fn ships_with(w: &World, colour: Rgb) -> usize {
    let solid = [colour.r, colour.g, colour.b, 255];
    let holds = |rgba: &[u8]| rgba.as_chunks::<4>().0.contains(&solid);
    let all = w.term.sprites.iter();
    let ships: BTreeSet<u64> = all
        .filter(|s| holds(&s.picture.rgba))
        .map(|s| s.key.0)
        .collect();
    ships.len()
}

#[test]
fn two_ships_that_edited_one_file_trail_nets_with_the_same_corks_until_one_leaves() {
    let mut w = three();
    w.term.pictures = true;
    w.advance(6_000);
    let cwd = Path::new("/srv/quay");
    edits(&w, SID, cwd, "/srv/quay/routes.rs");
    w.advance(1_000);
    assert_eq!(ships_with(&w, scrap::corks(0)), 0, "one edit is no clash");
    edits(&w, &sid(1), cwd, "routes.rs");
    w.advance(1_000);
    assert_eq!(ships_with(&w, scrap::corks(0)), 2);
    assert_eq!(ships_with(&w, scrap::corks(1)), 0);
    w.remove_session(42);
    w.is_unknown();
    w.advance(3_000);
    assert_eq!(ships_with(&w, scrap::corks(0)), 0);
}
