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
fn a_live_second_has_five_frames_unless_the_snow_is_fast_and_then_eight_or_nine() {
    // Off and light move with the ticks: one frame each, exactly. The fast levels add a snow
    // frame after each tick but the last, which ends the run: 9. The first tick builds the whole
    // scene and outlasts its own tick, so the frame owed to it is dropped: 8 in 15 of 15 runs of
    // the test build. A second dropped frame (7) is a real loss and fails.
    for snow in ["off", "light"] {
        assert_eq!(frames_with_snow(snow), 5, "{snow}");
    }
    for snow in ["normal", "heavy", "extra"] {
        let frames = frames_with_snow(snow);
        assert!((8..=9).contains(&frames), "{snow}: {frames}");
    }
}
