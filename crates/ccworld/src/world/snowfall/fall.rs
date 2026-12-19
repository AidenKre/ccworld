//! Where a flake is in its fall, by the clock alone: how far it has dropped, which instant of
//! its fall that is, and when it next wraps to the top.
//!
//! Must not know: the wind, what is drawn, what is kept between frames.

use super::{FRAME_MS, Flake, ONE};

/// The first frame at which `f`, at row `row` of its fall, has fallen past the end of the
/// rows it is in and is drawn from the top again.
pub(super) fn next_wrap_frame(f: &Flake, rows: i64, row: i64) -> i64 {
    let to_go = (row.div_euclid(rows) + 1) * rows * ONE - i64::from(f.y0);
    // The first `at` for which `height` reaches `to_go`, which `height` rounds down.
    let per_frame = (i64::from(f.fall) * FRAME_MS.cast_signed()).max(1);
    (to_go * 1000 + per_frame - 1) / per_frame
}

/// The instant of its fall `f` is at in frame `at`: `instants` of them to a row.
pub(super) fn rows_fallen(f: &Flake, at: i64) -> i64 {
    (height(f, at) * i64::from(f.instants)) >> 16
}

/// Rows `f` is below its start at frame `at`, in fixed point.
pub(super) fn height(f: &Flake, at: i64) -> i64 {
    i64::from(f.y0) + i64::from(f.fall) * at * FRAME_MS.cast_signed() / 1000
}
