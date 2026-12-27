//! The owls as a flock that is stepped once a tick towards a wanted number. An owl that is
//! sent out rises through the roof of the lighthouse, wakes, lifts off and follows the way
//! down to the circle; one that is called home leaves the circle at its gate, climbs the
//! tower and goes in through the roof. One owl uses the roof at a time and owls leave the
//! circle one after another, so they climb in a file and never share a place. On the circle
//! each owl speeds up or slows down a little until the gaps before and behind it are equal.
//!
//! Must not know: where the wanted number comes from, colours, cells.

use super::look::{Heading, Look, Wings};
use super::track::{DOWN, GATE, LIFT, Lap, Leg, Site, TURN, UP};
use super::{MAX_OWLS, Pose};

/// Pace on the circle, in 1/256 pixels a tick: a lap in 26 s.
const CRUISE: i64 = 358;
/// Pace on the way down: a glide, a little faster.
const GLIDE: i64 = 384;
/// Pace on the way home: slow, so the climb can be watched.
const CLIMB: i64 = 269;
/// The most a pace is changed to even out the gaps on the circle, out of 256.
const TRIM: i64 = 64;
/// Ticks an owl takes to rise through the roof, and to sink back into it.
const HATCH: i64 = 8;
/// Ticks an owl sits on the roof before it leaves: folded, then with open wings.
const WAKE: i64 = 6;
/// Of `WAKE`, the ticks with the wings still folded.
const WAKE_FOLDED: i64 = 3;
/// Ticks an owl sits on the roof after it lands: open wings, then folded.
const REST: i64 = 7;
/// Of `REST`, the ticks with the wings still open.
const REST_OPEN: i64 = 2;
/// Ticks between two owls rising, and between two leaving the circle: the way down takes 57
/// ticks and the way home 77, so one owl is well along before the next sets out on it.
const FILE_GAP: i64 = 36;
/// The least clear lap, in 1/65536, wanted on each side of the place where a new owl will
/// meet the circle.
const ROOM: i64 = 65536 / 10;
/// How far along the way down an owl is within a few pixels of the circle, and counts as on
/// it when gaps are measured.
const JOINED: i64 = DOWN - TURN / 8;

/// One wing beat, a tick a step: up from the glide, down through level, and back.
const BEAT: [Wings; 8] = [
    Wings::Raised,
    Wings::Up,
    Wings::Raised,
    Wings::Level,
    Wings::Low,
    Wings::Down,
    Wings::Low,
    Wings::Level,
];
/// The quicker beat of lifting off and of settling.
const HOVER: [Wings; 4] = [Wings::Up, Wings::Level, Wings::Down, Wings::Level];
/// For each step of `HOVER`, the step of `BEAT` that follows it when the owl stops lifting and
/// flies: one wing position on, the same way.
const HOVER_TO_BEAT: [usize; 4] = [2, 4, 6, 0];
/// Ticks after a change of heading that an owl keeps beating: a turn is flown with the wings
/// working, not frozen in a glide, and the length of a beat carries it through the next change.
const TURNING: i64 = 8;

/// What an owl is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// In the lighthouse, not drawn.
    Inside,
    /// Rising through the roof, for this many ticks so far.
    Rising(i64),
    /// Sitting on the roof before leaving.
    Waking(i64),
    /// Lifting off straight up.
    Lifting(i64),
    /// On a leg of the track.
    Flying(Leg),
    /// Coming straight down on to the roof.
    Settling(i64),
    /// Sitting on the roof after landing.
    Resting(i64),
    /// Sinking through the roof.
    Sinking(i64),
}

/// One owl.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bird {
    /// What it is doing.
    stage: Stage,
    /// How far along its leg it is, in 1/65536 radians; on the circle, its angle.
    s: i64,
    /// Whether it has been called home and has not gone in yet.
    called: bool,
    /// Ticks since it rose, which time its wing beats.
    clock: i64,
    /// The step of `BEAT` its wings are at, or `None` while it glides. Kept from leg to leg, so
    /// the wings move one position a tick whatever the owl is doing.
    beat: Option<usize>,
    /// Ticks since its heading last changed.
    steady: i64,
    /// Where it is, in 1/256 picture pixels.
    at: (i64, i64),
    /// The way it faces.
    heading: Heading,
}

/// The owls and the clock that spaces them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flock {
    /// The owls, by slot.
    birds: [Bird; MAX_OWLS],
    /// Ticks stepped so far.
    tick: i64,
    /// The tick at which an owl last began to rise.
    rose: i64,
    /// The tick at which an owl last left the circle for home.
    left: i64,
}

impl Default for Flock {
    fn default() -> Self {
        Flock::new()
    }
}

impl Flock {
    /// A flock with every owl in the lighthouse.
    pub const fn new() -> Flock {
        let bird = Bird {
            stage: Stage::Inside,
            s: 0,
            called: false,
            clock: 0,
            beat: None,
            steady: 0,
            at: (0, 0),
            heading: Heading::S,
        };
        Flock {
            birds: [bird; MAX_OWLS],
            tick: 0,
            rose: -FILE_GAP,
            left: -FILE_GAP,
        }
    }

    /// The stage of each owl, by slot.
    #[cfg(test)]
    pub fn stages(&self) -> [Stage; MAX_OWLS] {
        self.birds.map(|b| b.stage)
    }

    /// How many owls are out of the lighthouse and have not been called home.
    pub fn working(&self) -> usize {
        self.birds
            .iter()
            .filter(|b| b.stage != Stage::Inside && !b.called)
            .count()
    }

    /// How many owls are drawn.
    pub fn out(&self) -> usize {
        self.birds
            .iter()
            .filter(|b| b.stage != Stage::Inside)
            .count()
    }

    /// Moves every owl one tick on the track of `site`, sending owls out or calling them
    /// home until `want` of them are working.
    pub fn step(&mut self, site: &Site, want: usize) {
        self.tick += 1;
        let lap = site.lap();
        let trims = self.trims(&lap);
        let mut may_leave = self.tick - self.left >= FILE_GAP;
        for (slot, (bird, trim)) in (0..).zip(self.birds.iter_mut().zip(trims)) {
            let (was, before) = (bird.stage, bird.at);
            let left = bird.advance(site, trim, may_leave);
            if left {
                may_leave = false;
                self.left = self.tick;
            }
            if let Stage::Flying(leg) = bird.stage {
                let (dx, dy) = (bird.at.0 - before.0, bird.at.1 - before.1);
                let heading = bird.heading;
                // Under a fifth of a pixel says nothing about the way it is going.
                if !left && dx.abs() + dy.abs() > 50 {
                    bird.heading = heading.toward(Heading::of(dx, dy));
                }
                bird.steady = if bird.heading == heading {
                    bird.steady + 1
                } else {
                    0
                };
                bird.flap(was, leg, slot);
            } else {
                bird.heading = Heading::S;
            }
        }
        self.manage(site, &lap, want.min(MAX_OWLS));
    }

    /// The pace of each owl on the circle, out of 256: faster with more room ahead than
    /// behind, slower with less.
    fn trims(&self, lap: &Lap) -> [i64; MAX_OWLS] {
        let shares: Vec<(usize, i64)> = self
            .birds
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.lap_angle().map(|a| (i, lap.share(a))))
            .collect();
        let n = i64::try_from(shares.len()).unwrap_or(1);
        let mut out = [256; MAX_OWLS];
        for &(i, mine) in &shares {
            let gap = |sign: i64| {
                shares
                    .iter()
                    .filter(|o| o.0 != i)
                    .map(|o| (sign * (o.1 - mine)).rem_euclid(65536))
                    .min()
                    .unwrap_or(65536)
            };
            let (ahead, behind) = (gap(1), gap(-1));
            out[i] = 256 + ((ahead - behind) * n * 128 / 65536).clamp(-TRIM, TRIM);
        }
        out
    }

    /// Calls owls home or sends one out so that `want` are working.
    fn manage(&mut self, site: &Site, lap: &Lap, want: usize) {
        let working = self.working();
        if working > want {
            // The owl nearest the gate goes first; one still on its way down goes last.
            let key = |b: &Bird| match b.stage {
                Stage::Flying(Leg::Circle) => (GATE - b.s).rem_euclid(TURN),
                _ => TURN + DOWN - b.s,
            };
            for _ in want..working {
                let next = self
                    .birds
                    .iter_mut()
                    .filter(|b| b.stage != Stage::Inside && !b.called)
                    .min_by_key(|b| key(b));
                if let Some(b) = next {
                    b.called = true;
                }
            }
            return;
        }
        let mut short = want - working;
        // An owl that was called home but is still on the circle stays out instead.
        for b in &mut self.birds {
            if short > 0 && b.called && b.stage == Stage::Flying(Leg::Circle) {
                b.called = false;
                short -= 1;
            }
        }
        if short > 0
            && self.roof_is_free()
            && self.circle_has_room(lap)
            && let Some(b) = self.birds.iter_mut().find(|b| b.stage == Stage::Inside)
        {
            b.stage = Stage::Rising(0);
            b.called = false;
            b.clock = 0;
            b.beat = None;
            b.at = (site.axis * 256, (site.perch + HATCH) * 256);
            self.rose = self.tick;
        }
    }

    /// Whether an owl may rise now: nothing on the roof, nothing about to land on it, and
    /// the last owl to rise far enough ahead.
    fn roof_is_free(&self) -> bool {
        self.tick - self.rose >= FILE_GAP
            && self.birds.iter().all(|b| match b.stage {
                Stage::Inside | Stage::Flying(Leg::Circle) => true,
                Stage::Flying(Leg::Down) => b.s > TURN / 2,
                // With three quarters of the way home to go it lands long after a new owl
                // has left the roof.
                Stage::Flying(Leg::Up) => b.s < UP / 4,
                _ => false,
            })
    }

    /// Whether an owl that rises now will find room where it meets the circle.
    fn circle_has_room(&self, lap: &Lap) -> bool {
        let length = lap.length().max(1);
        // To `JOINED` the way down is 69 px along the path.
        let ticks = HATCH + WAKE + LIFT + 69 * 256 / GLIDE;
        let joins = lap.share(Site::angle(Leg::Down, JOINED));
        self.birds.iter().filter_map(Bird::lap_angle).all(|a| {
            let then = lap.share(a) + ticks * CRUISE * 65536 / length;
            let apart = (then - joins).rem_euclid(65536);
            apart.min(65536 - apart) >= ROOM
        })
    }

    /// Where and how each owl that is out is drawn, with its slot.
    pub fn poses(&self, site: &Site) -> Vec<(usize, Pose)> {
        self.birds
            .iter()
            .enumerate()
            .filter(|(_, b)| b.stage != Stage::Inside)
            .map(|(slot, b)| (slot, b.pose(site)))
            .collect()
    }
}

impl Bird {
    /// The owl's angle on the circle, if it is on it or nearly so.
    fn lap_angle(&self) -> Option<i64> {
        match self.stage {
            Stage::Flying(Leg::Circle) => Some(self.s),
            Stage::Flying(Leg::Down) if self.s >= JOINED => Some(Site::angle(Leg::Down, self.s)),
            _ => None,
        }
    }

    /// Moves the owl one tick; `trim` is its pace on the circle out of 256. Returns whether
    /// it left the circle for home, which it does at the gate when called and `may_leave`.
    fn advance(&mut self, site: &Site, trim: i64, may_leave: bool) -> bool {
        let roof = |rows: i64| (site.axis * 256, (site.perch + rows) * 256);
        self.clock += 1;
        let mut left = false;
        let (stage, at) = match self.stage {
            Stage::Inside => (Stage::Inside, self.at),
            Stage::Rising(n) if n + 1 < HATCH => (Stage::Rising(n + 1), roof(HATCH - n - 1)),
            Stage::Rising(_) => (Stage::Waking(0), roof(0)),
            Stage::Waking(n) if n + 1 < WAKE => (Stage::Waking(n + 1), roof(0)),
            Stage::Waking(_) => (Stage::Lifting(0), roof(-1)),
            Stage::Lifting(n) if n + 2 < LIFT => (Stage::Lifting(n + 1), roof(-n - 2)),
            Stage::Lifting(_) => {
                self.s = 0;
                (Stage::Flying(Leg::Down), site.at(Leg::Down, 0))
            }
            Stage::Flying(Leg::Down) => {
                let pace = if self.s >= JOINED { trim } else { 256 };
                self.s = site.advance(Leg::Down, self.s, GLIDE * pace / 256);
                if self.s >= DOWN {
                    self.s = Site::angle(Leg::Down, self.s).rem_euclid(TURN);
                    (Stage::Flying(Leg::Circle), site.at(Leg::Circle, self.s))
                } else {
                    (self.stage, site.at(Leg::Down, self.s))
                }
            }
            Stage::Flying(Leg::Circle) => {
                let before = self.s;
                self.s = site.advance(Leg::Circle, self.s, CRUISE * trim / 256);
                let passed = before < GATE && self.s >= GATE;
                self.s = self.s.rem_euclid(TURN);
                if self.called && may_leave && passed {
                    left = true;
                    self.s -= GATE;
                    (Stage::Flying(Leg::Up), site.at(Leg::Up, self.s))
                } else {
                    (self.stage, site.at(Leg::Circle, self.s))
                }
            }
            Stage::Flying(Leg::Up) => {
                self.s = site.advance(Leg::Up, self.s, CLIMB);
                if self.s >= UP {
                    (Stage::Settling(0), roof(-LIFT))
                } else {
                    (self.stage, site.at(Leg::Up, self.s))
                }
            }
            Stage::Settling(n) if n + 1 < LIFT => (Stage::Settling(n + 1), roof(n + 1 - LIFT)),
            Stage::Settling(_) => (Stage::Resting(0), roof(0)),
            Stage::Resting(n) if n + 1 < REST => (Stage::Resting(n + 1), roof(0)),
            Stage::Resting(_) => (Stage::Sinking(0), roof(1)),
            Stage::Sinking(n) if n + 1 < HATCH => (Stage::Sinking(n + 1), roof(n + 2)),
            Stage::Sinking(_) => {
                self.called = false;
                (Stage::Inside, self.at)
            }
        };
        self.stage = stage;
        self.at = at;
        left
    }

    /// Moves the wings of the owl in slot `slot`, flying `leg` after `was`, one step. A beat
    /// always runs to its end, and one starts from the glide at the step after the glide's
    /// own position, so the wings never jump; whether the next beat follows is the leg's
    /// rhythm, or that the owl is turning.
    fn flap(&mut self, was: Stage, leg: Leg, slot: i64) {
        // Each owl's clock is set off from the next, so no two beat together.
        let n = self.clock + slot * 11;
        let rhythm = match leg {
            Leg::Up => true,
            // Two beats and a glide of the same length.
            Leg::Circle => n.rem_euclid(32) < 16,
            // A glide down, with one beat now and then to hold the turn.
            Leg::Down => n.rem_euclid(28) < 8,
        };
        let beat = rhythm || self.steady < TURNING;
        self.beat = match (was, self.beat) {
            (Stage::Lifting(_), _) => Some(HOVER_TO_BEAT[hover_step(self.clock - 1)]),
            (_, None) => beat.then_some(1),
            (_, Some(step)) => {
                let next = (step + 1) % BEAT.len();
                (next != 0 || beat).then_some(next)
            }
        };
    }

    /// The wings of the owl now.
    fn wings(&self) -> Wings {
        match self.stage {
            Stage::Flying(_) => self.beat.map_or(Wings::Raised, |s| BEAT[s % BEAT.len()]),
            Stage::Settling(done) if done + 2 >= LIFT => Wings::Up,
            _ => HOVER[hover_step(self.clock)],
        }
    }

    /// Where and how the owl is drawn.
    fn pose(&self, site: &Site) -> Pose {
        let px = |v: i64| i32::try_from((v + 128).div_euclid(256)).unwrap_or(0);
        let flying = Look::Flying(self.heading, self.wings());
        let (look, far, on_roof) = match self.stage {
            Stage::Flying(leg) => (flying, Site::far(leg, self.s), false),
            Stage::Lifting(_) | Stage::Settling(_) => (flying, false, true),
            Stage::Waking(n) if n >= WAKE_FOLDED => (Look::Spread, false, true),
            Stage::Resting(n) if n < REST_OPEN => (Look::Spread, false, true),
            _ => (Look::Perched, false, true),
        };
        Pose {
            at: (px(self.at.0), px(self.at.1)),
            look,
            far,
            // The roof's peak and all below it hide an owl that is on it or passing
            // through it, and the lantern that hangs under one that sits there.
            floor: on_roof.then(|| i32::try_from(site.perch).unwrap_or(0) + 1),
        }
    }
}

/// The step of `HOVER` at tick `clock`.
fn hover_step(clock: i64) -> usize {
    usize::try_from(clock.rem_euclid(4)).unwrap_or(0)
}
