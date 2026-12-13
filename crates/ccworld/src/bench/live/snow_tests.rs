//! Tests for the frames a live second draws at each snow level, on a made-up clock that only
//! the terminal's waits move, so a slow machine draws what a fast one does.

use std::cell::Cell;
use std::rc::Rc;

use super::*;
use crate::testutil::TempDir;
use ccworld_term::{Frame, Rgb, Style};

/// Where the made-up clock starts, in milliseconds.
const START_MS: u64 = 1_700_000_000_000;

/// Time that moves only when the terminal waits: by the whole wait, and by `late(n)`
/// milliseconds more on wait `n`. Wait 1, before the first tick, has no length.
fn made_up_pace(late: fn(u32) -> u64) -> Pace {
    let now = Rc::new(Cell::new(START_MS));
    let clock = Rc::clone(&now);
    let reads = Cell::new(0);
    let mut waits = 0;
    Pace {
        clock: Box::new(move || {
            reads.set(reads.get() + 1);
            // A loop whose waits move nothing would otherwise spin until the test is killed.
            assert!(reads.get() < 1_000, "the loop spins without ticking");
            clock.get()
        }),
        wait: Box::new(move |timeout, _| {
            waits += 1;
            let ms = u64::try_from(timeout.as_millis()).unwrap();
            now.set(now.get() + ms + late(waits));
        }),
    }
}

/// Frames of a one-second run whose settings file holds `snow`, on [`made_up_pace`].
fn frames_with_snow(snow: &str, late: fn(u32) -> u64) -> u64 {
    let dir = TempDir::new("live-snow");
    let paths = paths_of(dir.path());
    let file = paths.prefs_file();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, format!("{{\"snow\":\"{snow}\"}}")).unwrap();
    let spec = LiveSpec {
        secs: 1,
        sessions: 1,
        transcript_bytes: 1 << 10,
        busy: false,
        ..LiveSpec::default()
    };
    let (pace, host) = (made_up_pace(late), Host::default());
    run_live_on(pace, dir.path(), &spec, host, None, &mut Vec::new())
        .unwrap()
        .frames
}

#[test]
fn a_live_second_has_five_frames_or_nine_when_the_snow_is_fast() {
    // Off and light move with the ticks: one frame each. The fast levels add a snow frame
    // after each tick but the last, which ends the run.
    for snow in ["off", "light"] {
        assert_eq!(frames_with_snow(snow, |_| 0), 5, "{snow}");
    }
    for snow in ["normal", "heavy", "extra"] {
        assert_eq!(frames_with_snow(snow, |_| 0), 9, "{snow}");
    }
}

#[test]
fn a_late_wait_in_a_live_second_drops_only_the_snow_frame_it_owes() {
    // The wait for the first snow frame overruns by 150 ms and ends after the next tick fell
    // due: that tick is drawn, the frame owed before it is not, and the later ones are.
    for snow in ["normal", "heavy", "extra"] {
        let frames = frames_with_snow(snow, |wait| if wait == 2 { 150 } else { 0 });
        assert_eq!(frames, 8, "{snow}");
    }
}

#[test]
fn slow_ticks_in_a_live_second_drop_every_snow_frame_and_no_tick_frame() {
    // Every wait overruns by 150 ms, so each tick is drawn 150 ms after it fell due and the
    // next one falls due before the snow frame it owes.
    for snow in ["off", "light", "normal", "heavy", "extra"] {
        assert_eq!(frames_with_snow(snow, |_| 150), 5, "{snow}");
    }
}

#[test]
fn null_terminal_diffs_each_frame_against_the_one_before_it() {
    let glyph = |ch| {
        let style = Style {
            fg: Rgb::new(9, 9, 9),
            bg: Rgb::new(0, 0, 0),
            bold: false,
        };
        Frame::new(6, 3, ccworld_term::Cell::Glyph { ch, style })
    };
    let (a, b) = (glyph('a'), glyph('b'));
    let caps = Caps { text_scale: true };
    let (mut ab, mut ba, mut bb) = (Vec::new(), Vec::new(), Vec::new());
    diff(Some(&a), &b, caps, &mut ab);
    diff(Some(&b), &a, caps, &mut ba);
    diff(Some(&b), &b, caps, &mut bb);
    let mut t = NullTerminal::new(6, 3);
    for shown in [&a, &b, &b, &a] {
        t.present(shown).unwrap();
    }
    assert_eq!(
        &t.per_frame[1..],
        [ab.len(), bb.len(), ba.len()].map(|n| n as u64)
    );
    assert_ne!(ab.len(), bb.len());
}
