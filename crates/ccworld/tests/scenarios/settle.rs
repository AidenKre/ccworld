//! How long each drawn effect may take to settle, worked out from the app's own timing
//! constants so a bound follows a change to them. It must not know how a world is driven.

use ccworld::world::frost::FREEZE_MS;
use ccworld::world::motion::VOYAGE_MAX_MS;
use ccworld::world::scene::SEA_STEP_S;

/// The timing constants a settle bound is built from.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// The longest a voyage takes, in milliseconds.
    pub voyage_max_ms: u64,
    /// How long a ship takes to freeze over, in milliseconds.
    pub freeze_ms: u64,
    /// Seconds the sea holds between repaints.
    pub sea_step_s: u64,
}

impl Timing {
    /// The constants the app runs with.
    pub fn app() -> Timing {
        Timing {
            voyage_max_ms: VOYAGE_MAX_MS,
            freeze_ms: FREEZE_MS,
            sea_step_s: SEA_STEP_S,
        }
    }
}

/// An effect whose settling is bounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// A new ship sails in.
    SailIn,
    /// A ship sails out to the fishing grounds.
    Voyage,
    /// A ship sails to the pier and the alarm lamp lights.
    Alarm,
    /// A plan limit freezes the ship and the sea.
    Freeze,
    /// A ship that ended sails off as a ghost.
    SailOff,
}

impl Effect {
    /// Every effect.
    pub const ALL: [Effect; 5] = [
        Effect::SailIn,
        Effect::Voyage,
        Effect::Alarm,
        Effect::Freeze,
        Effect::SailOff,
    ];

    /// Milliseconds until nothing of the effect moves any more.
    fn motion_ms(self, t: Timing) -> u64 {
        match self {
            Effect::Freeze => t.voyage_max_ms + t.freeze_ms,
            _ => t.voyage_max_ms,
        }
    }

    /// Sea repaints the encoder needs, after the motion, to forget the order it worked the
    /// cells out in. A cell whose pixels do not change keeps the glyph it was given first, so
    /// two worlds that drew the same picture by different routes agree only once a repaint
    /// changes that cell. Measured: the last differing cell went at 30, 50, 58, 105 and 18
    /// seconds in the order of `ALL` with `SEA_STEP_S` at 4, and each count here is the first
    /// that clears it by at least a repaint.
    fn repaints(self) -> u64 {
        match self {
            Effect::SailIn => 13,
            Effect::Voyage => 8,
            Effect::Alarm => 16,
            Effect::Freeze => 26,
            Effect::SailOff => 5,
        }
    }

    /// Seconds after the effect's first second within which two worlds must agree again.
    pub fn bound_s(self, t: Timing) -> u64 {
        self.motion_ms(t).div_ceil(1_000) + self.repaints() * t.sea_step_s
    }
}

/// The bound a story holds the app to.
pub fn bound_s(effect: Effect) -> u64 {
    effect.bound_s(Timing::app())
}

#[test]
fn the_app_timing_is_the_apps_constants() {
    let t = Timing::app();
    assert_eq!(t.voyage_max_ms, VOYAGE_MAX_MS);
    assert_eq!(t.freeze_ms, FREEZE_MS);
    assert_eq!(t.sea_step_s, SEA_STEP_S);
}

/// A bound that ignored a constant it rests on would stop tracking it unseen: each constant
/// moved by one unit moves the bounds of exactly the effects that rest on it, by what it
/// contributes.
#[test]
fn a_bound_moves_with_every_constant_it_rests_on() {
    let base = Timing::app();
    let slower_voyage = Timing {
        voyage_max_ms: base.voyage_max_ms + 1_000,
        ..base
    };
    let slower_freeze = Timing {
        freeze_ms: base.freeze_ms + 1_000,
        ..base
    };
    let slower_sea = Timing {
        sea_step_s: base.sea_step_s + 1,
        ..base
    };
    for e in Effect::ALL {
        let was = e.bound_s(base);
        assert_eq!(e.bound_s(slower_voyage), was + 1, "{e:?} voyage");
        assert_eq!(
            e.bound_s(slower_freeze),
            was + u64::from(e == Effect::Freeze),
            "{e:?} freeze"
        );
        assert_eq!(e.bound_s(slower_sea), was + e.repaints(), "{e:?} sea");
    }
}

/// Each bound leaves at least one sea repaint after the motion ends.
#[test]
fn a_bound_outlasts_its_motion_by_a_repaint() {
    let t = Timing::app();
    for e in Effect::ALL {
        let motion_s = e.motion_ms(t).div_ceil(1_000);
        assert!(e.bound_s(t) >= motion_s + t.sea_step_s, "{e:?}");
    }
}
