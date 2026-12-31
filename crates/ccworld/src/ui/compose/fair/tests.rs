//! Tests of the fair as the composer shows it: when it stands, that a restart, a moved reset
//! and a wild clock find it as it should be, and that nothing it paints is on a ship, on text
//! or on open water in any window.

mod crowds;

use std::path::PathBuf;

use ccworld_term::diff::diff;
use ccworld_term::graphics::Layer;
use ccworld_term::{Caps, Cell, Frame, Sprite};

use crate::bench::budget::{BYTES_PER_FRAME, CHANGED_CELLS_SNOW};
use crate::model::types::{Activity, BlockReason, FleetView, PlanLimit, Session};
use crate::prefs::SeaIce;
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::fair::{KEY, Tent};
use crate::world::ice::ICE_FULL;
use crate::world::wharfman;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
/// The moment the limit was hit: a whole second.
const HIT_MS: u64 = 1_700_000_000_000;
const SIZE: (u16, u16) = (136, 40);
/// Ticks in which every ship has sailed in.
const SAILED: u64 = 30;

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

/// `ships` under a limit that resets `lasts_ms` after it was hit.
fn limited(ships: Vec<Session>, lasts_ms: u64) -> FleetView {
    let mut view = crate::bench::synthetic_fleet(HIT_MS);
    view.ships = ships;
    view.usage = None;
    view.plan_limit = Some(PlanLimit {
        window: "5h".to_owned(),
        resets_at_s: (HIT_MS + lasts_ms) / 1000,
        hit_ms: HIT_MS,
    });
    view
}

/// Twelve ships of every kind, with names of `letters` letters.
fn crowd(letters: usize) -> Vec<Session> {
    let since_ms = HIT_MS;
    let resets_at_s = HIT_MS / 1000 + 18_000;
    let kinds = [
        Activity::Limited {
            resets_at_s,
            since_ms,
        },
        Activity::Working,
        Activity::Error {
            message: "server_error".to_owned(),
            since_ms,
        },
        Activity::Blocked {
            reason: BlockReason::Question,
            since_ms,
        },
        Activity::Done { since_ms },
        Activity::Anchored { since_ms },
    ];
    let ship = |i: usize| Session {
        name: ["w", "m"][i % 2].repeat(letters),
        subagents: if i % 6 == 1 { 3 } else { 0 },
        ..session(
            &format!("s{i}"),
            ["opus", "sonnet", "haiku"][i / 2 % 3],
            kinds[i % 6].clone(),
        )
    };
    (0..12).map(ship).collect()
}

/// A composer with its clock, on a terminal that lays pictures over its cells.
struct Rig {
    composer: Composer,
    tick: u64,
    size: (u16, u16),
    selected: Option<String>,
}

impl Rig {
    fn new(size: (u16, u16)) -> Rig {
        let mut composer = Composer::new();
        composer.set_pictures(true);
        Rig {
            composer,
            tick: 0,
            size,
            selected: None,
        }
    }

    /// The next tick's frame of `view`, `at_ms` after the limit was hit.
    fn frame(&mut self, view: &FleetView, at_ms: u64) -> Frame {
        let t_ms = self.tick * 200;
        self.tick += 1;
        let input = ComposeInput {
            view,
            selected: self.selected.as_deref(),
            rename: None,
            notices: &[],
            now_ms: HIT_MS + at_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::Auto,
            ice_start: 75,
        };
        self.composer.compose(&input, self.size.0, self.size.1)
    }

    /// The tents of the frame `at_ms` after the limit was hit.
    fn tents(&mut self, view: &FleetView, at_ms: u64) -> Vec<Tent> {
        self.frame(view, at_ms);
        self.standing()
    }

    /// The tents in the last frame.
    fn standing(&self) -> Vec<Tent> {
        let scene = self.composer.scene.as_ref();
        scene.map_or_else(Vec::new, |(_, scene)| scene.stands().tents.clone())
    }

    /// The skaters over the last frame.
    fn skaters(&mut self) -> Vec<Sprite> {
        let mut all = self.composer.sprites();
        all.retain(|s| s.key.0 == KEY);
        all
    }
}

#[test]
fn the_fair_opens_ten_minutes_after_the_limit_and_goes_a_tent_each_half_hour() {
    let view = limited(vec![], 5 * HOUR);
    let mut rig = Rig::new(SIZE);
    assert_eq!(rig.tents(&view, 0), []);
    assert_eq!(rig.tents(&view, 10 * MINUTE - 1), []);
    assert_eq!(rig.skaters().len(), 0);
    let all = rig.tents(&view, 10 * MINUTE);
    assert_eq!(all.len(), 8);
    assert_eq!(rig.skaters().len(), 1, "the first comes out at once");
    for stand in 1..8 {
        // The last goes a minute before the reset.
        let from = 5 * HOUR - MINUTE - stand * 30 * MINUTE;
        let up = usize::try_from(stand).unwrap();
        assert_eq!(rig.tents(&view, from - 1), all[..=up]);
        assert_eq!(rig.tents(&view, from), all[..up]);
    }
    assert_eq!(rig.tents(&view, 5 * HOUR - MINUTE - 1).len(), 1);
    assert_eq!(rig.tents(&view, 5 * HOUR - MINUTE), []);
    assert_eq!(rig.composer.ice_shown(), ICE_FULL, "the ice outlasts it");
}

#[test]
fn a_restart_and_another_window_and_back_show_the_same_tents() {
    let view = limited(crowd(6), 5 * HOUR);
    let mut rig = Rig::new(SIZE);
    for tick in 0..SAILED {
        rig.frame(&view, 2 * HOUR + tick * 200);
    }
    let before = rig.standing();
    assert_eq!(before.len(), 6);
    assert_eq!(Rig::new(SIZE).tents(&view, 2 * HOUR + 6_000), before);
    rig.size = (272, 80);
    assert_eq!(rig.tents(&view, 2 * HOUR + 6_200).len(), 6);
    rig.size = (100, 30);
    rig.frame(&view, 2 * HOUR + 6_400);
    assert_eq!(rig.skaters(), []);
    rig.size = SIZE;
    assert_eq!(rig.tents(&view, 2 * HOUR + 6_600), before);
}

#[test]
fn a_reset_that_is_past_moved_or_far_off_is_taken_as_it_is() {
    let mut rig = Rig::new(SIZE);
    let at = 2 * HOUR;
    assert_eq!(rig.tents(&limited(vec![], 5 * HOUR), at).len(), 6);
    // Moved nearer, past, and to a week from now.
    assert_eq!(rig.tents(&limited(vec![], 3 * HOUR), at).len(), 2);
    assert_eq!(rig.tents(&limited(vec![], HOUR), at), []);
    assert_eq!(rig.skaters(), []);
    assert_eq!(rig.tents(&limited(vec![], 168 * HOUR), at).len(), 8);
    let mut wild = limited(vec![], 5 * HOUR);
    for (resets_at_s, up) in [(u64::MAX, 8), (0, 0)] {
        wild.plan_limit.as_mut().unwrap().resets_at_s = resets_at_s;
        assert_eq!(rig.tents(&wild, at).len(), up);
    }
    // Lifted early: they go with the limit, before the ice does.
    let mut lifted = limited(vec![], 5 * HOUR);
    lifted.plan_limit = None;
    assert_eq!(rig.tents(&lifted, at), []);
    assert_eq!(rig.skaters(), []);
    assert!(rig.composer.ice_shown() > 0, "it melts over a while");
}

#[test]
fn nothing_stands_on_ice_that_has_yet_to_close() {
    let view = limited(vec![], 5 * HOUR);
    let mut rig = Rig::new(SIZE);
    rig.composer = Composer::new().creeping();
    rig.composer.set_pictures(true);
    let mut growing = 0;
    while rig.composer.ice_shown() < ICE_FULL {
        assert!(growing < 40, "the ice never closes");
        assert_eq!((rig.standing(), rig.skaters().len()), (vec![], 0));
        rig.frame(&view, HOUR + growing * 200);
        growing += 1;
    }
    assert!(growing > 5, "it grows in over a while");
    assert_eq!(rig.standing().len(), 8);
}

#[test]
fn a_terminal_without_pictures_shows_the_tents_and_no_skater() {
    let view = limited(vec![], 5 * HOUR);
    let mut rig = Rig::new(SIZE);
    rig.composer.set_pictures(false);
    assert_eq!(rig.tents(&view, 11 * MINUTE).len(), 8);
    assert_eq!(rig.skaters(), []);
    rig.composer.set_pictures(true);
    rig.frame(&view, 11 * MINUTE);
    assert_eq!(rig.skaters().len(), 6);
}

#[test]
fn the_skaters_come_and_go_and_lie_under_every_ship() {
    let view = limited(crowd(6), 100 * HOUR);
    let mut rig = Rig::new(SIZE);
    for tick in 0..SAILED {
        rig.frame(&view, 50 * HOUR + 11 * MINUTE + tick * 200);
    }
    let sprites = rig.composer.sprites();
    let (fair, ships): (Vec<_>, Vec<_>) = sprites.into_iter().partition(|s| s.key.0 == KEY);
    assert_eq!((fair.len(), ships.is_empty()), (6, false));
    let top = fair.iter().map(|s| s.z).max().unwrap();
    // The fish rack and the men ashore lie as low as they do.
    let low = |s: &&Sprite| s.key.0 == 0 || s.key.0 == wharfman::KEY;
    let mut hulls = ships.iter().filter(|s| !low(s));
    assert!(hulls.all(|s| s.z > top));
    let out = |rig: &mut Rig, minute: u64| {
        rig.frame(&view, 50 * HOUR + minute * MINUTE);
        rig.skaters().len()
    };
    let by_minute: Vec<usize> = (10..32).map(|m| out(&mut rig, m)).collect();
    let mut want = vec![0; 22];
    for visit in [0, 10, 20] {
        want[visit] = 1;
        want[visit + 1..22.min(visit + 4)].fill(6);
    }
    assert_eq!(by_minute, want);
}

#[test]
fn a_box_over_the_picture_covers_the_skaters() {
    let view = limited(vec![], 5 * HOUR);
    let mut rig = Rig::new(SIZE);
    rig.frame(&view, 11 * MINUTE);
    assert_eq!(rig.skaters().len(), 6);
    rig.composer.cover((0, 0, SIZE.0, SIZE.1));
    assert_eq!(rig.skaters(), []);
}

/// Whether `cell` holds a character to read, not a piece of the picture.
fn is_text(cell: Option<Cell>) -> bool {
    matches!(cell, Some(Cell::Glyph { ch, .. }) if ch.is_ascii_graphic() || ch == '·')
}

/// Checks the last frame of `rig` against `bare`, the same moment's without a fair: all of
/// each tent is seen, and no text or bar is another for it.
fn nothing_is_hidden(rig: &mut Rig, frame: &Frame, bare: &Frame, what: &str) {
    let tents = rig.standing();
    let cell = |v: i32| u16::try_from(v).unwrap();
    for &((x, y), n) in &tents {
        // The rows of the cloth, whose cells are full of it from side to side.
        for (row, col) in (2..4).flat_map(|row| (0..7).map(move |col| (row, col))) {
            let at = (cell(x / 2 + col), cell(y / 4 + row));
            let (drawn, was) = (frame.get(at.0, at.1), bare.get(at.0, at.1));
            assert!(!is_text(was), "{what}: {at:?}");
            assert_ne!(drawn, was, "{what}: tent {n} lies under something");
        }
    }
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            let was = bare.get(col, row);
            if is_text(was) {
                assert_eq!(frame.get(col, row), was, "{what}: {col} {row}");
            }
        }
    }
    let skaters = rig.skaters();
    assert!(skaters.iter().all(|s| s.clip.is_none()), "{what}: on text");
}

#[test]
fn no_tent_or_skater_meets_a_ship_a_label_or_a_bar_in_any_window() {
    let sizes = [
        (136, 40),
        (137, 43),
        (150, 47),
        (180, 41),
        (204, 60),
        (272, 80),
    ];
    let mut seen = Vec::new();
    for size in sizes {
        for letters in [3, 40] {
            let mut view = limited(crowd(letters), 5 * HOUR);
            let asks = Activity::Blocked {
                reason: BlockReason::Question,
                since_ms: HIT_MS,
            };
            view.keeper = Some(session("keeper", "opus", asks));
            let mut later = view.clone();
            // Hit in the last minutes: the same picture before its fair.
            later.plan_limit.as_mut().unwrap().hit_ms = HIT_MS + 5 * MINUTE;
            let (mut rig, mut bare) = (Rig::new(size), Rig::new(size));
            let mut tick = 0;
            for selected in [
                None,
                Some("s0"),
                Some("s3"),
                Some("s7"),
                Some("s11"),
                Some("keeper"),
            ] {
                rig.selected = selected.map(str::to_owned);
                bare.selected.clone_from(&rig.selected);
                let (mut frame, mut without) = (None, None);
                // Once they have sailed in, only the brackets move.
                for _ in 0..if selected.is_none() { SAILED } else { 2 } {
                    let at = 11 * MINUTE + tick * 200;
                    frame = Some(rig.frame(&view, at));
                    without = Some(bare.frame(&later, at));
                    tick += 1;
                }
                let what = format!("{size:?} {letters} {selected:?}");
                assert_eq!(bare.standing(), [], "{what}");
                nothing_is_hidden(&mut rig, &frame.unwrap(), &without.unwrap(), &what);
            }
            seen.push(rig.standing().len());
        }
    }
    assert!(seen.iter().all(|&n| n >= 1), "{seen:?}");
    assert!(seen.iter().filter(|&&n| n == 8).count() >= 9, "{seen:?}");
}

#[test]
fn no_skater_passes_over_a_ship_or_a_label_all_visit_long() {
    for size in [(136, 40), (150, 47), (204, 60)] {
        let view = limited(crowd(6), 5 * HOUR);
        let mut rig = Rig::new(size);
        for tick in 0..SAILED {
            rig.frame(&view, 10 * MINUTE + tick * 200);
        }
        let (mut out, mut places) = (0, std::collections::BTreeSet::new());
        for second in (6..240).step_by(3) {
            rig.frame(&view, 10 * MINUTE + second * 1_000);
            let sprites = rig.composer.sprites();
            // The owls, which fly over all of it, have a key of their own.
            let all = sprites.into_iter().filter(|s| s.key.0 != u64::MAX);
            let (skaters, others): (Vec<_>, Vec<_>) = all.partition(|s| s.key.0 == KEY);
            let reach = |s: &Sprite| {
                (
                    s.x,
                    s.y,
                    s.x + i32::from(s.picture.width),
                    s.y + i32::from(s.picture.height),
                )
            };
            for skater in &skaters {
                assert_eq!(skater.clip, None, "{size:?} {second}: on text");
                let a = reach(skater);
                for other in &others {
                    let b = reach(other);
                    let apart = a.0 >= b.2 || b.0 >= a.2 || a.1 >= b.3 || b.1 >= a.3;
                    assert!(apart, "{size:?} {second}: {a:?} {b:?} {:?}", other.key);
                }
                places.insert((a.0 / 16, a.1 / 16));
            }
            out += skaters.len();
        }
        assert!(out > 78 * 4, "{size:?}: {out}");
        assert!(places.len() > 12, "{size:?}: {}", places.len());
    }
}

#[test]
fn a_ship_that_ties_up_on_a_place_has_the_tents_make_way() {
    let mut rig = Rig::new(SIZE);
    let one = limited(crowd(6)[..1].to_vec(), 5 * HOUR);
    let first = rig.tents(&one, HOUR);
    let many = limited(crowd(6), 5 * HOUR);
    let made_way = rig.tents(&many, HOUR + 200);
    assert_ne!(made_way, first);
    assert_eq!(rig.tents(&one, HOUR + 400), first);
}

/// Mean cells changed, in hundredths of a percent of the window, and mean bytes a frame,
/// pictures included, over forty seconds of a visit in a window of `size`.
fn output(size: (u16, u16), hit_ms: u64) -> (u64, u64) {
    let mut view = limited(crowd(8), 5 * HOUR);
    view.plan_limit.as_mut().unwrap().hit_ms = hit_ms;
    let mut rig = Rig::new(size);
    let mut layer = Layer::default();
    let caps = Caps { text_scale: false };
    let mut prev: Option<Frame> = None;
    let (mut cells, mut bytes) = (0, 0);
    let frames = 200;
    for tick in 0..SAILED + frames {
        let frame = rig.frame(&view, 10 * MINUTE + tick * 200);
        let mut out = Vec::new();
        diff(prev.as_ref(), &frame, caps, &mut out);
        layer.set(rig.composer.sprites());
        layer.write((8, 16), &mut out);
        if let (true, Some(prev)) = (tick >= SAILED, &prev) {
            cells += prev
                .cells()
                .zip(frame.cells())
                .filter(|(a, b)| a != b)
                .count();
            bytes += out.len();
        }
        prev = Some(frame);
    }
    let all = frames * u64::from(size.0) * u64::from(size.1);
    let cells = u64::try_from(cells).unwrap();
    (cells * 10_000 / all, u64::try_from(bytes).unwrap() / frames)
}

#[test]
fn a_visit_stays_within_the_output_budgets() {
    for size in [SIZE, (272, 80)] {
        let (cells, bytes) = output(size, HIT_MS);
        let (still_cells, still_bytes) = output(size, HIT_MS + HOUR);
        assert!(CHANGED_CELLS_SNOW.holds(cells), "{size:?}: {cells}");
        assert!(BYTES_PER_FRAME.holds(bytes), "{size:?}: {bytes}");
        assert!(cells <= still_cells + 10, "{size:?}: tents are still");
        assert!(
            bytes <= still_bytes + 1_000,
            "{size:?}: {bytes} {still_bytes}"
        );
    }
}
