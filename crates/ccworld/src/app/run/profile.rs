//! What a tick tells the profiler about the person's workflow: how many ships, which are
//! working or waiting, how big the window is. Numbers only, never a name or a path.
//!
//! Must not know: how the profiler stores or writes them.

use ccworld_term::Caps;

use crate::model::types::{Activity, FleetView};
use crate::profile::Context;
use crate::ui::compose::{Fit, fit};

/// The workflow as `view` and the window show it. `selected` says a ship, not the lighthouse,
/// is selected. A ship is waiting when it is blocked on the person or done with a turn the
/// person has not looked at.
pub(super) fn context(
    view: &FleetView,
    selected: bool,
    (cols, rows): (u16, u16),
    caps: Caps,
) -> Context {
    let count = |wanted: fn(&Activity) -> bool| {
        view.ships.iter().filter(|s| wanted(&s.activity)).count() as u64
    };
    let zoom = match fit(cols, rows, caps) {
        Fit::Fine => 2,
        Fit::Coarse => 1,
        Fit::TooSmall => 0,
    };
    Context {
        ships: view.ships.len() as u64,
        keeper: view.keeper.is_some(),
        selected: u64::from(selected),
        cols: u64::from(cols),
        rows: u64::from(rows),
        zoom,
        working: count(|a| matches!(a, Activity::Working)),
        waiting: count(|a| matches!(a, Activity::Blocked { .. } | Activity::Done { .. })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bench::synthetic_fleet;
    use crate::model::types::{BlockReason, Session};

    fn ship(base: &Session, id: &str, activity: Activity) -> Session {
        Session {
            id: id.to_string(),
            activity,
            ..base.clone()
        }
    }

    fn view() -> FleetView {
        let mut view = synthetic_fleet(1_700_000_000_000);
        let base = view.ships[0].clone();
        let blocked = Activity::Blocked {
            reason: BlockReason::Question,
            since_ms: 1,
        };
        view.ships = vec![
            ship(&base, "a", Activity::Working),
            ship(&base, "b", Activity::Working),
            ship(&base, "c", blocked),
            ship(&base, "d", Activity::Done { since_ms: 1 }),
            ship(&base, "e", Activity::Anchored { since_ms: 1 }),
        ];
        view.keeper = None;
        view
    }

    #[test]
    fn ships_working_and_waiting_are_counted_and_the_rest_are_neither() {
        let got = context(&view(), true, (272, 80), Caps { text_scale: true });
        assert_eq!((got.ships, got.working, got.waiting), (5, 2, 2));
        assert_eq!(got.selected, 1);
        assert!(!got.keeper);
    }

    #[test]
    fn the_keeper_and_the_selection_are_told_apart() {
        let mut v = view();
        v.keeper = Some(v.ships[0].clone());
        let got = context(&v, false, (136, 40), Caps::default());
        assert!(got.keeper);
        assert_eq!(got.selected, 0);
        // The keeper is not a ship: it is in none of the counts.
        assert_eq!(got.ships, 5);
    }

    #[test]
    fn the_zoom_is_the_size_of_the_picture_the_window_holds() {
        let zoom = |cols, rows, scale| {
            context(&view(), false, (cols, rows), Caps { text_scale: scale }).zoom
        };
        assert_eq!(zoom(272, 80, true), 2);
        assert_eq!(zoom(272, 80, false), 1);
        assert_eq!(zoom(136, 40, true), 1);
        assert_eq!(zoom(135, 40, true), 0);
        assert_eq!(zoom(136, 39, true), 0);
        let got = context(&view(), false, (136, 40), Caps::default());
        assert_eq!((got.cols, got.rows), (136, 40));
    }
}
