//! Tests for the keeper over whole ticks: the lighthouse's panel once it is selected, and the
//! status line once an attempt is answered, in rows that the top bar cannot take from it.

use std::sync::mpsc::channel;

use ccworld_term::{Cell, Outcome, Reason};

use super::*;
use crate::claude::statusline_input::StatuslineSnapshot;
use crate::claude::transcript::{ApiError, QuotaHit, TranscriptFacts};
use crate::model::types::{Activity, Usage, UsageWindow};
use crate::statusline::encode_snapshot;

/// Every row of the last frame as text.
fn screen(term: &Term) -> Vec<String> {
    let frame = term.fake.frames.last().unwrap();
    (0..frame.rows())
        .map(|row| {
            (0..frame.cols())
                .filter_map(|col| match frame.get(col, row) {
                    Some(Cell::Glyph { ch, .. }) => Some(ch),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

fn shows(term: &Term, words: &str) -> bool {
    screen(term).iter().any(|row| row.contains(words))
}

#[test]
fn a_tick_draws_the_selected_lighthouse_and_then_the_answer() {
    let r = rig("run-keeper");
    r.session(11, "a");
    let mut app = r.app().with_keeper(Box::new(|_, _| {
        let (send, answer) = channel();
        send.send(Ok(Outcome::Focused)).ok();
        answer
    }));
    let (mut src, mut term) = (r.sources(), r.term());
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(shows(&term, "L lighthouse"));
    app.handle(&Input::Key(Key::Char('L')), &mut term, START);
    app.tick(&mut src, &mut term, START + TICK_MS).unwrap();
    assert!(
        shows(&term, "Enter: open the keeper"),
        "{:?}",
        screen(&term)
    );
    assert!(!shows(&term, "Enter: switch to it"));
    assert!(!shows(&term, "keeper focused"));
    app.handle(&Input::Key(Key::Enter), &mut term, START + TICK_MS);
    app.tick(&mut src, &mut term, START + 2 * TICK_MS).unwrap();
    let rows = screen(&term);
    assert!(rows[1].contains("keeper focused"), "{rows:?}");
    assert!(!rows[0].contains("keeper focused"), "{}", rows[0]);
}

/// A harbour whose top row is as full as it gets: both usage windows, a plan limit and ships
/// past the twelve berths. Returns the time of the last tick.
fn crowded(r: &Rig, app: &mut App, src: &mut Sources, term: &mut Term) -> u64 {
    for pid in 11..25 {
        r.session(pid, &format!("s{pid}"));
    }
    let window = |used_pct, after_s| {
        Some(UsageWindow {
            used_pct,
            resets_at_s: START / 1000 + after_s,
        })
    };
    let usage = Usage {
        five_hour: window(100, 3_600),
        seven_day: window(100, 600_000),
    };
    let snap = StatuslineSnapshot {
        session_id: "s11".into(),
        ts_ms: START,
        usage,
    };
    r.dir
        .write("state/statusline/s11.json", &encode_snapshot(&snap));
    let mut hit = src.poll(START);
    let facts = TranscriptFacts {
        api_error: Some(ApiError {
            ts_ms: START,
            kind: "rate_limit".to_owned(),
            quota: Some(QuotaHit {
                window: "five_hour".to_owned(),
                resets_at_s: START / 1000 + 3_600,
                hit_ms: START,
            }),
        }),
        ..TranscriptFacts::default()
    };
    hit.transcripts.insert("s11".to_owned(), facts);
    app.fleet.update(&hit);
    let mut now = START;
    app.tick(src, term, now).unwrap();
    while !shows(term, "7d ") && now < START + 10_000 {
        now += TICK_MS;
        app.tick(src, term, now).unwrap();
    }
    let top = &screen(term)[0];
    for part in ["plan limit", "5h ", "7d ", "+2 hidden"] {
        assert!(top.contains(part), "{part}: {top}");
    }
    now
}

#[test]
fn every_refusal_is_readable_to_its_end_however_full_the_top_row_is() {
    let long = "/srv/a-very-long-directory-name".repeat(12);
    let refusals = [
        Reason::Unsupported,
        Reason::Elsewhere,
        Reason::Unrecorded,
        // As long as the longest cause the adapter gives, so the line takes two rows.
        Reason::RemoteOff(
            "several other instances are listening; set CCWORLD_OTHER_SOCKET".to_owned(),
        ),
        Reason::Failed(format!("cannot use {long}/keeper.tab: Permission denied")),
    ];
    for why in refusals {
        // The last two words, where a reason says what to do; the second row of one that wraps
        // starts with them.
        let words = why.to_string();
        let mut last: Vec<&str> = words.rsplit(' ').take(2).collect();
        last.reverse();
        let end = last.join(" ");
        let r = rig("run-keeper-full");
        let refusal = why.clone();
        let mut app = r.app().with_keeper(Box::new(move |_, _| {
            let (send, answer) = channel();
            send.send(Err(refusal.clone())).ok();
            answer
        }));
        let (mut src, mut term) = (r.sources(), r.term());
        let now = crowded(&r, &mut app, &mut src, &mut term);
        let top = screen(&term)[0].clone();
        app.handle(&Input::Key(Key::Char('L')), &mut term, now);
        app.handle(&Input::Key(Key::Enter), &mut term, now);
        app.tick(&mut src, &mut term, now + TICK_MS).unwrap();
        let rows = screen(&term);
        assert!(shows(&term, "keeper not opened: "), "{why}: {rows:?}");
        assert!(shows(&term, &end), "{why}: {rows:?}");
        let off = matches!(why, Reason::RemoteOff(_));
        assert_eq!(shows(&term, "): turn it on and"), off, "{why}: {rows:?}");
        assert!(rows[0].contains("+2 hidden"), "{top} became {}", rows[0]);
        // Shown once: the notices keep none of it.
        assert!(!rows[0].contains("keeper"), "{}", rows[0]);
        app.tick(&mut src, &mut term, now + TICK_MS + FLASH_MS)
            .unwrap();
        assert!(!shows(&term, "keeper not opened"), "{:?}", screen(&term));
    }
}

#[test]
fn a_later_message_takes_the_top_row_as_before_and_ends_the_answer() {
    let r = rig("run-keeper-later");
    r.session(11, "a");
    let mut app = r.app().with_keeper(Box::new(|_, _| {
        let (send, answer) = channel();
        send.send(Ok(Outcome::Opened)).ok();
        answer
    }));
    let (mut src, mut term) = (r.sources(), r.term());
    app.handle(&Input::Key(Key::Char('L')), &mut term, START);
    app.handle(&Input::Key(Key::Enter), &mut term, START);
    app.tick(&mut src, &mut term, START).unwrap();
    assert!(screen(&term)[1].contains("keeper opened"));
    app.flash = Some(("session ended".to_owned(), START));
    app.tick(&mut src, &mut term, START + TICK_MS).unwrap();
    let rows = screen(&term);
    assert!(rows[0].contains("session ended"), "{rows:?}");
    assert!(!shows(&term, "keeper opened"), "{rows:?}");
}

#[test]
fn a_done_keeper_is_asked_about_and_settles_once_looked_at() {
    let r = rig("run-keeper-done");
    r.session(71, "k");
    r.dir.write("state/ccworld_keeper.tab", "k\n71\n");
    r.ev("k", START + 100, "Stop");
    let (mut app, mut src, mut term) = (r.app(), r.sources(), r.term());
    app.tick(&mut src, &mut term, START + 200).unwrap();
    let activity = |app: &App| app.fleet.view(START + 3_000).keeper.map(|k| k.activity);
    let done = Activity::Done {
        since_ms: START + 100,
    };
    assert_eq!(activity(&app), Some(done));
    app.tick(&mut src, &mut term, START + 1_500).unwrap();
    assert_eq!(term.fake.focus_asks.first(), Some(&vec![71]));
    app.handle(&Input::Focused { pids: vec![71] }, &mut term, START + 1_600);
    app.tick(&mut src, &mut term, START + 2_000).unwrap();
    let settled = activity(&app);
    assert!(
        matches!(settled, Some(Activity::Anchored { .. })),
        "{settled:?}"
    );
}

#[test]
fn o_leaves_the_screen_the_selection_and_the_keeper_as_they_were() {
    let draw = |name: &str, keys: &[Key]| {
        let r = rig(name);
        r.session(11, "a");
        let asked = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = std::rc::Rc::clone(&asked);
        let mut app = r.app().with_keeper(Box::new(move |_, _| {
            count.set(count.get() + 1);
            channel().1
        }));
        let (mut src, mut term) = (r.sources(), r.term());
        app.tick(&mut src, &mut term, START).unwrap();
        for key in keys {
            app.handle(&Input::Key(*key), &mut term, START);
        }
        app.tick(&mut src, &mut term, START + TICK_MS).unwrap();
        (screen(&term), app.selection.on_lighthouse(), asked.get())
    };
    let still = draw("run-keeper-still", &[]);
    assert!(
        still
            .0
            .iter()
            .any(|row| row.contains("Enter: switch to it"))
    );
    assert_eq!(draw("run-keeper-o", &[Key::Char('o')]), still);
    let lit = draw("run-keeper-lit", &[Key::Char('L')]);
    assert_ne!(lit, still, "the same ticks with L show the lighthouse");
    assert!(lit.1);
    let o = draw("run-keeper-lit-o", &[Key::Char('L'), Key::Char('o')]);
    assert_eq!(
        o, lit,
        "o on the lighthouse leaves it selected and opens nothing"
    );
    assert_eq!(o.2, 0);
}
