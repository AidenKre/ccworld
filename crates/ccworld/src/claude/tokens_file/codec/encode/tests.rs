//! Tests that the streamed session is the session the tree of values gave: the same bytes for
//! every shape a session takes, since a history file is read by any ccworld.

use super::write_session;
use crate::claude::tokens_file::codec::{encode, oracle};
use crate::tokens::spend::{HelperUse, MORE, Spend, ToolUse, Use};
use crate::tokens::{
    Counts, Detail, History, Label, Ledger, SessionHistory, SmallMap, Start, Tally,
};

/// A small deterministic stream of numbers, some of them large.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let shift = (self.0 >> 58) % 40;
        self.0 >> (24 + shift)
    }

    fn counts(&mut self) -> Counts {
        Counts {
            input: self.next(),
            cache_write: self.next(),
            cache_read: self.next(),
            output: self.next(),
        }
    }

    fn tally(&mut self) -> Tally {
        Tally {
            counts: self.counts(),
            cold: self.next(),
            counted: self.next(),
            subagent_output: self.next(),
        }
    }

    fn detail(&mut self, spend: bool) -> Detail {
        let mut d = Detail {
            requests: self.next(),
            compactions: self.next() % 3,
            cold_write: self.next() % 2 * self.next(),
            subagent_input: self.next() % 2 * self.next(),
            ..Detail::default()
        };
        for model in ["claude-alpha", "claude-beta:1", "m.2@x/y"] {
            if self.next().is_multiple_of(2) {
                d.models.insert(model.to_owned(), self.counts());
            }
        }
        if spend {
            d.spend.context = [self.next(), 0, self.next(), 1];
            d.spend.largest = self.next();
            d.spend.repeat_reads = self.next() % 4;
            d.spend.started_by[1] = Use {
                requests: self.next(),
                counts: self.counts(),
            };
            d.spend.helpers.insert(
                format!("{:016x}", self.next()),
                HelperUse {
                    label: "Explore".to_owned(),
                    model: "claude-alpha".to_owned(),
                    counts: self.counts(),
                    requests: self.next(),
                },
            );
            d.spend.helpers.insert(
                MORE.to_owned(),
                HelperUse {
                    label: MORE.to_owned(),
                    model: "unknown".to_owned(),
                    ..HelperUse::default()
                },
            );
            d.spend.tools.insert(
                "Read".to_owned(),
                ToolUse {
                    calls: self.next(),
                    result_tokens: self.next(),
                    large_results: 0,
                },
            );
        }
        d
    }
}

/// A session of `hours` hours and a few days, each bucket with a detail, and spend in every
/// third.
fn busy(n: &mut Numbers, hours: u64) -> SessionHistory {
    let mut s = SessionHistory {
        label: Label {
            name: "harbour".to_owned(),
            folder: "alpha".to_owned(),
            keeper: false,
        },
        start: Start::Known(n.next()),
        repo: "ccworld".to_owned(),
        ..SessionHistory::default()
    };
    for h in 0..hours {
        let key = 1_767_222_000 + 3600 * h;
        s.hours.insert(key, n.tally());
        s.hour_detail.insert(key, n.detail(h % 3 == 0));
    }
    for d in 0..4 {
        s.days.insert(20_400 + d, n.tally());
        s.day_detail.insert(20_400 + d, n.detail(d == 1));
    }
    s.read_files.extend([0, 0xab, u64::MAX]);
    s
}

fn streamed(s: &SessionHistory) -> String {
    let mut out = String::from("kept");
    write_session(&mut out, s);
    out.strip_prefix("kept").unwrap().to_owned()
}

fn assert_same(s: &SessionHistory) {
    assert_eq!(streamed(s), oracle::session(s).to_compact(), "{s:?}");
}

#[test]
fn sessions_of_falling_size_are_written_as_the_tree_wrote_them() {
    let mut n = Numbers(7);
    let mut history = History {
        backfill_done: true,
        ..History::default()
    };
    // Written in id order, largest first: whatever a longer session left in a reused buffer
    // would show in the shorter one after it.
    let falling = [
        busy(&mut n, 200),
        busy(&mut n, 5),
        SessionHistory::default(),
    ];
    for (i, s) in falling.into_iter().enumerate() {
        history.sessions.insert(format!("s{i}"), s);
    }
    let members: Vec<String> = history
        .sessions
        .iter()
        .map(|(id, s)| {
            format!(
                "{}:{}",
                ccworld_json::write::quote(id),
                oracle::session(s).to_compact()
            )
        })
        .collect();
    let want = format!(
        "{{\"version\":1,\"backfill_done\":true,\"sessions\":{{{}}},\"files\":{{}}}}\n",
        members.join(",")
    );
    let got = encode(&history, &Ledger::default()).unwrap();
    assert_eq!(got.len(), want.len());
    assert!(got == want, "the bytes of the file changed");
}

#[test]
fn a_session_with_nothing_is_written_as_the_tree_wrote_it() {
    assert_same(&SessionHistory::default());
    let counted = SessionHistory {
        hours: SmallMap::from([(3600, Tally::default())]),
        ..SessionHistory::default()
    };
    assert_same(&counted);
    assert_same(&SessionHistory {
        start: Start::Lost,
        ..counted.clone()
    });
}

#[test]
fn every_start_is_written_as_the_tree_wrote_it() {
    let mut n = Numbers(3);
    for start in [
        Start::Unseen,
        Start::Lost,
        Start::Known(0),
        Start::Known(u64::MAX),
    ] {
        for counted in [false, true] {
            let mut s = SessionHistory {
                start,
                ..SessionHistory::default()
            };
            if counted {
                s.days.insert(-5, n.tally());
            }
            assert_same(&s);
        }
    }
}

#[test]
fn names_that_need_escaping_are_written_as_the_tree_wrote_them() {
    let mut n = Numbers(11);
    for name in [
        "",
        "é日本😀",
        "a\"b\\c\nd\te\r\u{8}\u{c}\u{1}\u{1f}\u{7f}",
        "\\",
    ] {
        let mut s = busy(&mut n, 2);
        s.label = Label {
            name: name.to_owned(),
            folder: name.chars().rev().collect(),
            keeper: !name.is_empty(),
        };
        s.repo = name.to_owned();
        for d in s.hour_detail.values_mut() {
            d.spend
                .helpers
                .insert(name.to_owned(), HelperUse::default());
        }
        assert_same(&s);
    }
}

#[test]
fn days_before_the_epoch_and_the_largest_numbers_are_written_as_the_tree_wrote_them() {
    let mut s = SessionHistory::default();
    let big = Counts {
        input: u64::MAX,
        cache_write: u64::MAX,
        cache_read: 0,
        output: 1,
    };
    for day in [i64::MIN, -1, 0, i64::MAX] {
        s.days.insert(
            day,
            Tally {
                counts: big,
                cold: u64::MAX,
                counted: 0,
                subagent_output: u64::MAX,
            },
        );
        s.day_detail.insert(
            day,
            Detail {
                requests: u64::MAX,
                models: SmallMap::from([("claude-alpha".to_owned(), big)]),
                cold_write: u64::MAX,
                subagent_cache_read: u64::MAX,
                ..Detail::default()
            },
        );
    }
    s.hours.insert(u64::MAX, Tally::default());
    assert_same(&s);
}

#[test]
fn a_detail_with_a_compaction_and_no_tally_is_written_as_the_tree_wrote_it() {
    let mut s = SessionHistory::default();
    s.hour_detail.insert(
        7200,
        Detail {
            compactions: 1,
            ..Detail::default()
        },
    );
    assert_same(&s);
}

#[test]
fn the_extra_numbers_and_the_spend_are_each_left_out_when_nothing_is_in_them() {
    let mut n = Numbers(5);
    let mut s = busy(&mut n, 3);
    for d in s.hour_detail.values_mut().chain(s.day_detail.values_mut()) {
        d.cold_write = 0;
        d.subagent_input = 0;
        d.subagent_cache_write = 0;
        d.subagent_cache_read = 0;
        d.spend = Spend::default();
    }
    s.read_files.clear();
    let text = streamed(&s);
    assert!(!text.contains("\"more\"") && !text.contains("\"spend\""));
    assert_same(&s);
    // One of them back, in a day only.
    s.day_detail
        .values_mut()
        .next()
        .unwrap()
        .subagent_cache_write = 9;
    assert!(streamed(&s).contains("\"more\":{\"hours\":{},\"days\":{\"20400\":[0,0,9,0]}}"));
    assert_same(&s);
    s.read_files.insert(1);
    assert!(
        streamed(&s)
            .contains("\"spend\":{\"hours\":{},\"days\":{},\"reads\":[\"0000000000000001\"]}")
    );
    assert_same(&s);
}
