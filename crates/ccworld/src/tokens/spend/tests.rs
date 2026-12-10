//! Tests for what a bucket's requests went to: context sizes at each edge, starters, helpers
//! with and without a meta file, the helper past the cap, how far a key is looked for, and
//! folding into a day.

use super::*;
use crate::tokens::{Counts, History, Reply};

/// 2026-01-02T03:00:00Z, an hour start.
const H: u64 = 1_767_322_800;

fn counts(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}

fn reply(id: &str, counts: Counts) -> Reply {
    Reply {
        id: id.to_owned(),
        ts_ms: (H + 60) * 1000,
        counts,
        cold: None,
        subagent: false,
        top_up: false,
        cwd_folder: None,
        cwd: None,
        model: Some("claude-x".to_owned()),
    }
}

fn spend(h: &History) -> Spend {
    let mut sum = Spend::default();
    let s = &h.sessions["s1"];
    for d in s.hour_detail.values().chain(s.day_detail.values()) {
        sum.add(&d.spend);
    }
    sum
}

fn helper(key: &str, label: Option<&str>) -> Helper {
    Helper {
        key: key.to_owned(),
        label: label.map(str::to_owned),
        model: Some("meta-model".to_owned()),
    }
}

#[test]
fn each_context_edge_falls_in_its_size() {
    assert_eq!(context_size(0), 0);
    assert_eq!(context_size(49_999), 0);
    assert_eq!(context_size(50_000), 1);
    assert_eq!(context_size(99_999), 1);
    assert_eq!(context_size(100_000), 2);
    assert_eq!(context_size(150_000), 2);
    assert_eq!(context_size(150_001), 3);
    let mut h = History::default();
    for (i, total) in [49_999, 50_000, 100_000, 150_000, 150_001]
        .iter()
        .enumerate()
    {
        let r = reply(&format!("m{i}"), counts(total - 3, 1, 2, 7));
        h.add_spend("s1", &r, Starter::User, None);
    }
    let s = spend(&h);
    assert_eq!(s.context, [1, 1, 2, 1]);
    assert_eq!(s.largest, 150_001);
}

#[test]
fn a_request_goes_to_its_starter_and_a_top_up_adds_tokens_only() {
    let mut h = History::default();
    h.add_spend(
        "s1",
        &reply("a", counts(1, 2, 3, 4)),
        Starter::Session,
        None,
    );
    h.add_spend("s1", &reply("b", counts(10, 0, 0, 1)), Starter::Task, None);
    let mut top = reply("b", counts(0, 0, 0, 5));
    top.top_up = true;
    h.add_spend("s1", &top, Starter::Task, None);
    let s = spend(&h);
    assert_eq!(
        s.started_by[Starter::Session.index()],
        Use {
            requests: 1,
            counts: counts(1, 2, 3, 4),
        }
    );
    assert_eq!(
        s.started_by[Starter::Task.index()],
        Use {
            requests: 1,
            counts: counts(10, 0, 0, 6),
        }
    );
    assert_eq!(s.started_by[Starter::User.index()], Use::default());
    assert_eq!(s.context, [2, 0, 0, 0]);
    assert_eq!(s.largest, 10);
    assert!(s.helpers.is_empty());
}

#[test]
fn a_helper_takes_its_reply_model_and_its_meta_kind_or_unknown() {
    let mut h = History::default();
    let with = helper("00000000000000a1", Some("Explore"));
    let without = Helper {
        key: "00000000000000a2".to_owned(),
        label: None,
        model: None,
    };
    h.add_spend(
        "s1",
        &reply("a", counts(1, 2, 3, 4)),
        Starter::Other,
        Some(&with),
    );
    let first = spend(&h);
    assert_eq!(first.helpers["00000000000000a1"].model, "claude-x");
    let mut unnamed = reply("b", counts(5, 0, 0, 1));
    unnamed.model = None;
    h.add_spend("s1", &unnamed, Starter::Other, Some(&without));
    h.add_spend("s1", &unnamed, Starter::Other, Some(&with));
    let s = spend(&h);
    // Its second reply names no model, so the meta file's is taken, and two models are none.
    assert_eq!(
        s.helpers["00000000000000a1"],
        HelperUse {
            label: "Explore".to_owned(),
            model: UNKNOWN.to_owned(),
            counts: counts(6, 2, 3, 5),
            requests: 2,
        }
    );
    assert_eq!(
        s.helpers["00000000000000a2"],
        HelperUse {
            label: UNKNOWN.to_owned(),
            model: UNKNOWN.to_owned(),
            counts: counts(5, 0, 0, 1),
            requests: 1,
        }
    );
}

#[test]
fn the_helper_past_the_hundredth_is_summed_under_more() {
    let mut h = History::default();
    for i in 0..=MAX_HELPERS {
        let key = format!("{i:016x}");
        let r = reply(&format!("m{i}"), counts(1, 0, 0, 1));
        h.add_spend("s1", &r, Starter::Other, Some(&helper(&key, Some("Plan"))));
    }
    // A helper already kept stays apart however many there are.
    let again = reply("again", counts(1, 0, 0, 1));
    h.add_spend(
        "s1",
        &again,
        Starter::Other,
        Some(&helper(&format!("{:016x}", 0), Some("Plan"))),
    );
    let s = spend(&h);
    assert_eq!(s.helpers.len(), MAX_HELPERS + 1);
    assert_eq!(
        s.helpers[MORE],
        HelperUse {
            label: MORE.to_owned(),
            model: "claude-x".to_owned(),
            counts: counts(1, 0, 0, 1),
            requests: 1,
        }
    );
    assert_eq!(s.helpers[&format!("{:016x}", 0)].requests, 2);
}

#[test]
fn helpers_of_two_models_under_one_key_show_unknown() {
    let mut a = HelperUse {
        label: MORE.to_owned(),
        model: "m1".to_owned(),
        ..HelperUse::default()
    };
    a.add(&HelperUse {
        label: MORE.to_owned(),
        model: UNKNOWN.to_owned(),
        requests: 1,
        ..HelperUse::default()
    });
    assert_eq!(a.model, "m1");
    a.add(&HelperUse {
        label: MORE.to_owned(),
        model: "m2".to_owned(),
        requests: 1,
        ..HelperUse::default()
    });
    assert_eq!(
        (a.label.as_str(), a.model.as_str(), a.requests),
        (MORE, UNKNOWN, 2)
    );
    let mut empty = HelperUse::default();
    empty.add(&a);
    assert_eq!(empty, a);
}

#[test]
fn spends_add_and_keep_the_larger_largest() {
    let mut a = Spend {
        context: [1, 2, 3, u64::MAX],
        largest: 9,
        ..Spend::default()
    };
    let b = Spend {
        context: [1, 1, 1, 1],
        largest: 4,
        ..Spend::default()
    };
    a.add(&b);
    assert_eq!(a.context, [2, 3, 4, u64::MAX]);
    assert_eq!(a.largest, 9);
    let mut c = Spend::default();
    c.add(&a);
    assert_eq!(c.largest, 9);
}

#[test]
fn folding_an_hour_into_a_day_keeps_its_spend() {
    let mut h = History::default();
    let r = reply("a", counts(60_000, 0, 0, 3));
    h.add("s1", &r);
    h.add_spend(
        "s1",
        &r,
        Starter::User,
        Some(&helper("00000000000000b1", Some("Plan"))),
    );
    let before = spend(&h);
    assert!(h.fold(H + 40 * 86_400, &|_| 0));
    let s = &h.sessions["s1"];
    assert!(s.hour_detail.is_empty());
    let day = i64::try_from(H / 86_400).unwrap();
    assert_eq!(s.day_detail[&day].spend, before);
    assert_eq!(before.context, [0, 1, 0, 0]);
    assert_eq!(before.started_by[Starter::User.index()].requests, 1);
}

#[test]
fn a_key_is_looked_for_no_further_than_the_first_bucket_holding_it() {
    use std::cell::Cell;
    let map = |keys: &[&str]| -> BTreeMap<String, u64> {
        keys.iter().map(|k| ((*k).to_owned(), 1)).collect()
    };
    let first = map(&["a"]);
    let rest = [map(&["b", MORE]), map(&["c", "a"]), map(&["d"])];
    let read = Cell::new(0);
    let maps = || std::iter::once(&first).chain(rest.iter().inspect(|_| read.set(read.get() + 1)));
    assert_eq!(kept_key("a", 1, maps()), "a");
    assert_eq!(read.get(), 0);
    assert_eq!(kept_key("c", 1, maps()), "c");
    assert_eq!(read.get(), 2);

    // A new key is kept while fewer than the cap are held, `more` aside.
    assert_eq!(kept_key("e", 5, maps()), "e");
    assert_eq!(kept_key("e", 4, maps()), MORE);
    assert_eq!(kept_key::<u64>("e", 4, std::iter::empty()), "e");
}
