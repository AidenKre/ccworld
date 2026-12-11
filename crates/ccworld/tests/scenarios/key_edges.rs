//! Edge cases for the pieces behind the map keys, driven through their public API: `nearest`
//! with odd coordinates, the attention queue with ties and extremes, and the rename editor
//! with Unicode at its limit. It must not know how the app or the world is built.

use ccworld::model::types::{Activity, BlockReason, FleetView, Session};
use ccworld::ui::rename::{RenameOutcome, RenameState};
use ccworld::ui::select::{Dir, Selection, attention_queue, nearest};
use ccworld_term::Key;

const DIRS: [Dir; 4] = [Dir::Left, Dir::Down, Dir::Up, Dir::Right];

/// R40: two ships on the very same spot still reach each other, with the keys along their row,
/// so neither strands the selection; there is no other row for the other two keys.
#[test]
fn ships_on_one_spot_reach_each_other_in_every_direction() {
    let pts = [(40, 12), (40, 12)];
    for dir in DIRS {
        let along = matches!(dir, Dir::Left | Dir::Right);
        assert_eq!(nearest(0, dir, &pts), along.then_some(1), "{dir:?} from 0");
        assert_eq!(nearest(1, dir, &pts), along.then_some(0), "{dir:?} from 1");
    }
}

/// R40: coordinates at the ends of `i32` neither overflow nor flip a direction.
#[test]
fn extreme_coordinates_keep_their_directions() {
    let pts = [
        (0, 0),
        (i32::MAX, 0),
        (i32::MIN, 0),
        (0, i32::MAX),
        (0, i32::MIN),
    ];
    assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
    assert_eq!(nearest(0, Dir::Left, &pts), Some(2));
    assert_eq!(nearest(0, Dir::Down, &pts), Some(3));
    assert_eq!(nearest(0, Dir::Up, &pts), Some(4));
    // From the far right, nothing lies further right: the wrap goes to the far left of the row.
    assert_eq!(nearest(1, Dir::Right, &pts), Some(2));
    assert_eq!(nearest(2, Dir::Left, &pts), Some(1));
}

/// R40: a ship one pixel to the side is ahead, not on the selected ship's line.
#[test]
fn one_pixel_along_counts_as_ahead() {
    let pts = [(10, 10), (11, 10), (0, 10)];
    assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
    assert_eq!(nearest(1, Dir::Left, &pts), Some(0));
    let pts = [(10, 10), (10, 9), (10, 30)];
    assert_eq!(nearest(0, Dir::Up, &pts), Some(1));
    assert_eq!(nearest(1, Dir::Down, &pts), Some(0));
}

/// R40: the four keys reach every ship from every ship of a ragged layout.
#[test]
fn the_four_keys_reach_every_ship_of_a_ragged_layout() {
    let pts = [(3, 50), (90, 7), (91, 8), (40, 40), (3, 51), (-20, 100)];
    for from in 0..pts.len() {
        let mut seen = vec![from];
        let mut at = 0;
        while let Some(&here) = seen.get(at) {
            for to in DIRS.iter().filter_map(|&dir| nearest(here, dir, &pts)) {
                if !seen.contains(&to) {
                    seen.push(to);
                }
            }
            at += 1;
        }
        seen.sort_unstable();
        assert_eq!(seen, [0, 1, 2, 3, 4, 5], "from {from}");
    }
}

fn ship(id: &str, activity: Activity) -> Session {
    Session {
        id: id.to_string(),
        pid: 7,
        cwd: "/w".into(),
        name: id.to_string(),
        activity,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
    }
}

fn view(ships: Vec<Session>) -> FleetView {
    FleetView {
        ships,
        ..FleetView::default()
    }
}

fn blocked(since_ms: u64) -> Activity {
    Activity::Blocked {
        reason: BlockReason::Question,
        since_ms,
    }
}

fn error(since_ms: u64) -> Activity {
    Activity::Error {
        message: "overloaded".into(),
        since_ms,
    }
}

/// The ids `Tab` (or `Shift-Tab`) lands on over `presses`, from `start`.
fn tabs(v: &FleetView, start: &str, forward: bool, presses: usize) -> Vec<String> {
    let mut s = Selection::default();
    s.ensure(&view(vec![ship(start, Activity::Working)]));
    (0..presses)
        .map(|_| {
            s.step_queue(forward, v);
            s.get().unwrap_or_default().to_string()
        })
        .collect()
}

/// R41: Blocked before Error before Done whatever their ages, each oldest first, at the ends
/// of the clock; Working, Anchored and Limited are never visited.
#[test]
fn the_queue_orders_by_state_before_age_even_at_the_ends_of_the_clock() {
    let v = view(vec![
        ship("done-old", Activity::Done { since_ms: 0 }),
        ship("work", Activity::Working),
        ship("err-new", error(u64::MAX)),
        ship("blk-new", blocked(u64::MAX)),
        ship("anch", Activity::Anchored { since_ms: 0 }),
        ship("err-old", error(0)),
        ship(
            "lim",
            Activity::Limited {
                resets_at_s: 0,
                since_ms: 0,
            },
        ),
        ship("blk-old", blocked(1)),
        ship("done-new", Activity::Done { since_ms: u64::MAX }),
    ]);
    let want = [
        "blk-old", "blk-new", "err-old", "err-new", "done-old", "done-new", "blk-old",
    ];
    assert_eq!(tabs(&v, "work", true, 7), want);
    let back = [
        "done-new", "done-old", "err-new", "err-old", "blk-new", "blk-old", "done-new",
    ];
    assert_eq!(tabs(&v, "work", false, 7), back);
}

/// R41: ships waiting since the same millisecond are each visited once per round, both ways.
#[test]
fn ships_waiting_since_the_same_moment_are_each_visited_once_per_round() {
    let v = view(vec![
        ship("c", blocked(500)),
        ship("a", blocked(500)),
        ship("b", blocked(500)),
    ]);
    for forward in [true, false] {
        let round = tabs(&v, "outside", forward, 6);
        let mut first: Vec<_> = round[..3].to_vec();
        assert_eq!(round[3..], first[..], "the second round repeats the first");
        first.sort();
        assert_eq!(first, ["a", "b", "c"], "forward {forward}");
    }
    let fwd = tabs(&v, "outside", true, 3);
    let mut back = tabs(&v, "outside", false, 3);
    back.reverse();
    assert_eq!(fwd, back, "Shift-Tab walks the same order backwards");
}

/// R41: a queue of one keeps its ship on both keys, and an empty queue moves nothing.
#[test]
fn a_queue_of_one_holds_and_an_empty_queue_moves_nothing() {
    let v = view(vec![
        ship("w", Activity::Working),
        ship("only", Activity::Done { since_ms: 9 }),
    ]);
    assert_eq!(tabs(&v, "w", true, 3), ["only"; 3]);
    assert_eq!(tabs(&v, "w", false, 3), ["only"; 3]);
    let quiet = view(vec![ship("w", Activity::Working)]);
    assert_eq!(attention_queue(&quiet), Vec::<usize>::new());
    assert_eq!(tabs(&quiet, "w", true, 2), ["w"; 2]);
    assert_eq!(tabs(&quiet, "w", false, 2), ["w"; 2]);
}

/// The editor after typing `text` over an empty name.
fn typed(text: &str) -> RenameState {
    let mut r = RenameState::new("s", "");
    for c in text.chars() {
        assert_eq!(r.key(Key::Char(c)), RenameOutcome::Editing);
    }
    r
}

fn saved(text: &str) -> Option<String> {
    match typed(text).key(Key::Enter) {
        RenameOutcome::Save { id, name } => {
            assert_eq!(id, "s");
            name
        }
        other => panic!("{other:?}"),
    }
}

/// R43: a name of only invisible or blank characters is empty, so Enter clears the rename.
#[test]
fn a_name_of_only_blank_or_invisible_characters_clears_the_rename() {
    for text in [
        "\u{200b}\u{200d}",
        "\u{202e}",
        " \u{3000} ",
        "\u{feff}",
        "\u{301}\u{301}",
    ] {
        assert_eq!(saved(text), None, "{text:?}");
    }
}

/// R43: the 24-cell limit counts cells, not bytes or characters, and bidi controls typed into a
/// name are dropped from what is saved.
#[test]
fn the_limit_counts_characters_and_controls_are_not_saved() {
    let wide = "港".repeat(30);
    assert_eq!(saved(&wide), Some("港".repeat(12)));
    let emoji = "🚢".repeat(30);
    assert_eq!(saved(&emoji).map(|n| n.chars().count()), Some(24));
    assert_eq!(saved("a\u{202e}b\u{1b}c"), Some("abc".to_string()));
}

/// R43: Ctrl-C after typing cancels at once, whatever the buffer holds.
#[test]
fn ctrl_c_cancels_however_much_was_typed() {
    for text in ["", "x", &"y".repeat(40), "港の船"] {
        let mut r = typed(text);
        assert_eq!(r.key(Key::CtrlC), RenameOutcome::Cancel, "{text:?}");
    }
}
