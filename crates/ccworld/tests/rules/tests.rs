//! Each rule fails on a small bad input built by hand and passes on a good one.

use ccworld_term::Notification;
use ccworld_term::notify::notification_bytes;
use ccworld_term::tty::{ENTER, LEAVE};

use super::flow::{WINDOW, settle_ms};
use super::{Known, State, Tick, Watch};

const COLS: u16 = 60;
const ROWS: u16 = 12;
/// Milliseconds between ticks, as the app ticks.
pub(super) const TICK_MS: u64 = 200;
/// The panel's title row on the screen above.
const PANEL: u16 = ROWS - 3;

/// A pen, so that text may follow.
pub(super) const PEN: &str = "\x1b[22;38;2;1;2;3;48;2;4;5;6m";

/// Bytes that put each text at the start of its row.
pub(super) fn paint(rows: &[(u16, &str)]) -> Vec<u8> {
    let moves: Vec<String> = rows
        .iter()
        .map(|(row, text)| format!("\x1b[{};1H{text}", row + 1))
        .collect();
    format!("{PEN}{}", moves.concat()).into_bytes()
}

pub(super) fn known(state: State) -> Known {
    Known::sure("harbour", state, true)
}

/// The panel's three rows, whole: a line across each.
fn frame() -> Vec<u8> {
    let line = "─".repeat(COLS.into());
    paint(&[(PANEL, &line), (PANEL + 1, &line), (PANEL + 2, &line)])
}

/// A watch that has seen the panel drawn and nothing else.
fn watch() -> Watch {
    let mut w = Watch::new(COLS, ROWS, TICK_MS);
    let writes = [frame()];
    let tick = Tick {
        writes: &writes,
        known: None,
        event: false,
        sizes: (0, 0, 0, 0, 0),
    };
    w.check(&tick).unwrap();
    w
}

/// Plays `ENTER`, a whole panel and then `writes` on a fresh watch and checks them against
/// `known`.
pub(super) fn run(writes: &[Vec<u8>], known: Option<&[Known]>) -> Result<(), String> {
    let mut w = Watch::new(COLS, ROWS, TICK_MS);
    let mut all = vec![ENTER.to_vec(), frame()];
    all.extend_from_slice(writes);
    w.check(&Tick {
        writes: &all,
        known,
        event: false,
        sizes: (known.map_or(0, <[Known]>::len), 0, 0, 0, 0),
    })
}

pub(super) fn fails(result: Result<(), String>, rule: &str) {
    let err = result.expect_err("the rule must fail");
    assert!(err.starts_with(rule), "{err}");
}

/// A good screen for one working session called harbour.
fn working() -> Vec<Vec<u8>> {
    let top = "usage unknown · 1 session · 0 t/s · 0 need you";
    vec![paint(&[
        (0, top),
        (4, "harbour"),
        (PANEL, "harbour ── working"),
    ])]
}

#[test]
fn a_good_screen_passes_every_rule() {
    let k = [known(State::Working)];
    assert_eq!(run(&working(), Some(&k)), Ok(()));
}

#[test]
fn rule_1_an_unknown_sequence_fails() {
    fails(run(&[b"\x1b[99z".to_vec()], None), "rule 1");
    assert_eq!(run(&working(), None), Ok(()));
}

#[test]
fn rule_2_a_blocked_session_needs_its_label_and_its_panel() {
    let top = "usage unknown · 1 session · 0 t/s · 1 need you";
    let all = [
        (0, top),
        (4, "harbour question 3s"),
        (PANEL, "harbour ── asks: x"),
    ];
    let k = [known(State::Blocked)];
    assert_eq!(run(&[paint(&all)], Some(&k)), Ok(()));
    let shown_as_working = [(0, top), (4, "harbour"), (PANEL, "harbour ── asks: x")];
    fails(
        run(&[paint(&shown_as_working)], Some(&k)),
        "rule 2: blocked",
    );
    let panel_working = [
        (0, top),
        (4, "harbour question 3s"),
        (PANEL, "harbour ── working"),
    ];
    fails(run(&[paint(&panel_working)], Some(&k)), "rule 2: the panel");
}

#[test]
fn rule_3_the_views_and_the_top_bar_agree() {
    let k = [known(State::Working)];
    let two = "usage unknown · 2 sessions · 0 t/s · 0 need you";
    let rows = [(0, two), (4, "harbour"), (PANEL, "harbour ── working")];
    fails(run(&[paint(&rows)], Some(&k)), "rule 3: top bar counts");
    let need = "usage unknown · 1 session · 0 t/s · 1 need you";
    let rows = [(0, need), (4, "harbour"), (PANEL, "harbour ── working")];
    fails(
        run(&[paint(&rows)], Some(&k)),
        "rule 3: top bar does not say 0",
    );
    let top = "usage unknown · 1 session · 0 t/s · 0 need you";
    let rows = [
        (0, top),
        (4, "harbour done 1s"),
        (PANEL, "harbour ── working"),
    ];
    fails(
        run(&[paint(&rows)], Some(&k)),
        "rule 3: \"harbour\" is Working",
    );
    let rows = [
        (0, top),
        (4, "harbour"),
        (PANEL, "harbour ── finished 1s ago"),
    ];
    fails(run(&[paint(&rows)], Some(&k)), "rule 3: the panel");
    let done = [known(State::Done)];
    let need = "usage unknown · 1 session · 0 t/s · 1 need you";
    let rows = [
        (0, need),
        (4, "harbour"),
        (PANEL, "harbour ── finished 1s ago"),
    ];
    fails(
        run(&[paint(&rows)], Some(&done)),
        "rule 3: \"harbour\" is Done",
    );
    let errored = [known(State::Error)];
    let rows = [
        (0, need),
        (4, "harbour error"),
        (PANEL, "harbour ── error: x"),
    ];
    assert_eq!(run(&[paint(&rows)], Some(&errored)), Ok(()));
    let rows = [(0, need), (4, "harbour"), (PANEL, "harbour ── error: x")];
    fails(
        run(&[paint(&rows)], Some(&errored)),
        "rule 3: \"harbour\" is Error",
    );
}

#[test]
fn rule_4_a_picture_glyph_may_not_replace_hud_text() {
    let top = "usage unknown · 1 session · 0 t/s · 0 need you";
    // The sea shows through the blank cells around the bar and beside a notice.
    let mut good = paint(&[(0, top)]);
    good.extend_from_slice(b"\x1b[1;51Hnote");
    assert_eq!(run(&[good], None), Ok(()));
    let overdrawn = top.replacen("unknown", "\u{2584}nknown", 1);
    fails(
        run(&[paint(&[(0, &overdrawn)])], None),
        "rule 4: the top bar",
    );
    let octant = top.replacen("session", "sessi\u{1CD05}n", 1);
    fails(run(&[paint(&[(0, &octant)])], None), "rule 4: the top bar");
}

#[test]
fn rule_4_the_panel_frame_title_and_text_stay_whole() {
    for row in [PANEL, PANEL + 1, PANEL + 2] {
        for ch in ["\u{2584}", "\u{1CD05}", "\u{1FB05}"] {
            let bytes = paint(&[(row, &format!("╭─ harbour {ch}"))]);
            let want = format!("rule 4: the panel is overdrawn at row {row} col 11");
            assert_eq!(run(&[bytes], None), Err(want));
        }
    }
    // The rename prompt's cursor is HUD text, not picture.
    let prompt = paint(&[(
        PANEL + 1,
        &format!("│ rename harbour: \u{258F}{}", " ".repeat(40)),
    )]);
    assert_eq!(run(&[prompt], None), Ok(()));
    // A blank cell where the panel's line should be is overdrawn too.
    let mut w = Watch::new(COLS, ROWS, TICK_MS);
    let writes = [paint(&[(PANEL, "x")])];
    let tick = Tick {
        writes: &writes,
        known: None,
        event: false,
        sizes: (0, 0, 0, 0, 0),
    };
    let want = format!("rule 4: the panel is overdrawn at row {PANEL} col 1");
    assert_eq!(w.check(&tick), Err(want));
}

#[test]
fn rule_4_the_rename_cursor_is_not_a_picture_glyph() {
    let field = paint(&[(PANEL + 1, "rename harbour: a\u{258F}b")]);
    assert_eq!(run(&[field], None), Ok(()));
}

#[test]
fn rule_4_a_block_glyph_over_panel_text_fails_at_its_column() {
    let mut bytes = paint(&[(PANEL, "╭─ harbour")]);
    // Column 4 (1-based) holds the `h` of harbour; the lower half block lands on it.
    bytes.extend(format!("\x1b[{};4H\u{2584}", PANEL + 1).into_bytes());
    let want = format!("rule 4: the panel is overdrawn at row {PANEL} col 3");
    assert_eq!(run(&[bytes], None), Err(want));
}

pub(super) fn notice(id: &str, body: &str) -> Vec<u8> {
    let n = Notification {
        id: id.to_string(),
        title: "harbour needs you".to_string(),
        body: body.to_string(),
    };
    notification_bytes(&n).unwrap()
}

#[test]
fn rule_5_the_same_notice_twice_needs_a_new_event() {
    let twice = [
        notice("ccw-1", "question waiting"),
        notice("ccw-2", "question waiting"),
    ];
    fails(run(&twice, None), "rule 5: 1 notices repeat");
    let different = [
        notice("ccw-1", "question waiting"),
        notice("ccw-2", "permission: Bash"),
    ];
    assert_eq!(run(&different, None), Ok(()));
}

#[test]
fn rule_5_a_notice_repeated_across_a_resize_still_needs_a_new_event() {
    let mut w = watch();
    let tick = |w: &mut Watch, writes: &[Vec<u8>]| {
        w.check(&Tick {
            writes,
            known: None,
            event: false,
            sizes: (0, 0, 0, 0, 0),
        })
    };
    assert_eq!(tick(&mut w, &[notice("ccw-1", "question waiting")]), Ok(()));
    w.resize(COLS, ROWS);
    let again = [ENTER.to_vec(), frame(), notice("ccw-2", "question waiting")];
    fails(tick(&mut w, &again), "rule 5: 1 notices repeat");
}

#[test]
fn rule_5_a_second_entry_into_blocked_allows_a_repeat() {
    let mut w = watch();
    let tick = |w: &mut Watch, writes: &[Vec<u8>], state| {
        let k = [known(state)];
        w.check(&Tick {
            writes,
            known: Some(&k),
            event: false,
            sizes: (1, 0, 0, 0, 0),
        })
    };
    let mut first = working();
    first.push(notice("ccw-1", "question waiting"));
    assert_eq!(tick(&mut w, &first, State::Working), Ok(()));
    let blocked = [paint(&[(
        0,
        "usage unknown · 1 session · 0 t/s · 1 need you",
    )])];
    let named = [(4, "harbour question 1s"), (PANEL, "harbour ── asks")];
    let again = [
        blocked[0].clone(),
        paint(&named),
        notice("ccw-2", "question waiting"),
    ];
    assert_eq!(tick(&mut w, &again, State::Blocked), Ok(()));
}

/// Bytes that change most of the picture's cells: `ch` across every row between the bars.
fn flood(ch: char) -> Vec<u8> {
    let rows: Vec<String> = (1..ROWS - 3)
        .map(|_| ch.to_string().repeat(COLS.into()))
        .collect();
    let at: Vec<(u16, &str)> = (1..ROWS - 3).zip(rows.iter().map(String::as_str)).collect();
    paint(&at)
}

/// Floods the screen on tick `i` of a run, flagging an event on the ticks `event_at` names, and
/// returns the first verdict that is an error with its tick.
fn flood_run(ticks: usize, event_at: &[usize]) -> Option<(usize, String)> {
    let mut w = watch();
    for i in 0..ticks {
        let writes = [flood(if i % 2 == 0 { 'a' } else { 'b' })];
        let tick = Tick {
            writes: &writes,
            known: None,
            event: event_at.contains(&i),
            sizes: (0, 0, 0, 0, 0),
        };
        if let Err(e) = w.check(&tick) {
            return Some((i, e));
        }
    }
    None
}

#[test]
fn rule_6_settled_frames_over_a_tenth_of_the_screen_fail() {
    let settle = usize::try_from(settle_ms().div_ceil(TICK_MS)).unwrap();
    let cells = usize::from(COLS) * usize::from(ROWS);
    let (at, err) = flood_run(settle + 2 * WINDOW, &[]).expect("over budget");
    // `watch()` used one of the settling ticks; then a full window of settled frames is read.
    assert_eq!(at, settle - 1 + WINDOW - 1, "{err}");
    assert!(err.starts_with("rule 6: "), "{err}");
    assert!(err.contains(&format!("of {cells}")), "{err}");
}

#[test]
fn rule_6_frames_inside_a_one_shot_event_are_not_judged() {
    let settle = usize::try_from(settle_ms().div_ceil(TICK_MS)).unwrap();
    // A new event every `settle` ticks keeps the window from ever filling.
    let events: Vec<usize> = (0..10 * settle).step_by(settle).collect();
    assert_eq!(flood_run(10 * settle, &events), None);
    // Events far enough apart leave a full settled window, which is over budget.
    let sparse: Vec<usize> = (0..10 * settle).step_by(settle + WINDOW).collect();
    assert!(flood_run(10 * settle, &sparse).is_some());
}

#[test]
fn rule_6_the_first_paint_after_a_resize_is_not_judged() {
    let settle = usize::try_from(settle_ms().div_ceil(TICK_MS)).unwrap();
    let mut w = watch();
    let tick = |w: &mut Watch, writes: &[Vec<u8>]| {
        w.check(&Tick {
            writes,
            known: None,
            event: false,
            sizes: (0, 0, 0, 0, 0),
        })
    };
    for _ in 0..settle + WINDOW {
        assert_eq!(tick(&mut w, &[paint(&[(4, "y")])]), Ok(()));
    }
    w.resize(COLS, ROWS);
    let line = "a".repeat(COLS.into());
    let rows: Vec<(u16, &str)> = (0..ROWS).map(|row| (row, line.as_str())).collect();
    let whole = paint(&rows);
    assert_eq!(tick(&mut w, &[ENTER.to_vec(), whole]), Ok(()));
    for i in 0..WINDOW {
        let text = if i % 2 == 0 { "x" } else { "z" }.repeat(60);
        assert_eq!(tick(&mut w, &[paint(&[(4, &text)])]), Ok(()), "tick {i}");
    }
}

#[test]
fn rule_6_a_quiet_run_and_a_single_repaint_pass() {
    let mut w = watch();
    for i in 0..60 {
        let text = if i == 30 {
            "x".repeat(50)
        } else {
            "y".to_string()
        };
        let writes = [paint(&[(4, &text)])];
        let tick = Tick {
            writes: &writes,
            known: None,
            event: false,
            sizes: (0, 0, 0, 0, 0),
        };
        assert_eq!(w.check(&tick), Ok(()), "tick {i}");
    }
}

#[test]
fn rule_7_every_structure_has_its_cap() {
    let bad = run_sizes;
    assert_eq!(bad((3, 64, 64, 256, 3 + 256 + 2)), Ok(()));
    fails(bad((3, 65, 0, 0, 0)), "rule 7: 65 held");
    fails(bad((3, 0, 65, 0, 0)), "rule 7: 65 focus");
    fails(bad((3, 0, 0, 257, 0)), "rule 7: 257 ids");
    fails(bad((3, 0, 0, 0, 3 + 256 + 3)), "rule 7: 262 notifier");
    let held = super::flow::bounded((2, 0, 0, 0, 0), Some((3, 4)));
    fails(held, "rule 7: the app holds 2");
    assert_eq!(super::flow::bounded((3, 0, 0, 0, 0), Some((3, 3))), Ok(()));
    assert_eq!(super::flow::bounded((4, 0, 0, 0, 0), Some((3, 4))), Ok(()));
    fails(
        super::flow::bounded((5, 0, 0, 0, 0), Some((3, 4))),
        "rule 7: the app holds 5",
    );
}

fn run_sizes(sizes: (usize, usize, usize, usize, usize)) -> Result<(), String> {
    let mut w = watch();
    w.check(&Tick {
        writes: &[],
        known: None,
        event: false,
        sizes,
    })
}

/// What rule 8 says after a run wrote `opening` over a whole panel, then `closing`.
fn closed(opening: &[u8], closing: &[u8]) -> Result<(), String> {
    let mut w = watch();
    // `ENTER` clears the screen, so the panel is drawn again after it.
    let writes = [opening.to_vec(), frame()];
    let tick = Tick {
        writes: &writes,
        known: None,
        event: false,
        sizes: (0, 0, 0, 0, 0),
    };
    w.check(&tick).unwrap();
    w.finish(&[closing.to_vec()])
}

#[test]
fn rule_8_quitting_gives_the_terminal_back() {
    fails(closed(ENTER, b""), "rule 8: the alternate screen");
    assert_eq!(closed(ENTER, LEAVE), Ok(()));
    fails(closed(b"\x1b[?25l", b""), "rule 8: the cursor");
    fails(closed(b"\x1b[?2048h", b""), "rule 8: mode 2048");
    fails(closed(b"", b"\x1b[99z"), "rule 1");
}

/// Thirteen settled sessions: five working and eight at anchor.
fn thirteen() -> Vec<Known> {
    (0..13)
        .map(|i| {
            let state = if i < 5 { State::Working } else { State::Idle };
            Known::sure(&format!("ship{i}"), state, false)
        })
        .collect()
}

#[test]
fn rule_3_the_ships_past_twelve_are_counted_as_anchored() {
    let bar = |extra: &str| format!("13 sessions · 0 need you{extra}");
    let k = thirteen();
    let said = |text: &str| run(&[paint(&[(0, text)])], Some(&k));
    assert_eq!(said(&bar(" · +1 anchored")), Ok(()));
    fails(said(&bar("")), "rule 3: top bar says 0 anchored");
    fails(
        said(&bar(" · +3 anchored")),
        "rule 3: top bar says 3 anchored",
    );
    // Twelve ships or fewer drop none, and an unsettled one makes the count unsure.
    let few = [known(State::Working)];
    let text = "1 session · 0 need you · +1 anchored";
    fails(
        run(&[paint(&[(0, text), (4, "harbour")])], Some(&few)),
        "rule 3: top bar says 1 anchored",
    );
    let mut loose = thirteen();
    loose[7].settled = false;
    let text = bar("");
    assert_eq!(run(&[paint(&[(0, &text)])], Some(&loose)), Ok(()));
}

#[test]
fn rule_3_an_error_or_a_full_zone_does_not_change_the_anchored_count() {
    let mut k = thirteen();
    k[0].state = State::Error;
    let said = |bar: &str| run(&[paint(&[(0, bar), (4, "ship0 error")])], Some(&k));
    assert_eq!(said("13 sessions · 1 need you · +1 anchored"), Ok(()));
    fails(
        said("13 sessions · 1 need you"),
        "rule 3: top bar says 0 anchored",
    );
    let all: Vec<Known> = (0..13)
        .map(|i| Known::sure(&format!("ship{i}"), State::Idle, false))
        .collect();
    let text = "13 sessions · 0 need you";
    fails(
        run(&[paint(&[(0, text)])], Some(&all)),
        "rule 3: top bar says 0 anchored",
    );
    let text = "13 sessions · 0 need you · +1 anchored";
    assert_eq!(run(&[paint(&[(0, text)])], Some(&all)), Ok(()));
}

/// Twelve working ships and one more in `state`.
fn twelve_and(state: State) -> Vec<Known> {
    (0..13)
        .map(|i| {
            Known::sure(
                &format!("ship{i}"),
                if i < 12 { State::Working } else { state },
                false,
            )
        })
        .collect()
}

#[test]
fn rule_3_a_limited_ship_drops_and_a_finished_one_does_not() {
    let limited = twelve_and(State::Limit);
    let rows = |bar| [(0, bar), (4, "ship12 limit")];
    let dropped = "13 sessions · 0 need you · +1 anchored";
    assert_eq!(run(&[paint(&rows(dropped))], Some(&limited)), Ok(()));
    fails(
        run(&[paint(&rows("13 sessions · 0 need you"))], Some(&limited)),
        "rule 3: top bar says 0 anchored",
    );
    // Only anchored and limited ships drop (R35): a finished ship stays, so nothing is counted.
    let done = twelve_and(State::Done);
    let rows = |bar| [(0, bar), (4, "ship12 done")];
    let none = "13 sessions · 1 need you";
    assert_eq!(run(&[paint(&rows(none))], Some(&done)), Ok(()));
    let wrong = "13 sessions · 1 need you · +1 anchored";
    fails(
        run(&[paint(&rows(wrong))], Some(&done)),
        "rule 3: top bar says 1 anchored",
    );
}
