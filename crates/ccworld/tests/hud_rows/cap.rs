//! R35: at most 12 ships, anchored and limited ones dropped longest idle first and counted
//! as `+N anchored`, through the real fleet.

use ccworld::claude::sessions::SessionFile;
use ccworld::model::fleet::{Fleet, MAX_SHIPS};

use super::fleet::{START, ev, file, fleet, quota, snap};
use super::{text, top_bar, utc};

fn ids(f: &Fleet, now_ms: u64) -> Vec<String> {
    f.view(now_ms).ships.into_iter().map(|s| s.id).collect()
}

/// R35: anchored and limited ships beyond the cap go together, longest idle first: a limited
/// ship idle longer than every anchored one goes before them.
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
    let lim = v.ships.iter().find(|s| s.id == "lim");
    assert!(lim.is_none(), "{:?}", ids(&f, START + 100));
    assert!(v.ships.iter().any(|s| s.id == "anc"));
    assert_eq!(
        (v.ships.len(), v.hidden_anchored, v.total),
        (MAX_SHIPS, 1, 13)
    );
    assert!(
        text(&top_bar(&v, START + 100, &utc))
            .ends_with("13 sessions · 0 t/s · 0 need you · +1 anchored")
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
    assert_eq!(v.hidden_anchored, 2);
    let shown = ids(&f, START + 100);
    assert!(
        !shown.contains(&"z0".into()) && !shown.contains(&"z1".into()),
        "{shown:?}"
    );

    f.update(&snap(
        START + 200,
        &files,
        vec![ev("z0", START + 150, "UserPromptSubmit")],
    ));
    let v = f.view(START + 200);
    let shown = ids(&f, START + 200);
    assert!(shown.contains(&"z0".into()), "{shown:?}");
    assert!(
        !shown.contains(&"z1".into()) && !shown.contains(&"z2".into()),
        "{shown:?}"
    );
    assert!(shown.contains(&"z3".into()), "{shown:?}");
    assert_eq!((v.ships.len(), v.hidden_anchored), (MAX_SHIPS, 2));
}

/// R35: exactly at the cap nothing is hidden and the top bar has no `+0 anchored`.
#[test]
fn twelve_ships_hide_nothing_and_say_nothing() {
    let mut f = fleet();
    let files: Vec<SessionFile> = (0..12)
        .map(|i| file(&format!("z{i:02}"), 100 + i, false, u64::from(i)))
        .collect();
    f.update(&snap(START, &files, vec![]));
    let v = f.view(START);
    assert_eq!((v.ships.len(), v.hidden_anchored), (12, 0));
    assert!(!text(&top_bar(&v, START, &utc)).contains("anchored"));
}
