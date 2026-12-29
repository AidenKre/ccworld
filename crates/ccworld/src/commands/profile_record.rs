//! The profiler's side of a tick: its counters take the frame's figures and what they say of the
//! person's workflow: how many ships, which are working or waiting, how big the window is.
//! Numbers only, never a name or a path.
//!
//! Must not know: how the profiler stores or writes them.

use std::sync::Arc;

use ccworld_term::Terminal;

use crate::app::recorder::{Recorder, Tick};
use crate::model::types::{Activity, FleetView};
use crate::profile::{Context, Counters};
use crate::ui::compose::{Fit, fit};

/// Has `term` tell `counters` how long each of its writes takes: figures of their own, in no
/// frame's time.
pub fn time_writes(term: &mut dyn Terminal, counters: Arc<Counters>) {
    term.time_writes(Box::new(move |took| {
        counters.record_write(u64::try_from(took.as_micros()).unwrap_or(u64::MAX));
    }));
}

impl Recorder for Counters {
    fn tick(&self, tick: &Tick<'_>) {
        let context = context(tick.view, tick.size);
        self.set_token_table(tick.token_table);
        self.set_token_worker_busy(tick.token_worker_busy);
        match tick.drawn {
            Some((phases, present)) => self.record(phases, present, context),
            None => self.record_hidden(context),
        }
    }
}

/// The workflow as `view` and the window show it. A ship is waiting when its activity is
/// `Blocked`, whatever it waits for, or `Done`, a turn the person has not looked at; `Anchored`
/// (seen), `Limited` and `Error` are not; `CutOff` waits on the person as `Done` does.
fn context(view: &FleetView, (cols, rows): (u16, u16)) -> Context {
    let count = |wanted: fn(&Activity) -> bool| {
        view.ships.iter().filter(|s| wanted(&s.activity)).count() as u64
    };
    let zoom = match fit(cols, rows) {
        Fit::Fits => 1,
        Fit::TooSmall => 0,
    };
    Context {
        ships: view.ships.len() as u64,
        keeper: view.keeper.is_some(),
        cols: u64::from(cols),
        rows: u64::from(rows),
        zoom,
        working: count(|a| {
            matches!(
                a,
                Activity::Working | Activity::Background { agents: 1.., .. }
            )
        }),
        waiting: count(|a| {
            matches!(
                a,
                Activity::Blocked { .. }
                    | Activity::Done { .. }
                    | Activity::Background {
                        agents: 0,
                        seen: false,
                        ..
                    }
                    | Activity::CutOff { .. }
            )
        }),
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
        let blocked = |reason| Activity::Blocked {
            reason,
            since_ms: 1,
        };
        let tool = || BlockReason::Permission {
            tool: "Bash".to_string(),
        };
        view.ships = vec![
            ship(&base, "a", Activity::Working),
            ship(&base, "b", Activity::Working),
            ship(&base, "c", blocked(BlockReason::Question)),
            ship(&base, "d", Activity::Done { since_ms: 1 }),
            ship(&base, "e", Activity::Anchored { since_ms: 1 }),
            ship(&base, "f", blocked(tool())),
            ship(&base, "g", blocked(BlockReason::Plan)),
            ship(&base, "h", blocked(BlockReason::Waiting)),
            ship(
                &base,
                "i",
                Activity::Limited {
                    resets_at_s: 1,
                    since_ms: 1,
                },
            ),
            ship(
                &base,
                "j",
                Activity::Error {
                    message: "x".to_string(),
                    since_ms: 1,
                },
            ),
        ];
        view.keeper = None;
        view
    }

    #[test]
    fn waiting_is_every_blocked_ship_and_every_done_one_and_no_other() {
        let got = context(&view(), (272, 80));
        // Blocked on a question, a permission, a plan and an unstated reason, and done: five.
        // Anchored, limited and failed ships wait for nobody.
        assert_eq!((got.ships, got.working, got.waiting), (10, 2, 5));
        assert!(!got.keeper);
    }

    #[test]
    fn the_keeper_is_not_a_ship_and_is_in_none_of_the_counts() {
        let mut v = view();
        v.keeper = Some(v.ships[0].clone());
        let got = context(&v, (136, 40));
        assert!(got.keeper);
        assert_eq!((got.ships, got.working, got.waiting), (10, 2, 5));
    }

    #[test]
    fn the_zoom_says_whether_the_window_holds_the_picture() {
        let zoom = |cols, rows| context(&view(), (cols, rows)).zoom;
        assert_eq!(zoom(272, 80), 1);
        assert_eq!(zoom(137, 41), 1);
        assert_eq!(zoom(136, 40), 1);
        assert_eq!(zoom(135, 40), 0);
        assert_eq!(zoom(136, 39), 0);
        let got = context(&view(), (136, 40));
        assert_eq!((got.cols, got.rows), (136, 40));
    }

    #[test]
    fn an_ended_turn_counts_as_working_while_agents_run_and_as_waiting_after() {
        let mut v = view();
        let base = v.ships[0].clone();
        let ended = |agents, seen| Activity::Background {
            since_ms: 1,
            agents,
            tasks: 1,
            seen,
        };
        v.ships = vec![
            ship(&base, "a", ended(1, false)),
            ship(&base, "b", ended(0, false)),
            ship(&base, "c", ended(0, false)),
            ship(&base, "d", ended(0, true)),
        ];
        let got = context(&v, (136, 40));
        assert_eq!((got.working, got.waiting), (1, 2));
    }
}
