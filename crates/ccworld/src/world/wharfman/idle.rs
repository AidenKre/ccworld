//! What a man does while he stands: now and then he lifts his lantern, stamps his feet or looks
//! round, and at the fire he rubs his hands. The moments are rare and short, and no two men
//! have theirs together, so that the wharves keep still and little is painted.
//!
//! Must not know: where a man stands, which way he is turned, pixels.

use super::sprite::Pose;

#[cfg(test)]
mod tests;

/// How many steps' time lies from one movement to the next: half a minute.
const EVERY: u64 = 75;
/// How many steps after the man of the berth before him a man moves: longer than any movement.
const AFTER: u64 = 17;

/// The step of the clock at which the man of the first berth moves for the first time.
const FIRST: u64 = 40;

/// Holding the lantern up, step by step.
const LIFT: [Pose; 4] = [Pose::Lift; 4];
/// Stamping both feet.
const STAMP: [Pose; 5] = [
    Pose::Stamp(true),
    Pose::Stand,
    Pose::Stamp(false),
    Pose::Stand,
    Pose::Stamp(true),
];
/// Looking round at the viewer.
const LOOK_ROUND: [Pose; 5] = [Pose::Glance; 5];
/// Rubbing the hands at the fire.
const RUB: [Pose; 5] = [Pose::Rub, Pose::Warm, Pose::Rub, Pose::Warm, Pose::Rub];
/// Stamping a foot at the fire.
const FIRE_STAMP: [Pose; 3] = [Pose::WarmStamp, Pose::Warm, Pose::WarmStamp];

/// What the man of `place` does at `step` while he waits with his lantern.
pub fn waiting(step: u64, place: usize) -> Pose {
    moment(step, place, &[&LIFT, &STAMP, &LOOK_ROUND]).unwrap_or(Pose::Stand)
}

/// What the man of `place` does at `step` by the fire.
pub fn warming(step: u64, place: usize) -> Pose {
    moment(step, place, &[&RUB, &FIRE_STAMP]).unwrap_or(Pose::Warm)
}

/// The pose of `step` when one of `moves`, which take turns, falls in it.
fn moment(step: u64, place: usize, moves: &[&[Pose]]) -> Option<Pose> {
    let first = FIRST + AFTER * u64::try_from(place).unwrap_or(0);
    let since = step.saturating_add(EVERY - first % EVERY);
    let turn = usize::try_from(since / EVERY).unwrap_or(0) % moves.len();
    let beat = usize::try_from(since % EVERY).unwrap_or(usize::MAX);
    moves[turn].get(beat).copied()
}
