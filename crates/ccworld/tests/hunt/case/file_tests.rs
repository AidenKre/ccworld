//! Tests of the steps that reshape the files around a session: each lands on the disk as the
//! step says, and the oracle's verdict for it (nothing, modelled or lost) agrees with the screen.

use std::fs;

use ccworld::events::{MAX_LINE, ROTATE_AT};

use super::*;
use crate::steps::{EvShape, Line, Stray};

fn started() -> Case {
    let mut case = Case::new();
    case.tick(start()).unwrap();
    case.apply(&Step::Start { slot: 0, name: 0 }).unwrap();
    case
}

fn event_file(case: &Case, slot: u8) -> PathBuf {
    case.paths
        .events_dir()
        .join(format!("{}.jsonl", payload::sid(slot)))
}

#[test]
fn strays_the_app_must_skip_never_show_and_the_valid_ones_do() {
    // Up to four strays share a world. The twin has one to itself, because the oracle gives up on
    // it and would judge nothing else there; the mismatch goes fourth, where the pid it claims is
    // no other stray's.
    let mut shared = Stray::ALL.to_vec();
    shared.retain(|s| !matches!(s, Stray::Twin | Stray::Mismatch));
    shared.insert(3, Stray::Mismatch);
    for shapes in shared.chunks(4).chain([&[Stray::Twin][..]]) {
        let mut case = started();
        for (n, &shape) in (0..).zip(shapes) {
            case.apply(&Step::Stray { n, shape }).unwrap();
        }
        case.apply(&Step::Wait(12_000)).unwrap();
        for (n, &shape) in shapes.iter().enumerate() {
            let shown = case.term.screen.find(&format!("stray{n}")).is_some();
            match shape {
                Stray::Exact | Stray::Link | Stray::Early10 => assert!(shown, "{shape:?}"),
                // Whether it takes a ship is for the oracle to leave open.
                Stray::Twin => {}
                _ => assert!(!shown, "{shape:?}"),
            }
        }
    }
}

#[test]
fn every_stray_leaves_what_it_says_on_the_disk() {
    let mut case = Case::new();
    let at = |case: &Case, n| {
        let pid = payload::stray_pid(n);
        case.paths.sessions_dir().join(format!("{pid}.json"))
    };
    let size = |case: &Case, n| fs::metadata(at(case, n)).unwrap().len();
    case.apply(&Step::Stray {
        n: 0,
        shape: Stray::Exact,
    })
    .unwrap();
    assert_eq!(size(&case, 0), 65_536);
    case.apply(&Step::Stray {
        n: 0,
        shape: Stray::Oversize,
    })
    .unwrap();
    assert_eq!(size(&case, 0), 65_537);
    case.apply(&Step::Stray {
        n: 0,
        shape: Stray::Dir,
    })
    .unwrap();
    assert!(at(&case, 0).is_dir());
    case.apply(&Step::Stray {
        n: 0,
        shape: Stray::Link,
    })
    .unwrap();
    assert!(fs::symlink_metadata(at(&case, 0)).unwrap().is_symlink());
    case.apply(&Step::Stray {
        n: 1,
        shape: Stray::Key,
    })
    .unwrap();
    assert!(!at(&case, 1).exists());
    assert!(case.paths.sessions_dir().join("901.abcd.key").exists());
    case.apply(&Step::Stray {
        n: 2,
        shape: Stray::Mismatch,
    })
    .unwrap();
    assert!(
        fs::read_to_string(at(&case, 2))
            .unwrap()
            .contains("\"pid\":903")
    );
    case.apply(&Step::Stray {
        n: 2,
        shape: Stray::Twin,
    })
    .unwrap();
    assert!(
        fs::read_to_string(at(&case, 2))
            .unwrap()
            .contains(&payload::sid(2))
    );
    case.apply(&Step::Stray {
        n: 3,
        shape: Stray::BadId,
    })
    .unwrap();
    assert!(fs::read_to_string(at(&case, 3)).unwrap().contains("../x"));
}

#[test]
fn rotation_grows_the_file_past_the_limit_and_the_next_event_starts_a_new_one() {
    let mut case = started();
    case.apply(&Step::Events {
        slot: 0,
        shape: EvShape::Rotate,
    })
    .unwrap();
    assert_eq!(
        fs::metadata(event_file(&case, 0)).unwrap().len(),
        ROTATE_AT + 1
    );
    let hook = Step::Hook {
        slot: 0,
        ev: Ev::Prompt,
    };
    case.apply(&hook).unwrap();
    assert!(fs::metadata(event_file(&case, 0)).unwrap().len() < 4_096);
    let rotated = case
        .paths
        .events_dir()
        .join(format!("{}.jsonl.1", payload::sid(0)));
    assert_eq!(fs::metadata(rotated).unwrap().len(), ROTATE_AT + 1);
}

#[test]
fn deleting_lines_and_bytes_change_the_event_file_as_said() {
    let mut case = started();
    let before = fs::metadata(event_file(&case, 0)).unwrap().len();
    case.apply(&Step::Events {
        slot: 0,
        shape: EvShape::Line(4_096),
    })
    .unwrap();
    let after = fs::metadata(event_file(&case, 0)).unwrap().len();
    assert_eq!(after - before, u64::try_from(MAX_LINE).unwrap());
    case.apply(&Step::Events {
        slot: 0,
        shape: EvShape::Bytes(b"xy".to_vec()),
    })
    .unwrap();
    assert_eq!(fs::metadata(event_file(&case, 0)).unwrap().len(), after + 3);
    case.apply(&Step::Events {
        slot: 0,
        shape: EvShape::Delete,
    })
    .unwrap();
    assert!(!event_file(&case, 0).exists());
}

#[test]
fn a_whole_line_ends_a_torn_one_so_the_next_event_is_not_lost() {
    for len in [0, 4_095, 4_096, 4_097] {
        let steps = [
            Step::Start { slot: 0, name: 0 },
            Step::Wait(6_000),
            Step::Hook {
                slot: 0,
                ev: Ev::Prompt,
            },
            Step::Tear { slot: 0 },
            Step::Events {
                slot: 0,
                shape: EvShape::Line(len),
            },
            Step::Hook {
                slot: 0,
                ev: Ev::Permission,
            },
            Step::Wait(3_000),
        ];
        assert_eq!(run_case(&steps), None, "{len}");
    }
}

#[test]
fn aging_sets_the_modification_time_of_the_events_and_the_snapshot() {
    let mut case = started();
    let text = payload::snapshot(0, 0);
    case.apply(&Step::Snapshot {
        slot: 0,
        text: text.clone(),
    })
    .unwrap();
    let snap = case
        .paths
        .statusline_dir()
        .join(format!("{}.json", payload::sid(0)));
    assert_eq!(fs::read_to_string(&snap).unwrap(), text);
    let at = case.now;
    case.apply(&Step::Age {
        slot: 0,
        secs: 604_800,
    })
    .unwrap();
    let mtime = |p: &Path| {
        let t = fs::metadata(p).unwrap().modified().unwrap();
        t.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()
    };
    let want = u128::from(at - 604_800_000);
    assert_eq!(mtime(&snap), want);
    assert_eq!(mtime(&event_file(&case, 0)), want);
}

#[test]
fn an_aged_live_session_is_lost_to_the_oracle_and_an_absent_one_is_not() {
    let mut case = started();
    case.apply(&Step::Age { slot: 0, secs: 700 }).unwrap();
    assert!(case.oracle.lost_because().is_some());
    let mut empty = Case::new();
    empty.apply(&Step::Age { slot: 1, secs: 700 }).unwrap();
    assert_eq!(empty.oracle.lost_because(), None);
}

#[test]
fn hostile_payloads_of_every_shape_leave_a_working_session_working() {
    let mut steps = vec![
        Step::Start { slot: 0, name: 0 },
        Step::Wait(6_000),
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
    ];
    for seed in 0..payload::HOSTILE_SHAPES * 2 {
        steps.push(Step::Hook {
            slot: 0,
            ev: Ev::Hostile(seed),
        });
        steps.push(Step::Wait(400));
    }
    steps.push(Step::Wait(4_000));
    assert_eq!(run_case(&steps), None);
}

#[test]
fn three_hundred_events_for_sessions_never_seen_keep_the_caches_bounded() {
    let mut steps = vec![Step::Start { slot: 0, name: 0 }];
    for i in 0..300 {
        let seed = payload::FRESH + payload::HOSTILE_SHAPES * i;
        steps.push(Step::Hook {
            slot: 0,
            ev: Ev::Hostile(seed),
        });
    }
    steps.push(Step::Wait(12_000));
    assert_eq!(run_case(&steps), None);
}

#[test]
fn snapshots_transcript_models_and_zones_of_every_kind_are_survived() {
    let mut steps = vec![
        Step::Start { slot: 0, name: 0 },
        Step::Wait(6_000),
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
    ];
    for seed in 0..24 {
        steps.push(Step::Snapshot {
            slot: 0,
            text: payload::snapshot(0, seed),
        });
        steps.push(Step::Wait(1_000));
    }
    for m in 0..3 {
        steps.push(Step::Transcript {
            slot: 0,
            line: Line::Model(m),
        });
    }
    for z in 0..8 {
        steps.push(Step::Zone(z));
        steps.push(Step::Wait(1_000));
    }
    steps.push(Step::Wait(4_000));
    assert_eq!(run_case(&steps), None);
}

#[test]
fn the_date_script_follows_the_zone_step_and_the_clock() {
    let mut case = Case::new();
    assert_eq!(case.zone.get(), 0);
    case.apply(&Step::Zone(3)).unwrap();
    assert_eq!(case.zone.get(), 3);
    case.apply(&Step::Wait(1_000)).unwrap();
    assert_eq!(case.clock.get(), case.now);
}
