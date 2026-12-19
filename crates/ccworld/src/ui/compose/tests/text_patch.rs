//! Tests that a frame whose text plan differs from the last one's only in the words of some ship
//! labels writes only those labels, and leaves the grid, the text and the frame exactly as a
//! frame that writes all of the text does.

use super::text_kept::Moment;
use super::*;

/// What showing `base` twice and then `then` left in a composer that keeps its text plan, and in
/// one that forgot the plan before `then`, which writes all of the text.
struct Both {
    kept: Composer,
    fresh: Composer,
    frames: (Frame, Frame),
}

fn run(base: &Moment, then: &Moment) -> Both {
    let mut both = Vec::new();
    for forget in [false, true] {
        let mut c = warmed(&base.view);
        base.show(&mut c, T0);
        base.show(&mut c, T0 + 200);
        if forget {
            c.text_kept = TextKept::default();
        }
        let frame = then.show(&mut c, T0 + 400);
        both.push((c, frame));
    }
    let (fresh, fresh_frame) = both.remove(1);
    let (kept, kept_frame) = both.remove(0);
    Both {
        kept,
        fresh,
        frames: (kept_frame, fresh_frame),
    }
}

/// Checks that the composer that patched or kept its plan drew what the one that wrote all of
/// the text did, in every cell the grid holds, and returns whether it patched.
fn same_as_written_in_full(base: &Moment, then: &Moment) -> bool {
    let b = run(base, then);
    assert_eq!(b.kept.text_grid, b.fresh.text_grid);
    assert_eq!(b.kept.snowing.text(), b.fresh.snowing.text());
    assert!(b.frames.0 == b.frames.1, "the frame is the same");
    assert!(
        !b.fresh.text_kept.patched(),
        "the composer that forgot wrote all"
    );
    b.kept.text_kept.patched()
}

/// A moment whose top bar says the same at every second: no window of usage to count down.
fn steady() -> Moment {
    let mut m = Moment::new();
    m.view.usage = None;
    m
}

fn working(rates: &[u32]) -> Moment {
    let mut m = steady();
    m.view.ships = rates
        .iter()
        .enumerate()
        .map(|(i, &rate)| {
            let mut s = session(&format!("w{i}"), &format!("wk{i}"), Activity::Working);
            s.tokens_per_min = rate;
            s
        })
        .collect();
    m.view.total = m.view.ships.len();
    m
}

#[test]
fn a_label_that_ages_is_written_alone() {
    let base = steady();
    let mut then = base.clone();
    then.now_ms += 1000;
    assert!(same_as_written_in_full(&base, &then));
}

#[test]
fn a_rate_that_changes_in_one_label_is_written_alone() {
    let base = working(&[20_000, 1_000, 3_000]);
    let mut then = base.clone();
    then.view.ships[1].tokens_per_min = 1_100;
    assert!(same_as_written_in_full(&base, &then));
}

/// Nine ships with names of `len` chars, whose rates are all alike.
fn fleet(len: usize) -> Moment {
    let mut m = working(&[20_000; 9]);
    for (i, s) in m.view.ships.iter_mut().enumerate() {
        s.name = format!("{i:0>len$}");
    }
    m
}

#[test]
fn a_rate_that_moves_the_top_bar_is_written_with_it() {
    let base = working(&[1_000, 1_000]);
    let mut then = base.clone();
    then.view.ships[0].tokens_per_min = 1_100;
    let b = run(&base, &then);
    assert!(b.kept.text_kept.patched());
    assert_ne!(row0(&b.kept), row0(&run(&base, &base).kept));
    assert!(same_as_written_in_full(&base, &then));
}

/// The text of the top row of the composer's grid.
fn row0(c: &Composer) -> String {
    c.snowing
        .text()
        .iter()
        .filter(|t| t.row == 0)
        .map(|t| t.ch)
        .collect()
}

#[test]
fn a_countdown_and_an_age_that_pass_together_are_written_alone() {
    let base = Moment::new();
    let mut then = base.clone();
    then.now_ms += 1000;
    let b = run(&base, &then);
    assert!(b.kept.text_kept.patched());
    assert_ne!(row0(&b.kept), row0(&run(&base, &base).kept));
    assert!(same_as_written_in_full(&base, &then));
}

#[test]
fn a_notice_alone_is_written_alone() {
    let base = steady();
    let mut then = base.clone();
    then.notices = vec!["saved".to_string()];
    assert!(same_as_written_in_full(&base, &then));
}

#[test]
fn a_label_with_a_neighbour_in_reach_is_written_with_the_rest() {
    let base = fleet(12);
    let mut then = base.clone();
    then.view.ships[0].tokens_per_min = 1_100;
    assert!(!same_as_written_in_full(&base, &then));
    let mut apart = base.clone();
    apart.view.ships[1].tokens_per_min = 1_100;
    assert!(same_as_written_in_full(&base, &apart));
}

#[test]
fn a_label_that_does_not_reach_its_neighbour_is_written_alone() {
    let base = fleet(4);
    for i in 0..9 {
        let mut then = base.clone();
        then.view.ships[i].tokens_per_min = 1_100;
        assert!(same_as_written_in_full(&base, &then), "ship {i}");
    }
}

/// Checks that `change`, made together with the passing of a second that changes a label, is
/// written in full and that the result is what a composer that writes all of it draws.
fn assert_written_in_full(what: &str, change: impl Fn(&mut Moment)) {
    let base = steady();
    let mut then = base.clone();
    then.now_ms += 1000;
    change(&mut then);
    assert!(!same_as_written_in_full(&base, &then), "{what}");
}

#[test]
fn a_label_is_written_in_full_with_a_part_that_is_not_the_bar() {
    assert_written_in_full("selection", |m| m.selected = Some("s2"));
    assert_written_in_full("answer", |m| {
        m.answer = Some("the lock file is stale".to_string());
    });
    assert_written_in_full("panel", |m| m.light = true);
    assert_written_in_full("size", |m| m.size = (150, 44));
    assert_written_in_full("keeper", |m| {
        if let Some(k) = m.view.keeper.as_mut() {
            k.activity = Activity::Done {
                since_ms: NOW_MS - 3000,
            };
        }
    });
}

#[test]
fn a_label_that_gets_shorter_leaves_none_of_its_old_cells() {
    let mut base = steady();
    base.view.ships[0].activity = blocked(59);
    let mut then = base.clone();
    then.now_ms += 1000;
    let b = run(&base, &then);
    assert!(b.kept.text_kept.patched());
    assert!(same_as_written_in_full(&base, &then));
}
