//! What the token command's tests share about the `helpers`, `context` and `started_by` of a
//! row (docs/decisions/0092): the members of a row with none, and the example's spend.

use crate::tokens::spend::{HelperUse, Spend, ToolUse, Use};
use crate::tokens::{Counts, Starter};

/// The `helpers`, `context`, `started_by`, `tools` and `repeat_reads` of a row whose requests
/// were counted before they were kept: none of them, all zero.
pub(super) const NO_SPEND: &str = concat!(
    r#""helpers":[],"context":{"under_50k":0,"from_50k":0,"from_100k":0,"over_150k":0,"#,
    r#""largest":0},"started_by":{"user":{"requests":0,"input":0,"cache_write":0,"#,
    r#""cache_read":0,"output":0},"session":{"requests":0,"input":0,"cache_write":0,"#,
    r#""cache_read":0,"output":0},"task":{"requests":0,"input":0,"cache_write":0,"#,
    r#""cache_read":0,"output":0},"other":{"requests":0,"input":0,"cache_write":0,"#,
    r#""cache_read":0,"output":0}},"#,
    r#""tools":{},"repeat_reads":0"#
);

/// The spend of the example's hour: one helper, five requests of three context sizes, four a
/// person started and one a task, and three reads, one a repeat and one large.
pub(super) fn example_spend() -> Spend {
    let kinds = |input, cache_write, cache_read, output| Counts {
        input,
        cache_write,
        cache_read,
        output,
    };
    let mut spend = Spend {
        context: [3, 1, 1, 0],
        largest: 120_000,
        ..Spend::default()
    };
    spend.helpers.insert(
        "00000000000000c1".to_owned(),
        HelperUse {
            label: "Explore".to_owned(),
            model: "claude-alpha".to_owned(),
            counts: kinds(3, 4, 5, 15),
            requests: 1,
        },
    );
    spend.started_by[Starter::User.index()] = Use {
        requests: 4,
        counts: kinds(7, 16, 295, 25),
    };
    spend.started_by[Starter::Task.index()] = Use {
        requests: 1,
        counts: kinds(3, 4, 5, 15),
    };
    spend.tools.insert(
        "Read".to_owned(),
        ToolUse {
            calls: 3,
            result_tokens: 12_000,
            large_results: 1,
        },
    );
    spend.repeat_reads = 1;
    spend
}
