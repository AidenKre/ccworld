//! Tests for the footprint in a sample: how often it is read, and that the time of a program
//! that reads it is not counted as the sampler's own.

use super::*;

/// A rig with a footprint of 7,000 B read every `every` samples, each reading taking `took`
/// microseconds of the clock.
fn with_footprint(every: u64, spawns: bool, took: u64) -> Rig {
    let source = FootprintSource {
        read: Box::new(|| None),
        every,
        spawns,
    };
    let mut r = rig(Options {
        footprint: Some(source),
        ..Options::default()
    });
    // The clock moves by `took` while the footprint is being read.
    let now = Arc::clone(&r.now);
    if let Some(source) = &mut r.sampler.env.footprint {
        source.read = Box::new(move || {
            now.fetch_add(took, Ordering::SeqCst);
            Some(7_000)
        });
    }
    r
}

/// The lines of the rig's run file.
fn lines(r: &Rig) -> Vec<Value> {
    let text = read_text(r.sampler.path());
    text.lines().map(|l| parse(l).unwrap()).collect()
}

/// The number called `name` of `line`.
fn number(line: &Value, name: &str) -> Option<u64> {
    line.get(name).and_then(Value::as_u64)
}

#[test]
fn the_footprint_is_read_every_so_many_samples_and_the_first_line_says_how_often() {
    let mut r = with_footprint(3, true, 40);
    for _ in 0..7 {
        r.sampler.step();
    }
    let lines = lines(&r);
    assert_eq!(number(&lines[0], "footprint_every_s"), Some(3));
    let read: Vec<Option<u64>> = lines[1..].iter().map(|l| number(l, "footprint")).collect();
    let want = Some(7_000);
    assert_eq!(read, [want, None, None, want, None, None, want]);
}

#[test]
fn the_time_of_a_program_reading_it_is_kept_apart_from_the_samplers_own() {
    let run = |spawns| {
        let mut r = with_footprint(1, spawns, 50_000);
        r.sampler.step();
        r.sampler.step();
        let last = lines(&r).pop().unwrap();
        let own = number(&last, "self_wall_us").unwrap();
        (own, number(&last, "self_footprint_wall_total_us").unwrap())
    };
    let (own, apart) = run(true);
    // Two calls, each timed by the one reading of the clock after it.
    assert_eq!(apart, 2 * (50_000 + COST));
    assert!(own < 2_000, "{own}");
    // A file read is the process's own work.
    let (own, apart) = run(false);
    assert_eq!(apart, 0);
    assert!(own > 50_000, "{own}");
}

#[test]
fn a_run_with_no_footprint_says_nothing_of_one() {
    let mut r = rig(Options::default());
    r.sampler.step();
    let text = read_text(r.sampler.path());
    assert!(!text.contains("footprint"), "{text}");
}
