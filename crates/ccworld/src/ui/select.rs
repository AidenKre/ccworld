//! Selection: which ship is picked and how keys move the pick.
//!
//! Must not know: files, terminal bytes.

use crate::model::types::{Activity, FleetView};

mod lighthouse;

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

/// Indices into `view.ships` of the ships needing attention, in visiting order: blocked, then
/// errored, then done, each longest waiting first. Limited ships are not attention cases.
pub fn attention_queue(view: &FleetView) -> Vec<usize> {
    let mut keyed: Vec<(u8, u64, usize)> = view
        .ships
        .iter()
        .enumerate()
        .filter_map(|(i, s)| match s.activity {
            Activity::Blocked { since_ms, .. } => Some((0, since_ms, i)),
            Activity::Error { since_ms, .. } => Some((1, since_ms, i)),
            Activity::Done { since_ms } => Some((2, since_ms, i)),
            _ => None,
        })
        .collect();
    keyed.sort_unstable();
    keyed.into_iter().map(|(_, _, i)| i).collect()
}

/// Cross distance in pixels that a wrap ignores: two bobbing ships differ by up to 2 px.
const BOB_SLACK: i64 = 2;

/// Splits the offset to a point into (distance along `dir`, distance across it).
fn axes(dir: Dir, dx: i64, dy: i64) -> (i64, i64) {
    match dir {
        Dir::Right => (dx, dy),
        Dir::Left => (-dx, dy),
        Dir::Down => (dy, dx),
        Dir::Up => (-dy, dx),
    }
}

/// The ship to jump to from `from` in `dir`: the best-scored one strictly on that side, else
/// wrapping to the far side. `None` when there is no other ship or `from` is out of range.
pub fn nearest(from: usize, dir: Dir, points: &[(i32, i32)]) -> Option<usize> {
    let origin = *points.get(from)?;
    let rel: Vec<(usize, i64, i64)> = points
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != from)
        .map(|(i, p)| {
            let (along, across) = axes(
                dir,
                i64::from(p.0) - i64::from(origin.0),
                i64::from(p.1) - i64::from(origin.1),
            );
            (i, along, across.abs())
        })
        .collect();
    // Keys end in the index so that ties go to the lower one.
    let ahead = rel
        .iter()
        .filter(|r| r.1 > 0)
        .min_by_key(|r| (r.1 + 2 * r.2, r.0));
    // Wrapping: the nearest row (column) first, then its far end. When the far side is `from`'s
    // own line, rank by index order after `from` so repeated presses visit the whole line
    // instead of bouncing between two ships.
    let pick = ahead.or_else(|| {
        rel.iter().min_by_key(|r| {
            let on_line = r.1 == 0;
            let across = if on_line {
                0
            } else {
                // Signed, so the subtraction must stop at zero: a ship exactly on the row would
                // otherwise rank ahead of one the slack already puts on the row.
                (r.2 - BOB_SLACK).max(0)
            };
            (on_line, across, r.1, on_line && r.0 < from, r.0)
        })
    });
    pick.map(|r| r.0)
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

    /// Moves to the nearest ship in `dir`; `ships` holds (id, x, y) in screen pixels. A selected
    /// ship with no berth is `unberthed`, with the spot of the last berth of its zone: the walk
    /// starts there.
    pub fn step_dir(
        &mut self,
        dir: Dir,
        ships: &[(String, i32, i32)],
        unberthed: Option<&(String, i32, i32)>,
    ) {
        let mut points: Vec<(i32, i32)> = ships.iter().map(|s| (s.1, s.2)).collect();
        let from = ships.iter().position(|s| Some(s.0.as_str()) == self.get());
        let ghost = unberthed.filter(|u| Some(u.0.as_str()) == self.get());
        let to = match (from, ghost) {
            (Some(f), _) => nearest(f, dir, &points),
            (None, Some(u)) => {
                points.push((u.1, u.2));
                nearest(points.len() - 1, dir, &points)
            }
            (None, None) if ships.is_empty() => None,
            (None, None) => Some(0),
        };
        if let Some(t) = to {
            self.pick(&ships[t].0);
        }
    }

    /// Moves along the attention queue, wrapping; from outside it, enters at the head (forward)
    /// or the tail (back).
    pub fn step_queue(&mut self, forward: bool, view: &FleetView) {
        let queue = attention_queue(view);
        let Some(last) = queue.len().checked_sub(1) else {
            return;
        };
        let at = queue
            .iter()
            .position(|&i| Some(view.ships[i].id.as_str()) == self.get());
        let next = match (at, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(p), true) => (p + 1) % queue.len(),
            (Some(p), false) => p.checked_sub(1).unwrap_or(last),
        };
        self.pick(&view.ships[queue[next]].id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::types::{BlockReason, Session};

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
            tokens_per_sec: 0,
            subagents: 0,
            turn_started_ms: None,
            doing: None,
            usage_share_pct: None,
            hooks_seen: true,
            compaction: None,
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
    fn nearest_weighs_the_cross_distance_double() {
        // Ship 1 scores 15 + 2 = 17, ship 2 scores 6 + 16 = 22.
        let pts = [(0, 0), (15, 1), (6, 8)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        // Ship 1 scores 20, ship 2 scores 6 + 12 = 18.
        let pts = [(0, 0), (20, 0), (6, 6)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(2));
    }

    #[test]
    fn nearest_ties_go_to_the_lower_index() {
        let pts = [(0, 0), (10, -5), (10, 5)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        let pts = [(0, 0), (10, 5), (10, -5)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
    }

    #[test]
    fn nearest_wraps_from_each_edge_to_the_same_row_or_column() {
        assert_eq!(nearest(5, Dir::Right, &GRID), Some(3));
        assert_eq!(nearest(3, Dir::Left, &GRID), Some(5));
        assert_eq!(nearest(1, Dir::Up, &GRID), Some(7));
        assert_eq!(nearest(7, Dir::Down, &GRID), Some(1));
    }

    #[test]
    fn nearest_wrap_prefers_the_same_row_over_the_nearer_far_ship() {
        let pts = [(290, 30), (-61, 30), (-62, 150)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        // Same rule for columns.
        let pts = [(30, 290), (150, -62), (30, -61)];
        assert_eq!(nearest(0, Dir::Down, &pts), Some(2));
    }

    #[test]
    fn nearest_wrap_is_stable_under_the_one_pixel_bob() {
        for (a, b, c) in [(-1, 0, 1), (1, 0, -1), (1, 1, -1), (-1, 1, 1)] {
            let pts = [(290, 30 + a), (-61, 30 + b), (-62, 36 + c)];
            assert_eq!(nearest(0, Dir::Right, &pts), Some(1), "{a} {b} {c}");
        }
    }

    #[test]
    fn nearest_wrap_takes_the_far_end_of_a_shared_row() {
        let pts = [(100, 0), (-50, 1), (-80, -1)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(2));
    }

    #[test]
    fn nearest_wrap_ignores_two_pixels_across_but_not_three() {
        let pts = [(100, 0), (-50, 0), (-80, 2)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(2));
        let pts = [(100, 0), (-50, 0), (-80, 3)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
    }

    #[test]
    fn nearest_wrap_breaks_a_full_tie_off_the_line_by_the_lower_index() {
        let pts = [(-50, 10), (100, 10), (-50, 10)];
        assert_eq!(nearest(1, Dir::Right, &pts), Some(0));
    }

    #[test]
    fn nearest_single_point_or_bad_index_is_none() {
        assert_eq!(nearest(0, Dir::Right, &[(0, 0)]), None);
        assert_eq!(nearest(3, Dir::Right, &[(0, 0)]), None);
    }

    #[test]
    fn same_column_is_not_right() {
        let pts = [(5, 0), (5, 10)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        let pts = [(5, 0), (5, 10), (6, 90)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(2));
    }

    #[test]
    fn nearest_wrap_cycles_a_shared_column_in_index_order() {
        let pts = [(5, 0), (5, 10), (5, 20)];
        assert_eq!(nearest(0, Dir::Right, &pts), Some(1));
        assert_eq!(nearest(1, Dir::Right, &pts), Some(2));
        assert_eq!(nearest(2, Dir::Right, &pts), Some(0));
        assert_eq!(nearest(1, Dir::Left, &pts), Some(2));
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
        s.step_dir(Dir::Right, &ships, None);
        assert_eq!(s.get(), Some("s5"));
        s.step_dir(Dir::Right, &ships, None);
        assert_eq!(s.get(), Some("s3"));
    }

    #[test]
    fn step_dir_from_an_unberthed_ship_starts_at_its_spot() {
        let ships = vec![
            ("a".to_string(), 10, 10),
            ("b".to_string(), 100, 10),
            ("c".to_string(), 60, 90),
        ];
        let ghost = ("g".to_string(), 90, 12);
        for (dir, want) in [
            (Dir::Left, "a"),
            (Dir::Right, "b"),
            (Dir::Down, "c"),
            (Dir::Up, "b"),
        ] {
            let mut s = sel("g");
            s.step_dir(dir, &ships, Some(&ghost));
            assert_eq!(s.get(), Some(want), "{dir:?}");
        }
        let mut s = sel("other");
        s.step_dir(Dir::Right, &ships, Some(&ghost));
        assert_eq!(s.get(), Some("a"));
    }

    #[test]
    fn step_dir_without_a_known_selection_takes_the_first() {
        let ships = vec![("p".to_string(), 1, 1), ("q".to_string(), 2, 2)];
        let mut s = Selection::default();
        s.step_dir(Dir::Left, &ships, None);
        assert_eq!(s.get(), Some("p"));
        let mut s = Selection::default();
        s.step_dir(Dir::Left, &[], None);
        assert_eq!(s.get(), None);
    }
}
