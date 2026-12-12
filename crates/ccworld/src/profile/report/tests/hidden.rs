//! Tests that a report splits the time the picture was drawn from the time it was hidden, on
//! a hand-written run, and that a run written before hidden ticks were counted reads as drawn.

use super::*;

/// Six seconds: four drawn at 4% CPU and 20 MB, then two hidden at 1% CPU and 10 MB with no
/// frames. The footprint is read every second sample.
fn mixed() -> Vec<String> {
    seconds(100, 6, |s, i| {
        let hidden = i > 4;
        s.cpu = Some((if hidden { 100 } else { 400 }, 1));
        s.rss = Some(if hidden { 10_000_000 } else { 20_000_000 });
        s.frames = if hidden { 0 } else { 5 };
        s.hidden = Some(if hidden { 5 } else { 0 });
        s.fmean = if hidden { 0 } else { 600 };
        s.bytes = if hidden { 0 } else { 3000 };
        s.footprint = (i % 2 == 0).then_some(if hidden { 10_000_000 } else { 20_000_000 });
    })
}

#[test]
fn the_report_splits_drawn_time_from_hidden_time() {
    let dir = TempDir::new("report-hidden");
    write_run(&dir, 100, &mixed());
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    let [drawn, hidden] = &report.visibility;
    assert_eq!((drawn.time_ms, hidden.time_ms), (4000, 2000));
    assert_eq!((drawn.cpu_mean, hidden.cpu_mean), (Some(400), Some(100)));
    assert_eq!(
        (drawn.rss_mean, hidden.rss_mean),
        (Some(20_000_000), Some(10_000_000))
    );
    assert_eq!(
        (drawn.footprint_mean, drawn.footprint_p99),
        (Some(20_000_000), Some(20_000_000))
    );
    assert_eq!(
        (hidden.footprint_mean, hidden.footprint_median),
        (Some(10_000_000), Some(10_000_000))
    );
    assert_eq!(
        (drawn.frame_mean_us, hidden.frame_mean_us),
        (Some(600), None)
    );
    assert_eq!(
        (drawn.bytes_per_frame, hidden.bytes_per_frame),
        (Some(600), None)
    );
    // The whole run still averages the two, which is what the split is there to avoid.
    assert_eq!(report.all.cpu_mean, Some(300));
    assert_eq!(report.all.footprint_mean, Some(16_666_667));
    assert_eq!(report.all.time_ms, 6000);
}

#[test]
fn the_text_says_how_long_it_was_hidden_and_sets_drawn_beside_hidden() {
    let dir = TempDir::new("report-hidden-text");
    write_run(&dir, 100, &mixed());
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    let text = render::text(&report);
    let lines: Vec<String> = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let at = lines
        .iter()
        .position(|l| l.starts_with("2 s hidden"))
        .unwrap_or_else(|| panic!("{text}"));
    assert_eq!(
        lines[at],
        "2 s hidden (0h 00m 02s of 0h 00m 06s): nothing was composed or drawn then (decision 0099), so that time has CPU and memory but no frames. The figures above and in the tables further down cover all of it, hidden time included; the drawn row below is for the time the picture was in sight."
    );
    let notes = lines
        .iter()
        .position(|l| l.starts_with("Footprint is as measured"))
        .unwrap();
    assert_eq!(
        at,
        notes + 2,
        "directly under the notes of the budget table"
    );
    assert_eq!(
        lines[at + 2],
        "By whether the picture was drawn (CPU and RSS without the profiler)"
    );
    assert_eq!(
        lines[at + 3],
        "time CPU mean CPU p95 RSS mean footprint mean footprint median footprint p99 frame mean per frame per second"
    );
    assert_eq!(
        lines[at + 4],
        "drawn 0h 00m 04s 4.00% 4.00% 20.00 MB 20.00 MB 20.00 MB 20.00 MB 600 us 600 B 3000 B/s"
    );
    assert_eq!(
        lines[at + 5],
        "hidden (nothing composed or drawn) 0h 00m 02s 1.00% 1.00% 10.00 MB 10.00 MB 10.00 MB 10.00 MB - - 0 B/s"
    );
}

#[test]
fn a_run_without_hidden_ticks_reads_as_drawn_throughout() {
    let dir = TempDir::new("report-hidden-old");
    write_run(&dir, 100, &seconds(100, 3, |s, _| s.cpu = Some((200, 1))));
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!(report.visibility[0].time_ms, 3000);
    assert_eq!(report.visibility[1], figures::Stats::default());
    assert_eq!(report.visibility[0].cpu_mean, Some(200));
    let text = render::text(&report);
    assert!(
        text.contains("\n0 s hidden: the picture was drawn the whole 0h 00m 03s covered.\n"),
        "{text}"
    );
    assert!(!text.contains("By whether the picture was drawn"), "{text}");
}

#[test]
fn a_run_with_hidden_samples_in_a_second_run_adds_up_across_runs() {
    let dir = TempDir::new("report-hidden-runs");
    write_run(&dir, 100, &mixed());
    write_run(&dir, 200, &seconds(200, 2, |s, _| s.cpu = Some((200, 1))));
    let report = build(&profile_dir(&dir), Select::All, 0).unwrap();
    assert_eq!(
        (report.visibility[0].time_ms, report.visibility[1].time_ms),
        (6000, 2000)
    );
}
