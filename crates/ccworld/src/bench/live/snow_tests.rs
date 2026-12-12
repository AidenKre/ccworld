//! Tests for the frames a live second draws at each snow level.

use super::*;
use crate::testutil::TempDir;

/// Frames of a one-second run whose settings file holds `snow`.
fn frames_with_snow(snow: &str) -> u64 {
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
    run_live(dir.path(), &spec, Host::default(), None, &mut Vec::new())
        .unwrap()
        .frames
}

#[test]
fn a_live_second_has_five_frames_unless_the_snow_is_fast_and_then_up_to_nine() {
    // Off and light move with the ticks: one frame each, exactly. The fast levels add a snow
    // frame after each tick but the last, which ends the run; the first tick's work can outlast
    // its tick on the real clock, so a frame owed to it may be dropped.
    for snow in ["off", "light"] {
        assert_eq!(frames_with_snow(snow), 5, "{snow}");
    }
    for snow in ["normal", "heavy", "extra"] {
        let frames = frames_with_snow(snow);
        assert!((6..=9).contains(&frames), "{snow}: {frames}");
    }
}
