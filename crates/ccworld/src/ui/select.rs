//! Selection: which ship is picked and how keys move the pick.
//!
//! Must not know: files, terminal bytes.

use crate::model::types::FleetView;

mod grid;
mod lighthouse;

pub use grid::nearest;
use lighthouse::stops;

/// A direction of travel on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Towards smaller x.
    Left,
    /// Towards larger y (screen y grows downward).
    Down,
    /// Towards smaller y.
    Up,
    /// Towards larger x.
    Right,
}

impl Dir {
    /// One step this way on the picture, as (x, y).
    fn unit(self) -> (i64, i64) {
        match self {
            Dir::Left => (-1, 0),
            Dir::Down => (0, 1),
            Dir::Up => (0, -1),
            Dir::Right => (1, 0),
        }
    }
}

/// Indices into `view.ships` of the ships needing attention, in visiting order: blocked, then
/// errored, then done, then cut off, each longest waiting first. Limited ships are not attention
/// cases.
pub fn attention_queue(view: &FleetView) -> Vec<usize> {
    stops(view).into_iter().flatten().collect()
}

/// What is selected: a ship, kept by session id so it survives reordering, or the lighthouse.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Session id of the selected ship.
    id: Option<String>,
    /// The lighthouse is selected instead; `id` keeps the ship to go back to.
    lamp: bool,
}

impl Selection {
    /// The selected session id; `None` while the lighthouse is selected.
    pub fn get(&self) -> Option<&str> {
        self.id.as_deref().filter(|_| !self.lamp)
    }

    /// Keeps the lighthouse, or the ship if it is still there; else picks the head of the
    /// attention queue, else the first ship, else nothing.
    pub fn ensure(&mut self, view: &FleetView) {
        if self.lamp {
            return;
        }
        if let Some(id) = &self.id
            && view.ships.iter().any(|s| &s.id == id)
        {
            return;
        }
        let pick = attention_queue(view)
            .first()
            .copied()
            .or(if view.ships.is_empty() { None } else { Some(0) });
        self.id = pick.map(|i| view.ships[i].id.clone());
    }

    /// Follows a session whose process took the new id `to` in place of `from`.
    pub fn follow(&mut self, from: &str, to: &str) {
        if self.id.as_deref() == Some(from) {
            self.id = Some(to.to_owned());
        }
    }

    /// Moves to the ship `dir` points at (`grid::nearest`), judged only from where the ships
    /// are drawn now, whatever was pressed before; `ships` holds (id, x, y) of each ship where
    /// it is drawn, in picture pixels. A selected ship that is not among them is `unberthed`,
    /// with the spot it is taken to stand on: the walk starts there. The lighthouse is no stop
    /// of the walk: a key on a selected one goes to the ship `dir` points at from `lamp`, and
    /// does nothing while the picture has no lamp.
    pub fn step_dir(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
        lamp: Option<(i32, i32)>,
    ) {
        self.step_grid(dir, ships, unberthed, lamp);
    }

    /// Moves along the attention queue, wrapping; from outside it, enters at the head (forward)
    /// or the tail (back). A keeper that needs attention is in the queue as the lighthouse.
    pub fn step_queue(&mut self, forward: bool, view: &FleetView) {
        let queue = stops(view);
        let Some(last) = queue.len().checked_sub(1) else {
            return;
        };
        let at = queue.iter().position(|&stop| match stop {
            None => self.lamp,
            Some(i) => Some(view.ships[i].id.as_str()) == self.get(),
        });
        let next = match (at, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(p), true) => (p + 1) % queue.len(),
            (Some(p), false) => p.checked_sub(1).unwrap_or(last),
        };
        if let Some(i) = queue[next] {
            self.pick(&view.ships[i].id);
        } else {
            self.lamp = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::types::{Activity, BlockReason, Session};

    fn ship(id: &str, activity: Activity) -> Session {
        Session {
            id: id.to_string(),
            pid: 1,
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
            sign_ms: None,
        }
    }

    fn blocked(since_ms: u64) -> Activity {
        Activity::Blocked {
            reason: BlockReason::Question,
            since_ms,
        }
    }

    fn view(ships: Vec<Session>) -> FleetView {
        FleetView {
            ships,
            ..FleetView::default()
        }
    }

    fn fixture() -> FleetView {
        view(vec![
            ship("w", Activity::Working),
            ship("d1", Activity::Done { since_ms: 5 }),
            ship(
                "e",
                Activity::Error {
                    message: "x".into(),
                    since_ms: 50,
                },
            ),
            ship("b2", blocked(20)),
            ship("a", Activity::Anchored { since_ms: 1 }),
            ship(
                "l",
                Activity::Limited {
                    resets_at_s: 9,
                    since_ms: 1,
                },
            ),
            ship("b1", blocked(10)),
            ship("d0", Activity::Done { since_ms: 2 }),
        ])
    }

    const GRID: [(i32, i32); 9] = [
        (0, 0),
        (10, 0),
        (20, 0),
        (0, 10),
        (10, 10),
        (20, 10),
        (0, 20),
        (10, 20),
        (20, 20),
    ];

    fn sel(id: &str) -> Selection {
        Selection {
            id: Some(id.to_string()),
            ..Selection::default()
        }
    }

    #[test]
    fn queue_orders_blocked_error_done_oldest_first() {
        assert_eq!(attention_queue(&fixture()), vec![6, 3, 2, 7, 1]);
        assert_eq!(attention_queue(&view(vec![])), Vec::<usize>::new());
    }

    #[test]
    fn an_ended_turn_is_queued_as_done_only_while_it_asks() {
        let ended = |since_ms, agents, seen| Activity::Background {
            since_ms,
            agents,
            tasks: 1,
            seen,
        };
        let v = view(vec![
            ship("agents", ended(1, 1, false)),
            ship("done", Activity::Done { since_ms: 3 }),
            ship("shell", ended(2, 0, false)),
            ship("seen", ended(1, 0, true)),
        ]);
        assert_eq!(attention_queue(&v), vec![2, 1]);
    }

    #[test]
    fn a_waiting_block_is_in_the_queue_with_the_other_blocks() {
        let waiting = Activity::Blocked {
            reason: BlockReason::Waiting,
            since_ms: 15,
        };
        let v = view(vec![ship("b", blocked(20)), ship("w", waiting)]);
        assert_eq!(attention_queue(&v), vec![1, 0]);
    }

    #[test]
    fn nearest_from_centre_in_each_direction() {
        assert_eq!(nearest(4, Dir::Right, &GRID), Some(5));
        assert_eq!(nearest(4, Dir::Left, &GRID), Some(3));
        assert_eq!(nearest(4, Dir::Up, &GRID), Some(1));
        assert_eq!(nearest(4, Dir::Down, &GRID), Some(7));
    }

    #[test]
    fn nearest_goes_round_from_an_edge_to_the_same_row_or_column() {
        assert_eq!(nearest(5, Dir::Right, &GRID), Some(3));
        assert_eq!(nearest(3, Dir::Left, &GRID), Some(5));
        assert_eq!(nearest(1, Dir::Up, &GRID), Some(7));
        assert_eq!(nearest(7, Dir::Down, &GRID), Some(1));
        // From a corner both outward keys come round, each to the far end of its own line.
        assert_eq!(nearest(6, Dir::Left, &GRID), Some(8));
        assert_eq!(nearest(6, Dir::Down, &GRID), Some(0));
        assert_eq!(nearest(2, Dir::Right, &GRID), Some(0));
        assert_eq!(nearest(2, Dir::Up, &GRID), Some(8));
    }

    #[test]
    fn nearest_takes_the_ship_straight_below_over_a_nearer_row_off_to_the_side() {
        // A working ship with one straight below it, and a ship of the row between them far
        // off to the side: the picture's nearest ship down, not the next row's.
        let pts = [(0, 0), (60, 30), (0, 56)];
        assert_eq!(nearest(0, Dir::Down, &pts), Some(2));
        assert_eq!(nearest(2, Dir::Up, &pts), Some(0));
    }

    #[test]
    fn nearest_does_not_stay_on_a_row_when_a_ship_lies_nearer_that_way() {
        let pts = [(0, 0), (200, 0), (40, 6)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(2));
    }

    #[test]
    fn nearest_measures_the_way_along_plus_the_way_across() {
        // Straight on at 67 beats 45 on and 28 across (73), though that one is nearer as the
        // crow flies; 45 on and 20 across (65) beats both.
        assert_eq!(
            nearest(0, Dir::Left, &[(0, 0), (-67, 0), (-45, 28)]),
            Some(1)
        );
        assert_eq!(
            nearest(0, Dir::Left, &[(0, 0), (-67, 0), (-45, 20)]),
            Some(2)
        );
    }

    #[test]
    fn nearest_goes_further_off_the_line_only_when_nothing_lies_within_45_degrees() {
        // With one other ship, however far across, coming round lands on it.
        assert_eq!(nearest(0, Dir::Up, &[(0, 0), (100, -10)]), Some(1));
        // A ship within 45 degrees wins however far it is.
        let pts = [(0, 0), (100, -10), (30, -400)];
        assert_eq!(nearest(0, Dir::Up, &pts), Some(2));
        // Exactly 45 degrees is within, so it beats a ship further off the line.
        assert_eq!(nearest(0, Dir::Up, &[(0, 0), (50, -50), (60, -5)]), Some(1));
        let pts = [(0, 0), (11, -10), (0, -40)];
        assert_eq!(nearest(0, Dir::Up, &pts), Some(2));
    }

    #[test]
    fn nearest_ties_go_to_the_ship_less_off_the_line_then_by_index() {
        // Both 20 along and across together; the one less across wins.
        assert_eq!(nearest(0, Dir::Down, &[(0, 0), (8, 12), (2, 18)]), Some(2));
        let pts = [(10, 0), (5, 5), (15, 5)];
        assert_eq!(nearest(0, Dir::Down, &pts), Some(1));
        assert_eq!(nearest(0, Dir::Down, &[(0, 0), (5, 5), (5, 5)]), Some(1));
        assert_eq!(nearest(0, Dir::Up, &[(0, 9), (5, 4), (5, 4)]), Some(2));
    }

    #[test]
    fn nearest_walks_ships_on_one_spot_in_index_order() {
        let pts = [(5, 5); 3];
        for (from, right, left) in [
            (0, Some(1), Some(2)),
            (1, Some(2), Some(0)),
            (2, Some(0), Some(1)),
        ] {
            assert_eq!(nearest(from, Dir::Right, &pts), right, "{from}");
            assert_eq!(nearest(from, Dir::Down, &pts), right, "{from}");
            assert_eq!(nearest(from, Dir::Left, &pts), left, "{from}");
            assert_eq!(nearest(from, Dir::Up, &pts), left, "{from}");
        }
    }

    #[test]
    fn same_column_is_not_right_but_right_still_comes_round_to_the_nearest() {
        let pts = [(5, 0), (5, 10)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        let pts = [(5, 0), (5, 10), (6, 90)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        let pts = [(5, 0), (5, 10), (50, 90)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(2));
    }

    #[test]
    fn nearest_walks_a_column_with_up_and_down_alone() {
        // One column: Left and Right come round onto the line itself, to the nearest ship.
        let pts = [(5, 0), (5, 10), (5, 20)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        assert_eq!(nearest(2, Dir::Left, &pts), Some(1));
        assert_eq!(nearest(1, Dir::Down, &pts), Some(2));
        assert_eq!(nearest(2, Dir::Down, &pts), Some(0));
        assert_eq!(nearest(1, Dir::Up, &pts), Some(0));
    }

    #[test]
    fn nearest_single_point_or_bad_index_is_none() {
        assert_eq!(nearest(0, Dir::Right, &[(0, 0)]), None);
        assert_eq!(nearest(3, Dir::Right, &[(0, 0)]), None);
    }

    #[test]
    fn a_key_the_other_way_need_not_lead_back() {
        // 1 lies down and left of 0, and 2 almost straight above 1.
        let pts = [(100, 0), (50, 25), (45, -30)];
        assert_eq!(nearest(0, Dir::Down, &pts), Some(1));
        assert_eq!(nearest(1, Dir::Up, &pts), Some(2));
    }

    #[test]
    fn follow_moves_only_the_selection_that_was_on_the_old_id() {
        let mut s = sel("w");
        s.follow("x", "y");
        assert_eq!(s.get(), Some("w"));
        s.follow("w", "y");
        assert_eq!(s.get(), Some("y"));
    }

    #[test]
    fn ensure_keeps_a_present_id() {
        let mut s = sel("w");
        s.ensure(&fixture());
        assert_eq!(s.get(), Some("w"));
    }

    #[test]
    fn ensure_moves_to_queue_head_when_id_vanished() {
        let mut s = sel("gone");
        s.ensure(&fixture());
        assert_eq!(s.get(), Some("b1"));
        let mut s = Selection::default();
        s.ensure(&fixture());
        assert_eq!(s.get(), Some("b1"));
    }

    #[test]
    fn ensure_falls_back_to_first_then_clears() {
        let v = view(vec![
            ship("w", Activity::Working),
            ship("a", Activity::Anchored { since_ms: 1 }),
        ]);
        let mut s = Selection::default();
        s.ensure(&v);
        assert_eq!(s.get(), Some("w"));
        s.ensure(&view(vec![]));
        assert_eq!(s.get(), None);
    }

    #[test]
    fn step_queue_cycles_and_wraps() {
        let v = fixture();
        let mut s = sel("b1");
        let mut seen = vec![];
        for _ in 0..5 {
            s.step_queue(true, &v);
            seen.push(s.get().unwrap_or("").to_string());
        }
        assert_eq!(seen, ["b2", "e", "d0", "d1", "b1"]);
        s.step_queue(false, &v);
        assert_eq!(s.get(), Some("d1"));
    }

    #[test]
    fn step_queue_enters_at_head_or_tail_from_outside() {
        let v = fixture();
        let mut s = sel("w");
        s.step_queue(true, &v);
        assert_eq!(s.get(), Some("b1"));
        let mut s = sel("w");
        s.step_queue(false, &v);
        assert_eq!(s.get(), Some("d1"));
    }

    #[test]
    fn step_queue_comes_to_a_cut_off_ship_after_every_other_that_needs_the_person() {
        let mut v = fixture();
        v.ships
            .insert(0, ship("c", Activity::CutOff { since_ms: 1 }));
        let order = attention_queue(&v);
        let ids: Vec<&str> = order.iter().map(|&i| v.ships[i].id.as_str()).collect();
        assert_eq!(ids, ["b1", "b2", "e", "d0", "d1", "c"]);
    }

    #[test]
    fn step_queue_with_an_empty_queue_changes_nothing() {
        let v = view(vec![ship("w", Activity::Working)]);
        let mut s = sel("w");
        s.step_queue(true, &v);
        assert_eq!(s.get(), Some("w"));
    }

    #[test]
    fn step_dir_moves_by_position() {
        let ships: Vec<(String, i32, i32)> = GRID
            .iter()
            .enumerate()
            .map(|(i, p)| (format!("s{i}"), p.0, p.1))
            .collect();
        let mut s = sel("s4");
        s.step_dir(Dir::Right, &ships, None, None);
        assert_eq!(s.get(), Some("s5"));
        s.step_dir(Dir::Right, &ships, None, None);
        assert_eq!(s.get(), Some("s3"), "the walk comes round");
    }

    #[test]
    fn step_dir_from_an_unberthed_ship_starts_at_its_spot() {
        let ships = vec![
            ("a".to_string(), 10, 10),
            ("b".to_string(), 100, 10),
            ("c".to_string(), 60, 90),
        ];
        let ghost = ("g".to_string(), 90, 10);
        for (dir, want) in [
            (Dir::Left, "a"),
            (Dir::Right, "b"),
            (Dir::Down, "c"),
            (Dir::Up, "c"),
        ] {
            let mut s = sel("g");
            s.step_dir(dir, &ships, Some(&ghost), None);
            assert_eq!(s.get(), Some(want), "{dir:?}");
        }
        let mut s = sel("other");
        s.step_dir(Dir::Right, &ships, Some(&ghost), None);
        assert_eq!(s.get(), Some("a"));
    }

    #[test]
    fn step_dir_without_a_known_selection_takes_the_first() {
        let ships = vec![("p".to_string(), 1, 1), ("q".to_string(), 2, 2)];
        let mut s = Selection::default();
        s.step_dir(Dir::Left, &ships, None, None);
        assert_eq!(s.get(), Some("p"));
        let mut s = Selection::default();
        s.step_dir(Dir::Left, &[], None, None);
        assert_eq!(s.get(), None);
    }
}
