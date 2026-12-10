//! Tests for what a session and a bucket hold since record 0090: the size a session started at,
//! the cache written on cold requests, and the subagents' input and cache. On replies written
//! by hand.

use std::path::Path;

use super::*;

/// 2026-01-02T03:00:00Z, the start of an hour.
const H: u64 = 1_767_322_800;

fn reply(id: &str, hour: u64, counts: Counts) -> Reply {
    Reply {
        id: id.to_owned(),
        ts_ms: hour * 1000,
        counts,
        cold: Some(false),
        subagent: false,
        top_up: false,
        cwd_folder: None,
        cwd: None,
        model: None,
    }
}

fn counts(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}

fn held(h: &History) -> &SessionHistory {
    &h.sessions["s1"]
}

#[test]
fn the_first_reply_outside_subagents_sets_the_size_and_no_later_one_changes_it() {
    let mut h = History::default();
    let file = Path::new("/t/a.jsonl");
    let mut l = Ledger::default();
    assert_eq!(h.sessions.get("s1").map(|s| s.start), None);
    // A subagent's reply first, and a top-up: neither is the start.
    let sub = Reply {
        subagent: true,
        ..reply("sub", H, counts(900, 900, 900, 1))
    };
    count(&mut h, &mut l, file, "s1", &sub);
    assert_eq!(held(&h).start, Start::Unseen);
    count(
        &mut h,
        &mut l,
        file,
        "s1",
        &reply("a", H, counts(1, 2, 30, 7)),
    );
    assert_eq!(held(&h).start, Start::Known(33));
    let top_up = Reply {
        top_up: true,
        ..reply("a", H, counts(0, 0, 0, 3))
    };
    count(&mut h, &mut l, file, "s1", &top_up);
    count(
        &mut h,
        &mut l,
        file,
        "s1",
        &reply("b", H + 7200, counts(5, 5, 500, 9)),
    );
    assert_eq!(held(&h).start, Start::Known(33));
}

#[test]
fn a_copy_of_earlier_replies_in_a_second_file_leaves_the_size_held() {
    let mut h = History::default();
    let mut l = Ledger::default();
    let (first, copy) = (Path::new("/t/a.jsonl"), Path::new("/t/b.jsonl"));
    count(
        &mut h,
        &mut l,
        first,
        "s1",
        &reply("a", H, counts(1, 2, 30, 7)),
    );
    // The resumed file repeats "a" and adds "c"; nothing it holds changes the start.
    assert!(!count(
        &mut h,
        &mut l,
        copy,
        "s1",
        &reply("a", H, counts(1, 2, 30, 7))
    ));
    assert!(count(
        &mut h,
        &mut l,
        copy,
        "s1",
        &reply("c", H, counts(100, 0, 0, 1))
    ));
    assert_eq!(held(&h).start, Start::Known(33));
}

#[test]
fn a_session_counted_before_the_size_was_kept_never_gets_one() {
    let mut h = History::default();
    h.sessions.insert(
        "s1".to_owned(),
        SessionHistory {
            start: Start::Lost,
            ..SessionHistory::default()
        },
    );
    h.add("s1", &reply("late", H, counts(8, 8, 8, 8)));
    assert_eq!(held(&h).start, Start::Lost);
}

#[test]
fn cold_write_adds_the_cache_written_by_cold_requests_only() {
    let mut h = History::default();
    let cold = Reply {
        cold: Some(true),
        ..reply("cold", H, counts(5, 40, 1, 2))
    };
    let warm = reply("warm", H, counts(1, 7, 90, 2));
    let first = Reply {
        cold: None,
        ..reply("first", H, counts(1, 1000, 0, 2))
    };
    let top_up = Reply {
        cold: None,
        top_up: true,
        ..reply("cold", H, counts(0, 300, 0, 1))
    };
    for r in [&first, &cold, &warm, &top_up] {
        h.add("s1", r);
    }
    let detail = &held(&h).hour_detail[&H];
    assert_eq!(detail.cold_write, 40);
    assert_eq!(held(&h).hours[&H].cold, 1);
    let later = Reply {
        cold: Some(true),
        ..reply("cold2", H, counts(0, 2, 0, 0))
    };
    h.add("s1", &later);
    assert_eq!(held(&h).hour_detail[&H].cold_write, 42);
}

#[test]
fn a_subagent_reply_and_its_top_up_add_to_the_three_input_kinds() {
    let mut h = History::default();
    let sub = Reply {
        subagent: true,
        ..reply("s", H, counts(3, 4, 5, 6))
    };
    let top_up = Reply {
        top_up: true,
        ..sub.clone()
    };
    h.add("s1", &sub);
    h.add("s1", &top_up);
    h.add("s1", &reply("main", H, counts(100, 200, 300, 400)));
    let d = &held(&h).hour_detail[&H];
    assert_eq!(
        (
            d.subagent_input,
            d.subagent_cache_write,
            d.subagent_cache_read
        ),
        (6, 8, 10)
    );
    let t = &held(&h).hours[&H];
    assert_eq!(t.counts, counts(106, 208, 310, 412));
    assert_eq!(t.subagent_output, 12);
}

#[test]
fn folding_an_hour_into_a_day_keeps_cold_write_and_the_subagent_kinds() {
    let mut h = History::default();
    let cold = Reply {
        cold: Some(true),
        ..reply("c", H, counts(1, 40, 1, 2))
    };
    let sub = Reply {
        subagent: true,
        ..reply("s", H, counts(3, 4, 5, 6))
    };
    h.add("s1", &cold);
    h.add("s1", &sub);
    let day = i64::try_from(H / 86_400).unwrap();
    let older = Detail {
        cold_write: 2,
        ..Detail::default()
    };
    h.sessions
        .get_mut("s1")
        .unwrap()
        .day_detail
        .insert(day, older);
    assert!(h.fold(H + 40 * 86_400, &|_| 0));
    let s = held(&h);
    assert!(s.hour_detail.is_empty());
    let d = &s.day_detail[&day];
    assert_eq!(d.cold_write, 42);
    assert_eq!(
        (
            d.subagent_input,
            d.subagent_cache_write,
            d.subagent_cache_read
        ),
        (3, 4, 5)
    );
    assert_eq!(s.start, Start::Known(42));
}

#[test]
fn details_add_the_new_fields_and_stop_at_the_largest_number() {
    let mut a = Detail {
        cold_write: u64::MAX,
        subagent_input: 1,
        subagent_cache_write: u64::MAX,
        subagent_cache_read: 2,
        ..Detail::default()
    };
    a.add(&Detail {
        cold_write: 1,
        subagent_input: 10,
        subagent_cache_write: 1,
        subagent_cache_read: 20,
        ..Detail::default()
    });
    assert_eq!(
        (
            a.cold_write,
            a.subagent_input,
            a.subagent_cache_write,
            a.subagent_cache_read
        ),
        (u64::MAX, 11, u64::MAX, 22)
    );
}

#[test]
fn an_empty_repository_name_leaves_the_one_held() {
    let mut h = History::default();
    h.set_repo("s1", "harbour");
    h.set_repo("s1", "");
    assert_eq!(held(&h).repo, "harbour");
    h.set_repo("s1", "fleet");
    assert_eq!(held(&h).repo, "fleet");
}

#[test]
fn the_screens_copy_has_neither_the_size_nor_the_repository() {
    let mut h = History::default();
    h.add("s1", &reply("a", H, counts(1, 2, 30, 7)));
    h.set_repo("s1", "harbour");
    let copy = h.without_detail();
    assert_eq!(copy.sessions["s1"].start, Start::Unseen);
    assert_eq!(copy.sessions["s1"].repo, "");
}
