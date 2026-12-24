//! Tests for what `last_present` reports.

use super::{glyph, started};
use crate::diff::diff;
use crate::{Caps, Frame, PresentStats, Terminal};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::Duration;

#[test]
fn a_new_terminal_has_written_nothing() {
    let (kitty, _out, _tx) = started();
    assert_eq!(kitty.last_present(), PresentStats::default());
}

#[test]
fn last_present_counts_the_bytes_and_the_cells_of_the_diff() {
    let (mut kitty, out, _tx) = started();
    let first = Frame::new(4, 2, glyph('~'));
    kitty.present(&first).unwrap();
    let mut want = Vec::new();
    let cells = diff(None, &first, Caps { text_scale: true }, &mut want);
    assert_eq!(cells, 8);
    let stats = PresentStats {
        bytes: want.len() as u64,
        cells: 8,
    };
    assert_eq!(kitty.last_present(), stats);

    let mut next = first.clone();
    assert!(next.set(2, 1, glyph('A')));
    let before = out.len();
    kitty.present(&next).unwrap();
    let written = (out.len() - before) as u64;
    assert_eq!(
        kitty.last_present(),
        PresentStats {
            bytes: written,
            cells: 1
        }
    );
}

#[test]
fn an_unchanged_frame_writes_nothing_and_says_so() {
    let (mut kitty, _out, _tx) = started();
    let frame = Frame::new(4, 2, glyph('~'));
    kitty.present(&frame).unwrap();
    kitty.present(&frame).unwrap();
    assert_eq!(kitty.last_present(), PresentStats::default());
}

#[test]
fn a_frame_shown_by_its_touched_cells_writes_what_the_whole_frame_would_and_is_remembered() {
    let (mut kitty, out, _tx) = started();
    let first = Frame::new(4, 2, glyph('~'));
    kitty.present(&first).unwrap();
    let mut next = first.clone();
    next.set(2, 1, glyph('A'));
    let before = out.bytes();
    kitty.present_touched(&next, &[(2, 1)]).unwrap();
    let written = out.bytes()[before.len()..].to_vec();
    let mut want = Vec::new();
    diff(Some(&first), &next, Caps { text_scale: true }, &mut want);
    assert_eq!(written, want);
    assert_eq!(
        kitty.last_present(),
        PresentStats {
            bytes: want.len() as u64,
            cells: 1
        }
    );
    // What was shown is what the next frame is compared with.
    kitty.present(&next).unwrap();
    assert_eq!(kitty.last_present(), PresentStats::default());
}

#[test]
fn each_write_from_when_it_is_asked_is_timed_on_the_thread_that_makes_it() {
    let (mut kitty, _out, _tx) = started();
    let (told, times) = mpsc::channel();
    let told = Mutex::new(told);
    kitty.time_writes(Box::new(move |took| {
        let name = thread::current().name().map(str::to_string);
        told.lock().unwrap().send((took, name)).unwrap();
    }));
    // The start was written before anybody asked.
    assert!(times.try_recv().is_err());
    kitty.present(&Frame::new(4, 2, glyph('~'))).unwrap();
    let (took, name) = times.try_recv().unwrap();
    assert_eq!(name.as_deref(), Some("ccworld-tty"));
    assert!(took < Duration::from_secs(10), "{took:?}");
    assert!(times.try_recv().is_err());
}
