//! Tests of the men as the composer sends them out: for which ships, where they stand among
//! the labels and brackets, and that nothing the window or the clocks do makes one jump.

use std::path::PathBuf;

use ccworld_term::{Frame, Sprite};

use crate::model::types::{Activity, BlockReason, FleetView, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::geo::{LIGHT, View};
use crate::world::wharfman::KEY;

const NOW_MS: u64 = 1_700_000_000_000;
const SIZE: (u16, u16) = (136, 40);
/// Ticks in which a ship has sailed in from anywhere.
const SAILED: u64 = 30;
/// Ticks in which a man has walked any way, one step in two of them.
const WALKED: u64 = 64;

fn session(id: &str, model: &str, activity: Activity) -> Session {
    Session {
        id: id.to_owned(),
        pid: 1,
        cwd: PathBuf::from("work"),
        name: id.to_owned(),
        activity,
        model: Some(model.to_owned()),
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

fn fleet(ships: Vec<Session>) -> FleetView {
    let mut view = crate::bench::synthetic_fleet(NOW_MS);
    view.ships = ships;
    view.keeper = None;
    view.plan_limit = None;
    view.usage = None;
    view
}

/// A ship that has waited since `since_ms`.
fn asking(id: &str, since_ms: u64) -> Session {
    let reason = BlockReason::Permission {
        tool: "LongToolName".to_owned(),
    };
    session(id, "opus", Activity::Blocked { reason, since_ms })
}

/// A composer with its clock, on a terminal that lays pictures over its cells.
struct Rig {
    composer: Composer,
    tick: u64,
    size: (u16, u16),
    selected: Option<&'static str>,
    /// What the wall clock is ahead of the animation's, in milliseconds.
    ahead_ms: i64,
}

impl Rig {
    /// A rig that has drawn an empty harbour.
    fn new() -> Rig {
        let mut rig = Rig::fresh();
        rig.run(&fleet(vec![]), 1);
        rig
    }

    /// A rig that has drawn nothing.
    fn fresh() -> Rig {
        let mut composer = Composer::new();
        composer.set_pictures(true);
        Rig {
            composer,
            tick: 0,
            size: SIZE,
            selected: None,
            ahead_ms: 0,
        }
    }

    /// The next tick's frame of `view`.
    fn frame(&mut self, view: &FleetView) -> Frame {
        let t_ms = self.tick * 200;
        self.tick += 1;
        let input = ComposeInput {
            view,
            selected: self.selected,
            rename: None,
            notices: &[],
            now_ms: (NOW_MS + t_ms).saturating_add_signed(self.ahead_ms),
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 0,
        };
        self.composer.compose(&input, self.size.0, self.size.1)
    }

    /// The men's and fires' placements after `ticks` ticks of `view`.
    fn run(&mut self, view: &FleetView, ticks: u64) -> Vec<Sprite> {
        for _ in 0..ticks {
            self.frame(view);
        }
        let mut all = self.composer.sprites();
        all.retain(|s| s.key.0 == KEY);
        all
    }

    /// Where the man of `berth` is, from the lighthouse's foot, if he is out.
    fn man(&mut self, berth: u32) -> Option<(i32, i32)> {
        let foot = View::sized(self.size.0, self.size.1).to_screen(LIGHT.0, LIGHT.1);
        let sprites = self.composer.sprites();
        let man = sprites.iter().find(|s| s.key == (KEY, berth))?;
        Some((man.x - foot.0, man.y - foot.1))
    }
}

/// The berths with a man out and the wharves with a fire, among `sprites`.
fn slots(sprites: &[Sprite]) -> Vec<u32> {
    let mut slots: Vec<u32> = sprites.iter().map(|s| s.key.1 % 6).collect();
    slots.sort_unstable();
    slots.dedup();
    slots
}

#[test]
fn a_man_goes_to_a_ship_that_waits_and_to_no_other() {
    let since_ms = NOW_MS;
    let others = [
        Activity::Working,
        Activity::Done { since_ms },
        Activity::Anchored { since_ms },
        Activity::Error {
            message: "server_error".to_owned(),
            since_ms,
        },
    ];
    for activity in others {
        let mut rig = Rig::new();
        let view = fleet(vec![session("a", "opus", activity.clone())]);
        assert_eq!(rig.run(&view, SAILED + WALKED), [], "{activity:?}");
    }
    let mut rig = Rig::new();
    let sprites = rig.run(&fleet(vec![asking("a", NOW_MS)]), SAILED + WALKED);
    assert_eq!(slots(&sprites), [0]);
}

#[test]
fn a_ship_that_fails_at_its_berth_sends_the_man_home() {
    let mut rig = Rig::new();
    rig.run(&fleet(vec![asking("a", NOW_MS)]), SAILED + WALKED);
    let failed = Activity::Error {
        message: "server_error".to_owned(),
        since_ms: NOW_MS,
    };
    let view = fleet(vec![session("a", "opus", failed)]);
    assert_eq!(slots(&rig.run(&view, 1)), [0], "he walks");
    assert_eq!(rig.run(&view, WALKED), []);
}

#[test]
fn he_sets_out_when_the_ship_has_tied_up() {
    let mut rig = Rig::new();
    let view = fleet(vec![asking("a", NOW_MS)]);
    let mut sailing = 0;
    while rig.run(&view, 1).is_empty() {
        sailing += 1;
        assert!(sailing < 40, "nobody comes");
    }
    assert_eq!(rig.composer.underway(), 0);
    assert!(sailing >= 10, "the voyage takes two seconds at least");
    assert_eq!(rig.man(0).map(|m| m.0), Some(-3), "he is at the door");
}

#[test]
fn four_men_at_most_and_none_for_a_ship_that_waits_offshore() {
    let ships = ["a", "b", "c", "d", "e", "f"].map(|id| asking(id, NOW_MS - 900_000));
    let mut rig = Rig::fresh();
    // Seen first with a long wait behind them: a restart finds the men where they were.
    let sprites = rig.run(&fleet(ships.to_vec()), 1);
    assert_eq!(slots(&sprites), [0, 1, 2, 3, 4, 5]);
    let later = rig.run(&fleet(ships.to_vec()), SAILED + WALKED);
    assert_eq!(slots(&later), [0, 1, 2, 3, 4, 5]);
}

/// The widest things the frame says at the wooden docks: ships with long names, any of them
/// selected, and every way the rows of cells can cut the picture.
#[test]
fn a_man_at_his_place_touches_no_label_and_no_bracket() {
    let long = |i: usize| ["a", "b", "c", "d"][i].repeat(30);
    for rows in 40..48 {
        for model in ["opus", "sonnet", "haiku"] {
            let ships: Vec<Session> = (0..4)
                .map(|i| Session {
                    name: long(i),
                    model: Some(model.to_owned()),
                    ..asking(["a", "b", "c", "d"][i], NOW_MS - 900_000)
                })
                .collect();
            let view = fleet(ships);
            let mut rig = Rig::fresh();
            rig.size = (136, rows);
            rig.run(&view, SAILED);
            for selected in [None, Some("a"), Some("b"), Some("c"), Some("d")] {
                rig.selected = selected;
                let sprites = rig.run(&view, 1);
                assert_eq!(sprites.len(), 6, "{rows} {model} {selected:?}");
                for s in sprites {
                    assert_eq!(s.clip, None, "{rows} {model} {selected:?}: {:?}", s.key);
                }
            }
        }
    }
}

/// Before the fires are lit their lanterns are out, and each man lifts his now and then, which
/// is as far as he ever reaches.
#[test]
fn a_man_who_lifts_his_lantern_touches_no_label_and_no_bracket() {
    let long = |i: usize| ["a", "b", "c", "d"][i].repeat(30);
    for rows in 40..48 {
        let ships: Vec<Session> = (0..4)
            .map(|i| Session {
                name: long(i),
                ..asking(["a", "b", "c", "d"][i], NOW_MS - 60_000)
            })
            .collect();
        let view = fleet(ships);
        let mut rig = Rig::fresh();
        rig.size = (136, rows);
        rig.run(&view, SAILED);
        for selected in [Some("a"), Some("b"), Some("c"), Some("d")] {
            rig.selected = selected;
            let mut shown = Vec::new();
            // Two ticks a step: all stand, and then the men of the four berths lift theirs.
            for step in [180, 190, 207, 224, 241] {
                rig.tick = 2 * step;
                let sprites = rig.run(&view, 1);
                let slots: Vec<u32> = sprites.iter().map(|s| s.key.1).collect();
                assert_eq!(slots, [3, 1, 0, 2], "{rows} {selected:?} {step}");
                shown.push(sprites);
            }
            for (lifted, man) in shown[1..].iter().zip([2, 1, 3, 0]) {
                let moved = (0..4).filter(|&i| lifted[i].picture != shown[0][i].picture);
                assert_eq!(moved.collect::<Vec<_>>(), [man], "{rows} {selected:?}");
            }
        }
    }
}

#[test]
fn text_and_a_box_win_over_a_man() {
    let mut rig = Rig::fresh();
    let man = rig.run(&fleet(vec![asking("a", NOW_MS - 60_000)]), SAILED);
    let (col, row) = (man[0].x / 2, man[0].y / 4);
    let cell = |v: i32| u16::try_from(v).unwrap();
    rig.composer.cover((cell(col), cell(row), 1, 1));
    let mut left = rig.composer.sprites();
    left.retain(|s| s.key.0 == KEY);
    assert!(left.iter().all(|s| s.clip.is_some()) && !left.is_empty());
    rig.composer.cover((0, 0, 136, 40));
    assert!(rig.composer.sprites().iter().all(|s| s.key.0 != KEY));
}

#[test]
fn a_man_lies_under_every_ship() {
    let mut rig = Rig::fresh();
    let view = fleet(vec![asking("a", NOW_MS - 900_000)]);
    rig.run(&view, SAILED);
    let (men, ships): (Vec<_>, Vec<_>) =
        (rig.composer.sprites().into_iter()).partition(|s| s.key.0 == KEY);
    let top = men.iter().map(|s| s.z).max().unwrap();
    assert!(ships.iter().filter(|s| s.key.0 != 0).all(|s| s.z > top));
}

#[test]
fn a_terminal_without_pictures_shows_neither_a_man_nor_his_prints() {
    let view = fleet(vec![asking("a", NOW_MS)]);
    let mut rig = Rig::new();
    rig.composer.set_pictures(false);
    assert_eq!(rig.run(&view, SAILED + 40), []);
    let scene = |rig: &Rig| rig.composer.scene.as_ref().unwrap().1.pressed();
    assert_eq!(scene(&rig), 0);
    // With them, he is where he belongs, and his prints begin with his next walk.
    rig.composer.set_pictures(true);
    assert_eq!(slots(&rig.run(&view, 1)), [0]);
    assert_eq!(scene(&rig), 0);
    rig.run(&fleet(vec![]), 10);
    assert!(scene(&rig) > 0);
}

/// Follows the man of the first berth through `ticks` ticks of `view` and checks that he is
/// out throughout and never moves more than a step at a time.
fn follow(rig: &mut Rig, view: &FleetView, ticks: u64) {
    let mut was = rig.man(0).expect("he is out");
    for tick in 0..ticks {
        rig.run(view, 1);
        let is = rig.man(0).unwrap_or_else(|| panic!("gone at {tick}"));
        // A turn moves the picture's left edge by the lantern's side as well.
        let (dx, dy) = ((is.0 - was.0).abs(), (is.1 - was.1).abs());
        assert!(dx <= 4 && dy <= 2, "tick {tick}: {was:?} to {is:?}");
        was = is;
    }
}

#[test]
fn a_ship_that_leaves_while_he_is_under_way_turns_him_round_where_he_is() {
    let mut rig = Rig::new();
    rig.run(&fleet(vec![asking("a", NOW_MS)]), SAILED + 20);
    let there = rig.man(0).unwrap();
    assert!((-24..-4).contains(&there.0), "{there:?}");
    // The session is gone altogether.
    follow(&mut rig, &fleet(vec![]), 12);
    assert!(rig.man(0).unwrap().0 > there.0, "towards the lighthouse");
    assert_eq!(rig.run(&fleet(vec![]), WALKED), []);
}

#[test]
fn a_resize_and_a_window_too_small_leave_him_at_the_same_step() {
    let view = fleet(vec![asking("a", NOW_MS)]);
    let mut rig = Rig::new();
    rig.run(&view, SAILED + 20);
    // Two ticks a step: this one is drawn at the step of the last.
    let step = u64::from(rig.tick.is_multiple_of(2));
    rig.run(&view, step);
    let there = rig.man(0).unwrap();
    for size in [(272, 80), (150, 43), (680, 200), SIZE] {
        rig.size = size;
        rig.tick -= 1;
        rig.run(&view, 1);
        assert_eq!(rig.man(0), Some(there), "{size:?}");
    }
    rig.size = (100, 30);
    assert_eq!(rig.run(&view, 1), []);
    rig.size = SIZE;
    rig.tick -= 1;
    rig.run(&view, 1);
    follow(&mut rig, &view, 10);
}

#[test]
fn a_wall_clock_that_steps_back_neither_moves_him_nor_puts_the_fire_out() {
    let view = fleet(vec![asking("a", NOW_MS - 900_000)]);
    let mut rig = Rig::fresh();
    assert_eq!(slots(&rig.run(&view, SAILED)), [0, 4]);
    let there = rig.man(0);
    rig.ahead_ms = -3_600_000;
    assert_eq!(slots(&rig.run(&view, 10)), [0, 4]);
    assert_eq!(rig.man(0), there);
    // Nor does a frame drawn anew after a time out of sight.
    rig.composer.settle();
    rig.run(&view, 1);
    assert_eq!(rig.man(0), there);
}

#[test]
fn after_a_time_out_of_sight_each_man_is_where_he_belongs() {
    let mut rig = Rig::new();
    rig.run(&fleet(vec![asking("a", NOW_MS)]), SAILED + WALKED);
    let at_wharf = rig.man(0);
    // Hidden for ten minutes: this ship was answered and another tied up.
    rig.tick += 3_000;
    rig.composer.settle();
    let view = fleet(vec![asking("b", NOW_MS + 60_000)]);
    rig.run(&view, 1);
    assert_eq!(rig.man(0), at_wharf);
    rig.tick += 3_000;
    rig.composer.settle();
    assert_eq!(rig.run(&fleet(vec![]), 1), []);
}
