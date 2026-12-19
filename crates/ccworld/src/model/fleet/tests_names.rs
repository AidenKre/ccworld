//! The kept display names of a fleet are always the names worked out afresh, whatever changed
//! since they were last worked out.

use std::path::PathBuf;

use super::tests::{START, ev, file, fleet, snap};
use super::*;

/// A repeatable stream of numbers.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(n).unwrap()).unwrap()
    }
}

/// The kept names equal the ones worked out afresh, and the view and `name_of` show them.
fn assert_kept(f: &Fleet, step: usize) {
    assert_eq!(f.names, f.compute_names(), "step {step}");
    let view = f.view(START);
    for ship in &view.ships {
        assert_eq!(f.names.get(&ship.id), Some(&ship.name), "step {step}");
        assert_eq!(
            f.name_of(&ship.id).as_ref(),
            Some(&ship.name),
            "step {step}"
        );
    }
}

#[test]
fn kept_names_follow_files_branches_renames_keeper_and_restarts() {
    let cwds = ["/a/proj", "/b/proj", "/a/other", "/c/x\ty"];
    let branches = [None, Some("main"), Some("dev")];
    let mut named = 0;
    for seed in [3, 77, 12345] {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15 ^ seed);
        let mut f = fleet();
        let mut files: Vec<SessionFile> = Vec::new();
        let mut keeper = None;
        for step in 0..400 {
            let op = dice.below(8);
            if op == 0 {
                let custom = [None, Some("mine".to_owned()), Some("other".to_owned())];
                f.set_custom(
                    &format!("s{}", dice.below(8)),
                    custom[dice.below(3)].clone(),
                );
            } else {
                let mut events = Vec::new();
                if op == 1 {
                    files.clear();
                    for i in 0..8_u32 {
                        let pid = 10 + i % 5;
                        if dice.below(2) == 0 || files.iter().any(|x| x.pid == pid) {
                            continue;
                        }
                        let mut x = file(&format!("s{i}"), pid, true, START + 1000 * u64::from(i));
                        x.cwd = PathBuf::from(cwds[dice.below(cwds.len())]);
                        x.name = [None, Some("claude name".to_owned())][dice.below(2)].clone();
                        x.name_source = x.name.as_ref().map(|_| "user".to_owned());
                        files.push(x);
                    }
                }
                for x in files.iter().filter(|_| dice.below(4) == 0) {
                    events.push(EventLine {
                        source: Some("clear".to_owned()),
                        ..ev(&x.session_id, START, "SessionStart")
                    });
                }
                if op == 2 {
                    keeper =
                        (dice.below(2) == 0).then(|| 10 + u32::try_from(dice.below(5)).unwrap());
                }
                let mut s = snap(START + 5000 * step as u64, &files, events);
                if op >= 3 {
                    for x in &files {
                        if dice.below(3) == 0 {
                            let branch = branches[dice.below(3)].map(str::to_owned);
                            let facts = TranscriptFacts {
                                branch,
                                ..TranscriptFacts::default()
                            };
                            s.transcripts.insert(x.session_id.clone(), facts);
                        }
                    }
                }
                s.keeper = keeper;
                f.update(&s);
            }
            named += f.names.len();
            assert_kept(&f, step);
        }
    }
    assert!(named > 1000, "the walk has sessions to name: {named}");
}

#[test]
fn a_branch_a_rename_and_the_keeper_each_change_the_kept_names() {
    let mut f = fleet();
    let (a, b) = (file("a", 1, true, START), file("b", 2, true, START + 1));
    let mut s = snap(START, &[a.clone(), b.clone()], Vec::new());
    f.update(&s);
    assert_eq!(f.name_of("a").as_deref(), Some("a"));
    f.set_custom("a", Some("mine".to_owned()));
    assert_eq!(f.name_of("a").as_deref(), Some("mine"));
    s.keeper = Some(2);
    f.update(&s);
    assert_eq!(f.name_of("b"), None);
    s.keeper = None;
    s.transcripts.insert(
        "b".to_owned(),
        TranscriptFacts {
            branch: Some("dev".to_owned()),
            ..TranscriptFacts::default()
        },
    );
    f.update(&s);
    assert_eq!(f.names, f.compute_names());
    assert!(f.name_of("b").is_some());
}
