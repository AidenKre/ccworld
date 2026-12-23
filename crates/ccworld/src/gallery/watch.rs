//! The gallery entry for the watch: a full night, the row moved, a quiet night and a machine
//! with no logbook yet.
//!
//! Must not know: how the frames become a GIF, how what happened is worked out.

use ccworld_term::{Cell, Frame, Key, Style};

use super::{Entry, Rgb, RgbFrame, raster};
use crate::model::types::{Activity, BlockReason};
use crate::tokens::Label;
use crate::ui::text::LocalTime;
use crate::ui::watch::{Happened, LimitHit, Story, Totals, WatchScreen, WatchView, What};

/// Window size of every frame, in cells: the smallest the picture is drawn in.
const SIZE: (u16, u16) = (136, 40);
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 9);
/// The coarse picture's sea.
const SEA: Rgb = Rgb::new(10, 24, 44);
/// The text standing in for the picture.
const INK: Rgb = Rgb::new(120, 150, 190);
/// The time of every reading: Fri 2026-01-02 06:00 UTC.
const NOW_MS: u64 = 1_767_333_600_000;
const MIN: u64 = 60_000;

/// The sessions of the night: id, name, folder, what it does now (`None` once ended), minutes
/// waited, its latest event and how many minutes before now that was.
type Told = (
    &'static str,
    &'static str,
    &'static str,
    Option<Doing>,
    u64,
    What,
    u64,
);

/// What a session does at the time of the picture.
#[derive(Clone, Copy)]
enum Doing {
    Asks,
    Done,
    Works,
}

const NIGHT: [Told; 6] = [
    (
        "s1",
        "api-server",
        "web",
        Some(Doing::Asks),
        170,
        What::Waiting,
        320,
    ),
    (
        "s2",
        "docs",
        "docs",
        Some(Doing::Works),
        55,
        What::Waited,
        420,
    ),
    ("s3", "migrate-db", "infra", None, 20, What::Left, 20),
    (
        "s4",
        "fix-ci",
        "tools",
        Some(Doing::Done),
        0,
        What::Finished,
        58,
    ),
    (
        "s5",
        "",
        "keeper",
        Some(Doing::Done),
        0,
        What::Finished,
        110,
    ),
    (
        "s6",
        "release-notes",
        "site",
        Some(Doing::Works),
        0,
        What::Finished,
        379,
    ),
];

/// The entry of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![Entry {
        name: "watch",
        title: "The watch",
        what_it_shows: "The watch opening over a frame after a full night, the row moving \
            down twice, the same box after a quiet night and before there is a logbook, and \
            closing.",
        check: &[
            "the first line sums the night, and the lines under it name the gap and the plan limit",
            "the columns line up under their headers and the times of the day before have a weekday",
            "the waiting row stands out, an ended session is quiet, the chosen row has a marker",
            "the quiet night says nothing happened and has no header",
            "with no logbook the box says so and keeps its keys line",
        ],
        fps: 1,
        scale: 1,
        frames,
    }]
}

/// A frame with a few lines of text standing in for the real picture.
fn behind() -> Frame {
    let sea = Style {
        fg: INK,
        bg: SEA,
        bold: false,
    };
    let blank = Cell::Glyph {
        ch: ' ',
        style: sea,
    };
    let mut f = Frame::new(SIZE.0, SIZE.1, blank);
    for row in 0..SIZE.1 {
        let text = format!("api-server  working  {row:>2}  {}", "~ ".repeat(70));
        for (col, ch) in (0..SIZE.0).zip(text.chars()) {
            f.set(col, row, Cell::Glyph { ch, style: sea });
        }
    }
    f
}

/// A night on which much happened: ccworld closed for a while and the plan limit hit.
fn full_night() -> Story {
    let ago = |minutes: u64| NOW_MS - minutes * MIN;
    Story {
        span_h: 12,
        now_ms: NOW_MS,
        known_from_ms: None,
        gaps: vec![(ago(290), ago(140))],
        limits: vec![LimitHit {
            at_ms: ago(310),
            resets_at_s: Some(ago(60) / 1000),
        }],
        rows: NIGHT
            .iter()
            .map(|&(id, _, _, _, waited, latest, at)| Happened {
                id: id.to_owned(),
                waited_ms: waited * MIN,
                latest,
                at_ms: ago(at),
            })
            .collect(),
        totals: Totals {
            finished: 3,
            waited: 3,
            waited_ms: 245 * MIN,
            failed: 1,
            limited: 0,
        },
    }
}

/// A night with nothing to tell.
fn quiet_night() -> Story {
    Story {
        span_h: 12,
        now_ms: NOW_MS,
        ..Story::default()
    }
}

/// Who session `id` is and what it does.
fn session(id: &str) -> (Label, Option<Activity>) {
    let Some(&(_, name, folder, doing, ..)) = NIGHT.iter().find(|s| s.0 == id) else {
        return (Label::default(), None);
    };
    let label = Label {
        name: name.to_owned(),
        folder: folder.to_owned(),
        keeper: folder == "keeper",
    };
    let activity = doing.map(|doing| match doing {
        Doing::Asks => Activity::Blocked {
            reason: BlockReason::Permission {
                tool: "Bash".to_owned(),
            },
            since_ms: NOW_MS,
        },
        Doing::Done => Activity::Done { since_ms: NOW_MS },
        Doing::Works => Activity::Working,
    });
    (label, activity)
}

/// `screen` telling `story` over the background, or the background alone.
fn shot(screen: Option<&mut WatchScreen>, story: Option<&Story>) -> RgbFrame {
    let mut f = behind();
    if let Some(screen) = screen {
        let view = WatchView {
            story,
            session: &session,
            local: LocalTime::utc(),
        };
        screen.draw(&mut f, &view);
    }
    raster(&f, CELL.0, CELL.1)
}

/// Before, the full night, two rows down, a quiet night, no logbook, closed.
fn frames() -> Vec<RgbFrame> {
    let mut screen = WatchScreen::open();
    let night = full_night();
    let mut out = vec![shot(None, None), shot(Some(&mut screen), Some(&night))];
    for _ in 0..2 {
        screen.key(Key::Char('j'), &night.rows);
        out.push(shot(Some(&mut screen), Some(&night)));
    }
    out.push(shot(Some(&mut screen), Some(&quiet_night())));
    out.push(shot(Some(&mut screen), None));
    screen.key(Key::Esc, &[]);
    out.push(shot(None, None));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_story_opens_moves_changes_night_and_closes_cleanly() {
        let f = frames();
        assert_eq!(f.len(), 7);
        assert_eq!(f[0], f[6], "closing leaves the picture as it was");
        for pair in f[..7].windows(2) {
            assert_ne!(pair[0], pair[1], "every step changes the picture");
        }
    }

    #[test]
    fn the_nights_totals_are_the_sums_of_its_rows() {
        let night = full_night();
        let waited: u64 = night.rows.iter().map(|r| r.waited_ms).sum();
        assert_eq!(night.totals.waited_ms, waited);
        assert_eq!(night.rows.len(), 6);
        assert_eq!(session("nobody"), (Label::default(), None));
    }
}
