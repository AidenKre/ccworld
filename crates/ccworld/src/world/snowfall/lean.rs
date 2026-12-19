//! How far the eddies and the big gusts push a flake sideways: the lean it has at each instant
//! of its fall and the columns it is off its own in a frame.
//!
//! Must not know: what is drawn, when a flake sleeps.

use super::Flake;
use super::fall::{height, rows_fallen};
use super::wind::{BigGusts, ONE, Wind, times};

/// The eddies' hold on `f` at the instant `step` of its fall, read where and when it was
/// there.
pub(super) fn lean(f: &Flake, wind: &mut Wind, rows: i64, step: i64) -> i32 {
    let reached = step * ONE / i64::from(f.instants);
    let t_ms = (reached - i64::from(f.y0)) * 1000 / i64::from(f.fall);
    let y = reached.rem_euclid(rows * ONE);
    let held = wind.held(i64::from(f.x0) * ONE, y, t_ms);
    i32::try_from(times(i64::from(f.carry), held)).unwrap_or(0)
}

/// Columns `f` is off its own in frame `at`. The eddies' lean is the middle one of those at
/// its last, this and next instant, and it is rounded with the big gust's, so that the two
/// never tick in one frame and make a two-pixel step.
pub(super) fn offset(f: &mut Flake, wind: &mut Wind, rows: i64, at: i64, big: &BigGusts) -> i8 {
    let step = rows_fallen(f, at);
    if step != f.step {
        f.leans = if step == f.step + 1 {
            [f.leans[1], f.leans[2], lean(f, wind, rows, step + 1)]
        } else {
            [-1, 0, 1].map(|d| lean(f, wind, rows, step + d))
        };
        f.step = step;
    }
    let [a, b, c] = f.leans;
    let eddy = i64::from(a.max(b).min(a.min(b).max(c)));
    // The height wraps exactly when the drawn flake does.
    let wraps = step.div_euclid(i64::from(f.instants)).div_euclid(rows);
    let high = height(f, at) - wraps * rows * ONE;
    let held = eddy + times(i64::from(f.carry), big.held(i64::from(f.x0) * ONE, high));
    let columns = (held.abs() + ONE / 2) / ONE * held.signum();
    i8::try_from(columns.clamp(-127, 127)).unwrap_or(0)
}
