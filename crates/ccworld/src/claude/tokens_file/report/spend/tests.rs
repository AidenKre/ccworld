//! Tests for the `helpers`, `context` and `started_by` members of a printed row.

use super::members;
use crate::claude::transcript::marks::Starter;
use crate::tokens::Counts;
use crate::tokens::spend::{HelperUse, MORE, Spend, Use};
use ccworld_json::Value;

fn helper(label: &str, output: u64) -> HelperUse {
    HelperUse {
        label: label.to_owned(),
        model: "claude-x".to_owned(),
        counts: Counts {
            input: 1,
            cache_write: 2,
            cache_read: 3,
            output,
        },
        requests: 1,
    }
}

fn printed(spend: &Spend) -> String {
    Value::Object(members(spend)).to_compact()
}

#[test]
fn helpers_print_largest_first_with_more_last() {
    let mut s = Spend::default();
    s.helpers
        .insert("00000000000000a1".to_owned(), helper("Plan", 1));
    s.helpers
        .insert("00000000000000a2".to_owned(), helper("Explore", 50));
    s.helpers
        .insert("00000000000000a3".to_owned(), helper("Alpha", 1));
    s.helpers.insert(MORE.to_owned(), helper(MORE, 900));
    let text = printed(&s);
    let order: Vec<usize> = ["Explore", "Alpha", "Plan", MORE]
        .iter()
        .map(|l| text.find(&format!(r#""label":"{l}""#)).unwrap())
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
    assert!(text.starts_with(concat!(
        r#"{"helpers":[{"label":"Explore","model":"claude-x","input":1,"cache_write":2,"#,
        r#""cache_read":3,"output":50,"requests":1},"#
    )));
}

#[test]
fn helpers_of_one_size_and_label_keep_the_order_of_their_keys() {
    let mut s = Spend::default();
    let mut second = helper("Plan", 1);
    second.requests = 2;
    s.helpers.insert("00000000000000b2".to_owned(), second);
    s.helpers
        .insert("00000000000000b1".to_owned(), helper("Plan", 1));
    let text = printed(&s);
    let one = text.find(r#""requests":1"#).unwrap();
    let two = text.find(r#""requests":2"#).unwrap();
    assert!(one < two, "{text}");
}

#[test]
fn context_and_starters_print_every_key() {
    let mut s = Spend {
        context: [1, 2, 3, 4],
        largest: 150_001,
        ..Spend::default()
    };
    s.started_by[Starter::Task.index()] = Use {
        requests: 5,
        counts: Counts {
            input: 6,
            cache_write: 7,
            cache_read: 8,
            output: 9,
        },
    };
    assert_eq!(
        printed(&s),
        concat!(
            r#"{"helpers":[],"context":{"under_50k":1,"from_50k":2,"from_100k":3,"#,
            r#""over_150k":4,"largest":150001},"started_by":{"user":{"requests":0,"#,
            r#""input":0,"cache_write":0,"cache_read":0,"output":0},"session":{"#,
            r#""requests":0,"input":0,"cache_write":0,"cache_read":0,"output":0},"#,
            r#""task":{"requests":5,"input":6,"cache_write":7,"cache_read":8,"output":9},"#,
            r#""other":{"requests":0,"input":0,"cache_write":0,"cache_read":0,"output":0}},"#,
            r#""tools":{},"repeat_reads":0}"#
        )
    );
}
