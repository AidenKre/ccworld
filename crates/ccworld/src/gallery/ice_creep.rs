//! Gallery entry for the sea ice growing in when ccworld opens: an open harbour at the start,
//! then the 5-hour usage reads 99% and the ice closes in from the edges to the steady picture.
//!
//! Must not know: how the growth is timed, only the screens a composer that creeps in gives.

use super::ice_full::fleet;
use super::{Entry, RgbFrame, raster};
use crate::prefs::{ICE_START_DEFAULT, SeaIce};
use crate::ui::compose::{ComposeInput, Composer};
use crate::ui::text::LocalTime;
use crate::world::ice::GROW_MS;

/// Frames per second: the main loop's rate.
const FPS: u16 = 5;
/// The clock the story starts from, in milliseconds.
const NOW_MS: u64 = 1_700_006_400_000;
/// Frames before the usage is read, while the fleet sails in to its berths.
const OPEN_FRAMES: u64 = 30;
/// The usage the story reads, in percent of the 5-hour limit.
const USED: u32 = 99;
/// Frames the growth lasts.
const GROW_FRAMES: u64 = GROW_MS * FPS as u64 / 1000;
/// Frames the grown ice is held at the end: two seconds.
const HOLD_FRAMES: u64 = 10;
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 8);

/// This module's entries.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "ice-creeps-in",
        title: "Ice creeps in at start-up",
        what_it_shows: "The whole 136 x 40 screen as ccworld opens with the 5-hour usage at \
            99% and the ice starting at the default 75%. The fleet lies in an open harbour, \
            then the ice grows in from nothing over four seconds, in the ten steps in which a thaw \
            melts it, and is held for two.",
        check: &[
            "the first frames show the open sea, with no ice at all",
            "the ice closes in from the edges of the sea, a step at a time, never going back",
            "the open water stays one rounded pool round the island while it shrinks",
            "after four seconds nothing changes but the sea, the snow and the ships",
            "ships, labels and the lighthouse stay readable on the growing ice",
        ],
        fps: FPS,
        scale: 1,
        frames: opening,
    }]
}

/// The harbour for `OPEN_FRAMES` with no usage, then the 99% read, `GROW_FRAMES` of growth and
/// the hold, from a composer that creeps in as the app's does. The last open frame starts the
/// recording.
fn opening() -> Vec<RgbFrame> {
    let mut composer = Composer::new().creeping();
    let (open, read) = (fleet(0), fleet(USED));
    let mut out = Vec::new();
    for i in 0..OPEN_FRAMES + GROW_FRAMES + HOLD_FRAMES {
        let view = if i < OPEN_FRAMES { &open } else { &read };
        let t_ms = i * 1000 / u64::from(FPS);
        let input = ComposeInput {
            view,
            selected: None,
            rename: None,
            notices: &[],
            now_ms: NOW_MS + t_ms,
            local: LocalTime::utc(),
            t_ms,
            sea_ice: SeaIce::FiveHour,
            ice_start: ICE_START_DEFAULT,
        };
        let frame = composer.compose(&input, 136, 40);
        if i + 1 >= OPEN_FRAMES {
            out.push(raster(&frame, CELL.0, CELL.1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{GROW_FRAMES, HOLD_FRAMES, opening};

    #[test]
    fn the_story_is_an_open_frame_then_the_growth_and_the_hold_of_the_whole_screen() {
        let frames = opening();
        let n = usize::try_from(1 + GROW_FRAMES + HOLD_FRAMES).unwrap_or(0);
        assert_eq!(frames.len(), n);
        assert_eq!((frames[0].width, frames[0].height), (136 * 6, 40 * 8));
        let last = usize::try_from(GROW_FRAMES).unwrap_or(0) + 1;
        assert!(
            frames[..=last].windows(2).all(|w| w[0] != w[1]),
            "it moves every frame"
        );
        assert!(
            frames[0] != frames[last],
            "the harbour is frozen over by the end"
        );
    }
}
