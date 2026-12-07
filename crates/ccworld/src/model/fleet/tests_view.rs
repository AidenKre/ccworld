use super::tests::{START, ev, file, fleet, output, permission, quota, snap, stop};
use super::*;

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

#[test]
fn the_cap_hides_the_longest_idle_anchored_ships() {
    let v = crowd(3, 12).view(START + 100);
    assert_eq!(v.ships.len(), MAX_SHIPS);
    assert_eq!(v.hidden_anchored, 3);
    assert_eq!(v.total, 15);
    let shown: Vec<&str> = v.ships.iter().map(|s| s.id.as_str()).collect();
    assert!(!shown.contains(&"z00") && !shown.contains(&"z02"));
    assert!(shown.contains(&"z03") && shown.contains(&"w02"));
}

#[test]
fn the_cap_hides_the_next_longest_idle_ship_instead_of_the_kept_one() {
    let v = crowd(3, 12).view_keeping(START + 100, Some("z00"));
    assert_eq!((v.ships.len(), v.hidden_anchored), (MAX_SHIPS, 3));
    let shown: Vec<&str> = v.ships.iter().map(|s| s.id.as_str()).collect();
    assert!(shown.contains(&"z00"));
    assert!(!shown.contains(&"z01") && !shown.contains(&"z02") && !shown.contains(&"z03"));
    assert!(shown.contains(&"z04"));
}

#[test]
fn exactly_twelve_hides_nothing() {
    let v = crowd(2, 10).view(START + 100);
    assert_eq!((v.ships.len(), v.hidden_anchored), (12, 0));
}

#[test]
fn blocked_ships_are_never_hidden() {
    let mut f = fleet();
    let files: Vec<SessionFile> = (0..14)
        .map(|i| file(&format!("b{i}"), i + 1, true, 1))
        .collect();
    let evs = files
        .iter()
        .map(|x| permission(&x.session_id, START))
        .collect();
    f.update(&snap(START, &files, evs));
    let v = f.view(START);
    assert_eq!((v.ships.len(), v.hidden_anchored), (14, 0));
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
    assert_eq!((v.ships.len(), v.hidden_anchored), (12, 1));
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
    assert_eq!(ship.tokens_per_sec, 10);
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
    let long = "/srv/my-very-long-project-name-here";
    a.cwd = long.into();
    b.cwd = long.into();
    f.update(&snap(START, &[a, b], vec![]));
    let shown = f.name_of("b").unwrap();
    assert!(shown.ends_with(" 2") && shown.contains('…'), "{shown}");
    assert_eq!(
        f.edit_name_of("b").as_deref(),
        Some("my-very-long-project-name-here")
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
    let shown: Vec<&str> = v.ships.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(v.hidden_anchored, 1);
    assert!(shown.contains(&"recent"), "shown: {shown:?}");
    assert!(!shown.contains(&"old"), "shown: {shown:?}");
}

#[test]
fn done_and_error_ships_are_never_hidden() {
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
    let shown: Vec<&str> = v.ships.iter().map(|s| s.id.as_str()).collect();
    assert_eq!((v.ships.len(), v.hidden_anchored), (13, 1));
    assert!(!shown.contains(&"anc"), "{shown:?}");
    assert!(
        shown.contains(&"err") && (0..12).all(|i| shown.contains(&format!("d{i:02}").as_str()))
    );
}

#[test]
fn anchored_and_limited_ships_are_ranked_together_by_idle_time() {
    for (anchored_at, hidden) in [(START + 180, "lim"), (START + 120, "anc")] {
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
        let shown: Vec<&str> = v.ships.iter().map(|x| x.id.as_str()).collect();
        assert_eq!((v.ships.len(), v.hidden_anchored), (12, 1));
        assert!(
            !shown.contains(&hidden),
            "anchored at {anchored_at}: {shown:?}"
        );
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
    let shown: Vec<&str> = v.ships.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(v.hidden_anchored, 1);
    assert!(
        shown.contains(&"alpha") && !shown.contains(&"zeta"),
        "{shown:?}"
    );
}
