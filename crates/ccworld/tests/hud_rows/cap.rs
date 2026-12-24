//! R35: at most 12 ships are drawn; the rest are counted as `+N hidden`, through the real fleet.
//! Blocked and Error ships are kept first, then Working, then Done, then Anchored and Limited,
//! the longest idle of a group dropped first; a hidden Blocked or Error ship is still reached
//! by Tab and shown in the panel.

use ccworld::claude::sessions::SessionFile;
use ccworld::events::EventLine;
use ccworld::model::fleet::{Fleet, MAX_SHIPS};
use ccworld::model::notify::Notifier;
use ccworld::model::types::FleetView;
use ccworld::prefs::SeaIce;
use ccworld::ui::compose::{ComposeInput, Composer};
use ccworld::ui::select::Selection;
use ccworld::ui::text::LocalTime;

use super::fleet::{START, ev, file, fleet, quota, snap};
use super::{NOW_MS, draw, row_text, text, top_bar};

fn ids(f: &Fleet, now_ms: u64) -> Vec<String> {
    f.view(now_ms).ships.into_iter().map(|s| s.id).collect()
}

/// A permission request for `id` at `ts_ms`.
fn asks(id: &str, ts_ms: u64) -> EventLine {
    EventLine {
        tool: Some("Bash".to_owned()),
        detail: Some("ls".to_owned()),
        ..ev(id, ts_ms, "PermissionRequest")
    }
}

/// `blocked` sessions waiting since `START + i` and `working` busy ones, started in that order.
fn crowd(blocked: u32, working: u32) -> (Fleet, Vec<SessionFile>) {
    let mut f = fleet();
    let mut files: Vec<SessionFile> = (0..blocked)
        .map(|i| file(&format!("b{i:02}"), 100 + i, true, u64::from(i)))
        .collect();
    files.extend((0..working).map(|i| file(&format!("w{i:02}"), 200 + i, true, 50)));
    let evs = (0..blocked)
        .map(|i| asks(&format!("b{i:02}"), START + u64::from(i)))
        .collect();
    f.update(&snap(START + 100, &files, evs));
    (f, files)
}

/// The most ships `view` makes the composer place in any frame of its first 30 seconds, and the
/// ids placed in the last one.
fn drawn(view: &FleetView, selected: Option<&str>) -> (usize, Vec<String>) {
    let mut composer = Composer::new();
    let mut most = 0;
    let mut last = Vec::new();
    for t_ms in (0..=30_000).step_by(500) {
        let input = ComposeInput {
            view,
            selected,
            rename: None,
            notices: &[],
            now_ms: NOW_MS,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        composer.compose(&input, 136, 40);
        most = most.max(composer.positions().len());
        last = composer.positions().iter().map(|p| p.0.clone()).collect();
    }
    (most, last)
}

/// R35: 20 sessions, 8 blocked and 12 working, draw 12 ships and count 8 as `+8 hidden`; the 8
/// blocked ones are among those drawn.
#[test]
fn twenty_sessions_draw_twelve_and_count_eight_hidden() {
    let (f, _) = crowd(8, 12);
    let v = f.view(START + 100);
    assert_eq!((v.ships.len(), v.hidden.len(), v.total), (20, 8, 20));
    assert!(
        text(&top_bar(&v, START + 100, LocalTime::utc()))
            .ends_with("20 sessions · 0/min · 8 need you · +8 hidden")
    );
    let (most, last) = drawn(&v, None);
    assert_eq!(most, MAX_SHIPS, "never more than twelve");
    assert_eq!(last.len(), MAX_SHIPS);
    assert!(
        (0..8).all(|i| last.contains(&format!("b{i:02}"))),
        "{last:?}"
    );
    assert!(last.iter().all(|id| !v.hidden.contains(id)), "{last:?}");
}

/// R35: 13 blocked sessions draw 12 and hide the one that has waited longest.
#[test]
fn thirteen_blocked_draw_twelve_and_hide_one() {
    let (f, _) = crowd(13, 0);
    let v = f.view(START + 100);
    assert_eq!(v.hidden.iter().collect::<Vec<_>>(), ["b00"]);
    assert!(text(&top_bar(&v, START + 100, LocalTime::utc())).ends_with("13 need you · +1 hidden"));
    let (most, last) = drawn(&v, None);
    // Four tie up at the wooden docks and the others wait offshore, so every ship the cap
    // allows is drawn.
    assert!(
        most == MAX_SHIPS && !last.contains(&"b00".to_owned()),
        "{most} {last:?}"
    );
}

/// R41, R35: Tab reaches a hidden Blocked ship, the panel names it, and while it is selected it
/// is drawn in place of the next to give up its place (docs/decisions/0200).
#[test]
fn tab_reaches_a_hidden_blocked_ship_and_the_panel_shows_it() {
    let (f, _) = crowd(13, 0);
    let v = f.view(START + 100);
    let mut sel = Selection::default();
    sel.step_queue(true, &v);
    // `b00` waited longest, so it heads the queue even though the cap hides it.
    assert_eq!(sel.get(), Some("b00"));
    let ship = v.ships.iter().find(|s| s.id == "b00").unwrap();
    let panel = row_text(&draw(&v, Some(ship), &[]), 37);
    assert!(panel.contains("wants Bash"), "{panel}");
    let (_, last) = drawn(&v, sel.get());
    assert!(last.contains(&"b00".to_owned()), "{last:?}");
    assert!(!last.contains(&"b01".to_owned()), "{last:?}");
    assert_eq!(last.len(), MAX_SHIPS);
    // Shift-Tab from the tail wraps to the head, the hidden ship, too.
    let mut back = Selection::default();
    back.step_queue(false, &v);
    assert_eq!(back.get(), Some("b12"));
    for _ in 0..12 {
        back.step_queue(false, &v);
    }
    assert_eq!(back.get(), Some("b00"));
}

/// R35: a notice is sent for a hidden ship's block as for any other.
#[test]
fn a_hidden_blocked_ship_still_gets_its_notice() {
    let mut f = fleet();
    let files: Vec<SessionFile> = (0..13)
        .map(|i| file(&format!("b{i:02}"), 100 + i, true, u64::from(i)))
        .collect();
    let evs = (0..13_u64)
        .map(|i| asks(&format!("b{i:02}"), START + 10 + i))
        .collect();
    let transitions = f.update(&snap(START + 100, &files, evs));
    let v = f.view(START + 100);
    assert!(v.hidden.contains("b00"));
    let notices = Notifier::new(START).decide(&transitions, &v);
    assert_eq!(notices.len(), 13);
    assert!(
        notices
            .iter()
            .any(|n| n.session_id.as_deref() == Some("b00"))
    );
}

/// R35: anchored and limited ships go together, longest idle first: a limited ship idle longer
/// than every anchored one goes before them.
#[test]
fn the_cap_drops_limited_and_anchored_by_idle_time_together() {
    let mut f = fleet();
    let mut files: Vec<SessionFile> = (0..11)
        .map(|i| file(&format!("w{i:02}"), 200 + i, true, 50))
        .collect();
    files.push(file("lim", 300, false, 1));
    files.push(file("anc", 301, false, 2));
    let mut s = snap(START, &files, vec![ev("anc", START + 50, "SessionStart")]);
    // An hour from now, so the limit is still in force when viewed.
    s.transcripts
        .insert("lim".to_owned(), quota(START + 10, START / 1000 + 3600));
    f.update(&s);
    let v = f.view(START + 100);
    assert!(v.hidden.contains("lim"), "{:?}", ids(&f, START + 100));
    assert!(!v.hidden.contains("anc"));
    assert_eq!((v.ships.len(), v.hidden.len(), v.total), (13, 1, 13));
    assert!(
        text(&top_bar(&v, START + 100, LocalTime::utc()))
            .ends_with("13 sessions · 0/min · 0 need you · +1 hidden")
    );
}

/// R35: a hidden anchored ship that starts working comes back at once, and the next longest
/// idle anchored ship is hidden in its place; the count stays right through the swap.
#[test]
fn a_hidden_ship_that_wakes_returns_and_the_next_idle_one_hides() {
    let mut f = fleet();
    let mut files: Vec<SessionFile> = (0..10)
        .map(|i| file(&format!("w{i:02}"), 200 + i, true, 50))
        .collect();
    let mut evs = Vec::new();
    for i in 0..4_u32 {
        let id = format!("z{i}");
        files.push(file(&id, 100 + i, false, u64::from(i)));
        evs.push(ev(&id, START + u64::from(i), "SessionStart"));
    }
    f.update(&snap(START + 100, &files, evs));
    let v = f.view(START + 100);
    let hidden = |v: &FleetView| v.hidden.iter().cloned().collect::<Vec<_>>();
    assert_eq!(hidden(&v), ["z0", "z1"]);

    f.update(&snap(
        START + 200,
        &files,
        vec![ev("z0", START + 150, "UserPromptSubmit")],
    ));
    let v = f.view(START + 200);
    assert_eq!(hidden(&v), ["z1", "z2"]);
}

/// R35: exactly at the cap nothing is hidden and the top bar has no `+0 hidden`.
#[test]
fn twelve_ships_hide_nothing_and_say_nothing() {
    let mut f = fleet();
    let files: Vec<SessionFile> = (0..12)
        .map(|i| file(&format!("z{i:02}"), 100 + i, false, u64::from(i)))
        .collect();
    f.update(&snap(START, &files, vec![]));
    let v = f.view(START);
    assert_eq!((v.ships.len(), v.hidden.len()), (MAX_SHIPS, 0));
    assert!(!text(&top_bar(&v, START, LocalTime::utc())).contains("hidden"));
}
