//! Tests that a flake on the ground is left alone until it can be in the air again, and that
//! leaving it alone changes nothing anyone sees.

use super::fall::height;
use super::*;

/// Flakes that are asleep.
fn sleepers(snow: &Snowfall) -> usize {
    snow.flakes.iter().filter(|f| f.frame < NEVER).count()
}

/// Wakes every flake, so the next walk visits all of them as every walk once did.
fn wake_all(snow: &mut Snowfall) {
    snow.flakes.iter_mut().for_each(Flake::wake);
}

/// A flake of the near end of the middle depth, 30 rows into its fall, of a picture 100 rows
/// deep that it lands in at row 40.
fn lander() -> Flake {
    Flake {
        x0: 10,
        y0: 30 * 65536,
        fall: 2 * 65536,
        carry: 0,
        land: (TOP + 40) * 65536,
        alpha: 200,
        instants: 1,
        depth: 1,
        frame: NEVER,
        offsets: [0; WINDOW],
        step: NEVER,
        leans: [0; 3],
        seen: Seen::default(),
    }
}

#[test]
fn the_frame_a_flake_wraps_at_is_the_first_one_that_draws_it_from_the_top() {
    let mut f = lander();
    // 2 rows a second is 0.2 a frame: row 100 is reached at the 350th frame.
    assert_eq!(next_wrap_frame(&f, 100, 45), 350);
    assert_eq!(height(&f, 349) >> 16, 99);
    assert_eq!(height(&f, 350) >> 16, 100);
    // Wrapping is at the end of the block of rows the flake is in, whatever the start.
    f.y0 = 5 * 65536 + 123;
    let wake = next_wrap_frame(&f, 100, 5);
    assert_eq!(height(&f, wake - 1) >> 16, 99);
    assert_eq!(height(&f, wake) >> 16, 100);
    assert_eq!(next_wrap_frame(&f, 100, 105), wake + 500);
}

#[test]
fn a_flake_that_has_landed_sleeps_until_it_wraps() {
    let view = view();
    let mut snow = Snowfall::new(&view, Snow::Normal);
    snow.flakes = vec![lander()];
    let rows = snow.rows;
    let mut seen = 0;
    snow.walk(0, |_, _| seen += 1);
    assert_eq!((seen, sleepers(&snow)), (1, 0));
    // Row 40 is reached after 5 seconds, and it lands there.
    let landed = 50u64;
    snow.walk(landed * 100, |_, drawn| assert_eq!(drawn, None));
    assert_eq!(sleepers(&snow), 1);
    let wake = NEVER - snow.flakes[0].frame;
    assert_eq!(wake, next_wrap_frame(&lander(), rows, 40));
    let wake = u64::try_from(wake).unwrap();
    for frame in [landed + 1, landed + 100, wake - 1] {
        snow.walk(frame * 100, |_, _| panic!("visited at {frame}"));
    }
    snow.walk(wake * 100, |_, drawn| {
        assert_eq!(drawn.map(|d| d.y), Some(TOP));
    });
    assert_eq!(sleepers(&snow), 0);
}

#[test]
fn a_flake_asleep_is_woken_by_a_walk_of_an_earlier_time() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    snow.flakes = vec![lander()];
    snow.walk(5_000, |_, _| {});
    assert_eq!(sleepers(&snow), 1);
    let mut seen = Vec::new();
    snow.walk(4_900, |_, drawn| seen.push(drawn.map(|d| d.y)));
    assert_eq!(seen, [Some(TOP + 39)]);
    assert_eq!(sleepers(&snow), 0);
    snow.walk(4_900, |_, _| {});
    snow.walk(5_000, |_, _| {});
    assert_eq!(sleepers(&snow), 1);
}

#[test]
fn a_flake_still_drawn_in_the_last_paint_is_not_put_to_sleep_by_an_unlogged_walk() {
    let view = view();
    let mut snow = Snowfall::new(&view, Snow::Normal);
    snow.flakes = vec![lander()];
    let (mut canvas, mut log) = laid(&mut snow, 4_900);
    assert_ne!(snow.flakes[0].seen, Seen::default());
    snow.each(5_000, |_| panic!("it has landed"));
    assert_eq!(sleepers(&snow), 0);
    let mut moved = Vec::new();
    assert!(snow.repaint_logged(&mut canvas, 5_000, &mut log, &mut |x, y| moved.push((x, y))));
    assert_eq!(moved.len(), 1);
    assert_eq!(snow.flakes[0].seen, Seen::default());
    assert_eq!(sleepers(&snow), 1);
}

#[test]
fn sleeping_changes_nothing_in_the_picture_the_log_or_what_was_said_to_move() {
    let view = view();
    let mut kept = Snowfall::new(&view, Snow::Heavy);
    let mut every = Snowfall::new(&view, Snow::Heavy);
    let (mut canvas, mut log) = laid(&mut kept, 0);
    let (mut want, mut want_log) = laid(&mut every, 0);
    let mut most = 0;
    let mut waking = 0;
    let times = (1..260).map(|i| i * 1_300).chain([
        90_000,
        1_000,
        300_000,
        (1 << 40) + 5_000,
        4_000,
        (1 << 40) - 100,
    ]);
    for t in times {
        wake_all(&mut every);
        let asleep = sleepers(&kept);
        assert_eq!(at(&mut kept, t), at(&mut every, t), "each at {t}");
        let (mut said, mut want_said) = (Vec::new(), Vec::new());
        assert!(kept.repaint_logged(&mut canvas, t, &mut log, &mut |x, y| said.push((x, y))));
        wake_all(&mut every);
        assert!(
            every.repaint_logged(&mut want, t, &mut want_log, &mut |x, y| {
                want_said.push((x, y));
            })
        );
        assert_eq!(said, want_said, "moved at {t}");
        assert_eq!(canvas, want, "picture at {t}");
        assert_eq!(log, want_log, "log at {t}");
        most = most.max(asleep);
        waking += usize::from(sleepers(&kept) < asleep);
    }
    assert!(most > 300, "{most} of {} asleep at most", kept.flakes.len());
    assert!(waking > 5, "{waking} walks that woke flakes");
}

#[test]
fn a_flake_asleep_is_not_visited_by_a_walk_before_it_wraps() {
    let mut snow = Snowfall::new(&view(), Snow::Normal);
    snow.walk(60_000, |_, _| {});
    let asleep = sleepers(&snow);
    assert!(asleep > 300, "{asleep}");
    let mut visited = 0;
    snow.walk(60_100, |_, _| visited += 1);
    assert!(visited + asleep >= snow.flakes.len());
    assert!(visited < snow.flakes.len() - asleep / 2, "{visited}");
}
