//! A pass loop over a hand-built tree of about 2,000 transcripts that grow, appear and vanish,
//! checked against a collector that lists the whole tree each time.

use std::fs::{self, File};
use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use super::tests::{LATE, fresh, home};
use super::*;
use crate::claude::transcript::tree::ROUNDS;
use crate::tokens::ingest::tests::{append, big, collector, line, sum, text};
use crate::tokens::ingest::{Collector, scan};

const PROJECTS: usize = 10;
const SESSIONS: usize = 100;
const AGENTS: usize = 3;

/// Dates the last write to `path` `ago_ms` before the passes' time.
fn aged(path: &Path, ago_ms: u64) {
    File::open(path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(LATE - ago_ms))
        .unwrap();
}

/// Writes a transcript of one reply whose id is its own name, an hour old.
fn made(root: &Path, rel: &str, output: u64) -> PathBuf {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text(&[line(rel, output)])).unwrap();
    aged(&path, 3_600_000);
    path
}

/// The session a main transcript of project `p` and number `n` is.
fn session(p: usize, n: usize) -> String {
    format!("s{p}x{n:03}")
}

/// Ten projects of a hundred sessions, and three agent files for every third session: 2,020
/// transcripts, none written lately.
fn build(root: &Path) {
    for p in 0..PROJECTS {
        for n in 0..SESSIONS {
            let s = session(p, n);
            made(root, &format!("p{p}/{s}.jsonl"), 1);
            if n % 3 == 0 {
                for a in 0..AGENTS {
                    made(root, &format!("p{p}/{s}/subagents/agent-a{a}.jsonl"), 1);
                }
            }
        }
    }
}

/// Everything the two collectors must agree on.
fn same(a: &Collector, b: &Collector) {
    assert_eq!(a.history().sessions.len(), b.history().sessions.len());
    for id in b.history().sessions.keys() {
        assert_eq!(sum(a, id).counts, sum(b, id).counts, "{id}");
    }
    assert_eq!(a.ledger().cursors(), b.ledger().cursors());
    assert_eq!(a.history().backfill_done, b.history().backfill_done);
}

#[test]
fn passes_over_a_tree_that_changes_end_with_what_a_whole_listing_holds() {
    let h = home("pass-fixture");
    let root = h.paths.projects_dir();
    build(&root);
    assert_eq!(
        scan(&root).len(),
        PROJECTS * SESSIONS + PROJECTS * 34 * AGENTS
    );
    let mut c = fresh();
    let mut whole = collector();
    h.run(&mut c, &big(), LATE).unwrap();
    whole.cycle(&scan(&root), &big(), LATE, &|| 0);
    same(&c, &whole);
    for _ in 0..ROUNDS {
        h.run(&mut c, &big(), LATE).unwrap();
    }
    same(&c, &whole);

    // Grow a cold main file and a cold agent file.
    let main = root.join(format!("p0/{}.jsonl", session(0, 5)));
    append(&main, &text(&[line("grown-main", 40)]));
    aged(&main, 1_000);
    let agent = root.join(format!("p6/{}/subagents/agent-a2.jsonl", session(6, 6)));
    append(&agent, &text(&[line("grown-agent", 50)]));
    aged(&agent, 1_000);
    // Appear: an agent file in a cold session, a new session with an agent, a new project.
    made(
        &root,
        &format!("p1/{}/subagents/agent-new.jsonl", session(1, 0)),
        7,
    );
    made(&root, "p2/snew.jsonl", 8);
    made(&root, "p2/snew/subagents/agent-n.jsonl", 9);
    made(&root, "pnew/snew2.jsonl", 10);
    // Vanish: a main file, an agent file, and a session with its folder.
    fs::remove_file(root.join(format!("p3/{}.jsonl", session(3, 1)))).unwrap();
    fs::remove_file(root.join(format!("p4/{}/subagents/agent-a1.jsonl", session(4, 0)))).unwrap();
    fs::remove_file(root.join(format!("p5/{}.jsonl", session(5, 3)))).unwrap();
    fs::remove_dir_all(root.join(format!("p5/{}", session(5, 3)))).unwrap();

    // The pass at which each session's total was first what it must be.
    let wanted = [
        (session(1, 0), 4 + 7, "an agent file made in a cold session"),
        ("snew".to_owned(), 8 + 9, "a new session"),
        ("snew2".to_owned(), 10, "a new project"),
        (session(0, 5), 1 + 40, "a cold main file that grew"),
        (session(6, 6), 4 + 50, "a cold agent file that grew"),
    ];
    let mut first = [None; 5];
    for k in 1..=ROUNDS {
        h.run(&mut c, &big(), LATE).unwrap();
        for (seen, (id, total, _)) in first.iter_mut().zip(&wanted) {
            if sum(&c, id).counts.output == *total {
                seen.get_or_insert(k);
            }
        }
    }
    let first = first.map(|k| k.expect("found within a round of looks"));
    // What appears is found by the first look; what only grows, within a round.
    assert_eq!(first[..3], [1, 1, 1]);
    assert!(first[3..].iter().all(|k| (1..=ROUNDS).contains(k)));
    for _ in 0..2 {
        h.run(&mut c, &big(), LATE).unwrap();
    }
    whole.cycle(&scan(&root), &big(), LATE, &|| 0);
    same(&c, &whole);
    assert_eq!(c.ledger().cursors().len(), scan(&root).len());
    assert_eq!(scan(&root).len(), 2020 + 4 - 6);
}
