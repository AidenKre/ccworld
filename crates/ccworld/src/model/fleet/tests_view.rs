use super::tests::{START, ev, file, fleet, output, permission, quota, snap, stop};
use super::*;
use crate::model::types::Activity;

/// Sessions anchored at `START + i` for each `i` in `anchored`, plus `n_busy` working ones.
fn crowd(n_busy: u32, anchored: u32) -> Fleet {
    let mut f = fleet();
    let mut files = Vec::new();
    let mut evs = Vec::new();
    for i in 0..anchored {
        let id = format!("z{i:02}");
        files.push(file(&id, 100 + i, false, u64::from(i)));
        evs.push(ev(&id, START + u64::from(i), "SessionStart"));
    }
    for i in 0..n_busy {
        files.push(file(&format!("w{i:02}"), 200 + i, true, 50));
    }
    f.update(&snap(START + 100, &files, evs));
    f
}

/// The ids the view does not draw, in id order.
fn hidden(v: &FleetView) -> Vec<&str> {
    v.hidden.iter().map(String::as_str).collect()
}

#[test]
fn the_cap_hides_the_longest_idle_anchored_ships_but_keeps_them_in_the_view() {
    let v = crowd(3, 12).view(START + 100);
    assert_eq!((v.ships.len(), v.hidden.len(), v.total), (15, 3, 15));
    assert_eq!(hidden(&v), ["z00", "z01", "z02"]);
    assert!(v.ships.iter().any(|s| s.id == "z00"), "still in the view");
    let out: Vec<&Session> = v
        .ships
        .iter()
        .filter(|s| v.hidden.contains(&s.id))
        .collect();
    assert_eq!(out.len(), 3);
    assert!(
        out.iter()
            .all(|s| matches!(s.activity, Activity::Anchored { .. }))
    );
    assert!(!v.hidden.contains("w02") && !v.hidden.contains("z03"));
}

#[test]
fn exactly_twelve_hides_nothing() {
    let v = crowd(2, 10).view(START + 100);
    assert_eq!((v.ships.len(), v.hidden.len()), (12, 0));
    assert!(v.hidden.is_empty());
    assert_eq!(v.total, 12);
}

#[test]
fn past_twelve_blocked_ships_hide_the_longest_waiting_but_stay_in_the_view() {
    let mut f = fleet();
    let files: Vec<SessionFile> = (0..14)
        .map(|i| file(&format!("b{i:02}"), i + 1, true, 1))
        .collect();
    let evs = files
        .iter()
        .zip(0..)
        .map(|(x, i)| permission(&x.session_id, START + i))
        .collect();
    f.update(&snap(START + 100, &files, evs));
    let v = f.view(START + 100);
    assert_eq!((v.ships.len(), v.total), (14, 14));
    assert_eq!(hidden(&v), ["b00", "b01"]);
    assert!(
        v.ships
            .iter()
            .all(|s| matches!(s.activity, Activity::Blocked { .. }))
    );
    assert!(v.ships.iter().any(|s| s.id == "b00") && v.ships.iter().any(|s| s.id == "b13"));
}

#[test]
fn twenty_sessions_hide_eight_working_ships_whatever_waits() {
    let mut f = fleet();
    let mut files: Vec<SessionFile> = (0..8)
        .map(|i| file(&format!("b{i}"), 100 + i, true, u64::from(i)))
        .collect();
    files.extend((0..12).map(|i| file(&format!("w{i:02}"), 200 + i, true, 50)));
    let evs = (0..8)
        .map(|i| permission(&format!("b{i}"), START + i))
        .collect();
    f.update(&snap(START + 100, &files, evs));
    let v = f.view(START + 100);
    assert_eq!((v.ships.len(), v.hidden.len(), v.total), (20, 8, 20));
    assert!(
        v.hidden.iter().all(|id| id.starts_with('w')),
        "{:?}",
        v.hidden
    );
    let waiting = v
        .ships
        .iter()
        .filter(|s| s.activity.needs_attention())
        .count();
    assert_eq!(waiting, 8);
}

#[test]
fn an_error_ship_outlasts_working_ships_past_twelve() {
    let mut f = fleet();
    let mut files: Vec<SessionFile> = (0..12)
        .map(|i| file(&format!("w{i:02}"), 200 + i, true, 50))
        .collect();
    files.push(file("err", 20, true, 20));
    let evs = vec![EventLine {
        error: Some("overloaded".to_owned()),
        ..ev("err", START + 1, "StopFailure")
    }];
    f.update(&snap(START + 2, &files, evs));
    let v = f.view(START + 2);
    assert_eq!(hidden(&v).len(), 1);
    assert!(!v.hidden.contains("err"), "{:?}", v.hidden);
    assert!(matches!(
        v.ships.iter().find(|s| s.id == "err").map(|s| &s.activity),
        Some(Activity::Error { .. })
    ));
}

#[test]
fn limited_ships_are_hidden_like_anchored_ones() {
    let mut f = crowd(12, 0);
    let mut files: Vec<SessionFile> = (0..12)
        .map(|i| file(&format!("w{i:02}"), 200 + i, true, 50))
        .collect();
    files.push(file("lim", 9, true, 60));
    let mut s = snap(START + 200, &files, vec![]);
    s.transcripts
        .insert("lim".to_owned(), quota(START + 150, 2 * START / 1000));
    f.update(&s);
    let v = f.view(START + 200);
    assert_eq!(hidden(&v), ["lim"]);
}

#[test]
fn usage_share_is_each_sessions_part_of_five_hours_output() {
    let now = START + WINDOW_MS;
    let mut f = fleet();
    let mut s = snap(
        now,
        &[
            file("a", 1, true, 1),
            file("b", 2, true, 2),
            file("c", 3, true, 3),
        ],
        vec![],
    );
    s.transcripts
        .insert("a".to_owned(), output(&[(START - 1, 900), (START, 300)]));
    s.transcripts.insert("b".to_owned(), output(&[(now, 100)]));
    f.update(&s);
    let shares: Vec<Option<u32>> = f
        .view(now)
        .ships
        .iter()
        .map(|x| x.usage_share_pct)
        .collect();
    assert_eq!(shares, [Some(75), Some(25), None]);
}

#[test]
fn no_output_means_no_share() {
    let mut f = fleet();
    let mut s = snap(START, &[file("a", 1, true, 1)], vec![]);
    s.transcripts.insert("a".to_owned(), output(&[]));
    f.update(&s);
    assert_eq!(f.view(START).ships[0].usage_share_pct, None);
}

#[test]
fn the_last_facts_and_point_stay_until_they_change() {
    let mut f = fleet();
    let a = file("a", 1, true, 1);
    let mut s = snap(START, std::slice::from_ref(&a), vec![]);
    let facts = TranscriptFacts {
        model: Some("m".to_owned()),
        branch: Some("main".to_owned()),
        context_tokens: Some(40),
        output: vec![(START, 300)],
        rate_samples: vec![(START, 300)],
        ..TranscriptFacts::default()
    };
    s.transcripts.insert("a".to_owned(), facts);
    s.points.insert("a".to_owned(), 100);
    f.update(&s);
    f.update(&snap(START + 1, &[a], vec![]));
    let ship = &f.view(START + 1).ships[0];
    assert_eq!(ship.model.as_deref(), Some("m"));
    assert_eq!(ship.branch.as_deref(), Some("main"));
    assert_eq!(ship.context.as_ref().unwrap().percent(), Some(40));
    assert_eq!(ship.tokens_per_min, 300);
    assert_eq!(ship.name, "a");
    assert!(!ship.hooks_seen);
}

#[test]
fn ids_pids_and_names_of_live_sessions() {
    let mut f = fleet();
    f.update(&snap(
        START,
        &[file("b", 2, true, 5), file("a", 1, true, 9)],
        vec![],
    ));
    assert_eq!(f.live_ids(), ["b", "a"]);
    assert_eq!((f.pid_of("a"), f.pid_of("x")), (Some(1), None));
    assert_eq!((f.id_of(2).as_deref(), f.id_of(3)), (Some("b"), None));
    assert_eq!(f.name_of("a").as_deref(), Some("a"));
    assert_eq!(f.name_of("x"), None);
}

#[test]
fn the_plan_limit_is_the_latest_reset_and_outlives_its_session() {
    let mut f = fleet();
    let files = [file("a", 1, true, 1), file("b", 2, true, 2)];
    let reset_a = START / 1000 + 50;
    let reset_b = START / 1000 + 100;
    let mut s = snap(START, &files, vec![]);
    s.transcripts.insert("a".to_owned(), quota(START, reset_a));
    s.transcripts.insert("b".to_owned(), quota(START, reset_b));
    s.usage = Some(Usage::default());
    s.hooks_installed = true;
    let out = f.update(&s);
    assert_eq!(out.len(), 2);
    let v = f.view(START);
    assert_eq!(v.plan_limit.unwrap().resets_at_s, reset_b);
    assert_eq!(v.usage, Some(Usage::default()));
    assert!(v.hooks_installed);
    f.update(&snap(reset_b * 1000 - 1, &[], vec![]));
    let v = f.view(reset_b * 1000 - 1);
    assert_eq!(v.plan_limit.map(|l| l.resets_at_s), Some(reset_b));
    assert_eq!((v.usage, v.hooks_installed), (None, false));
    f.update(&snap(reset_b * 1000, &[], vec![]));
    assert_eq!(f.view(reset_b * 1000).plan_limit, None);
}

#[test]
fn the_plan_limit_was_hit_when_the_first_session_ran_into_one() {
    let (near, far) = (START / 1000 + 50, START / 1000 + 100);
    // Whichever session holds the later reset, and whichever of the two was read first.
    for (a, b, reset) in [
        (quota(START - 9, near), quota(START - 2, far), far),
        (quota(START - 2, far), quota(START - 9, near), far),
        (quota(START - 9, far), quota(START - 2, near), far),
        (quota(START - 2, near), quota(START - 9, near), near),
    ] {
        let mut f = fleet();
        let files = [file("a", 1, true, 1), file("b", 2, true, 2)];
        let mut s = snap(START, &files, vec![]);
        s.transcripts.insert("a".to_owned(), a);
        s.transcripts.insert("b".to_owned(), b);
        f.update(&s);
        let limit = f.view(START).plan_limit.unwrap();
        assert_eq!((limit.resets_at_s, limit.hit_ms), (reset, START - 9));
        // It is kept when the sessions are gone.
        f.update(&snap(START + 1, &[], vec![]));
        assert_eq!(f.view(START + 1).plan_limit, Some(limit));
    }
}

#[test]
fn the_view_carries_the_latest_compaction() {
    let mut f = fleet();
    let files = [file("a", 1, true, 1), file("b", 2, true, 1)];
    let mut s = snap(START, &files, vec![]);
    let facts = TranscriptFacts {
        last_compact: Some((START - 5, Some(900))),
        ..TranscriptFacts::default()
    };
    s.transcripts.insert("a".to_owned(), facts);
    f.update(&s);
    let ships = f.view(START).ships;
    let by = |id: &str| ships.iter().find(|x| x.id == id).unwrap().compaction;
    assert_eq!(
        by("a"),
        Some(Compaction {
            at_ms: START - 5,
            pre_tokens: Some(900)
        })
    );
    assert_eq!(by("b"), None);
}

#[test]
fn the_editor_starts_from_the_uncut_name_even_for_a_clashing_long_folder() {
    let mut f = fleet();
    let mut a = file("a", 1, false, 1);
    let mut b = file("b", 2, false, 2);
    let long = "/srv/my-very-long-project-name-here-and-then-some";
    a.cwd = long.into();
    b.cwd = long.into();
    f.update(&snap(START, &[a, b], vec![]));
    let shown = f.name_of("b").unwrap();
    assert!(shown.ends_with(" 2") && shown.contains('…'), "{shown}");
    assert_eq!(
        f.edit_name_of("b").as_deref(),
        Some("my-very-long-project-name-here-and-then-some")
    );
    f.set_custom("a", Some("Loading…".to_owned()));
    assert_eq!(f.edit_name_of("a").as_deref(), Some("Loading…"));
    assert_eq!(f.edit_name_of("nope"), None);
}

#[test]
fn the_cap_hides_the_session_idle_longest_after_a_replay() {
    let hour = 3_600_000;
    let mut f = fleet();
    let mut files = vec![file("recent", 1, true, 1), file("old", 2, true, 2)];
    files.extend((0..11).map(|i| file(&format!("w{i:02}"), 200 + i, true, 50)));
    let evs = vec![stop("recent", START - hour), stop("old", START - 25 * hour)];
    f.update(&snap(START, &files, evs));
    let v = f.view(START);
    assert_eq!(hidden(&v), ["old"]);
}

#[test]
fn anchored_goes_before_done_and_error_stays_past_twelve() {
    let mut f = fleet();
    let mut files: Vec<SessionFile> = (0..12)
        .map(|i| file(&format!("d{i:02}"), i + 1, true, u64::from(i) + 1))
        .collect();
    files.push(file("err", 20, true, 20));
    files.push(file("anc", 30, false, 30));
    let mut evs: Vec<EventLine> = (0..12)
        .map(|i| stop(&format!("d{i:02}"), START + 1))
        .collect();
    evs.push(EventLine {
        error: Some("overloaded".to_owned()),
        ..ev("err", START + 1, "StopFailure")
    });
    f.update(&snap(START + 2, &files, evs));
    let v = f.view(START + 2);
    assert_eq!(v.ships.len(), 14);
    // The anchored ship, then the first of the Done ships that finished together.
    assert_eq!(hidden(&v), ["anc", "d00"]);
    assert!(!v.hidden.contains("err"));
    assert!(v.ships.iter().any(|s| s.id == "anc"), "hidden is not gone");
}

#[test]
fn anchored_and_limited_ships_are_ranked_together_by_idle_time() {
    for (anchored_at, gone) in [(START + 180, "lim"), (START + 120, "anc")] {
        let mut f = fleet();
        let mut files: Vec<SessionFile> = (0..11)
            .map(|i| file(&format!("w{i:02}"), 200 + i, true, 50))
            .collect();
        files.push(file("lim", 9, true, 60));
        files.push(file("anc", 8, false, 70));
        let mut s = snap(
            START + 200,
            &files,
            vec![ev("anc", anchored_at, "SessionStart")],
        );
        s.transcripts
            .insert("lim".to_owned(), quota(START + 150, 2 * START / 1000));
        f.update(&s);
        let v = f.view(START + 200);
        assert_eq!(hidden(&v), [gone], "anchored at {anchored_at}");
    }
}

#[test]
fn a_tie_drops_the_ship_started_first() {
    let mut f = fleet();
    let mut files: Vec<SessionFile> = (0..11)
        .map(|i| file(&format!("w{i:02}"), 200 + i, true, 50))
        .collect();
    files.push(file("alpha", 2, false, 40));
    files.push(file("zeta", 1, false, 30));
    f.update(&snap(START, &files, vec![]));
    let v = f.view(START);
    assert_eq!(hidden(&v), ["zeta"]);
}

#[test]
fn the_cache_clock_needs_both_the_last_request_and_a_known_life() {
    use crate::claude::transcript::cache::Request;
    let request = Request {
        sent_ms: 1_000,
        reply_ms: 4_000,
        tokens: 158_000,
        before_ms: 1_000,
    };
    let mut facts = TranscriptFacts {
        last_request: Some(request),
        ..TranscriptFacts::default()
    };
    assert_eq!(cache_clock(&facts), None);
    facts.cache_life_ms = Some(300_000);
    let clock = CacheClock {
        sent_ms: 1_000,
        lifetime_ms: 300_000,
        tokens: 158_000,
    };
    assert_eq!(cache_clock(&facts), Some(clock));
    facts.last_request = None;
    assert_eq!(cache_clock(&facts), None);
}
