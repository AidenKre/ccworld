//! The rules that depend on the window: the picture read where the app centres it, the
//! notice of a window too small, the tally of what was judged, the run's own entries and the
//! clock leap. Each fails on a small bad input built by hand.

use ccworld::prefs::Prefs;
use ccworld::ui::settings::{ScreenInfo, SettingsScreen};
use ccworld_term::tty::ENTER;
use ccworld_term::{Cell, Frame, Rgb, Style};

use super::flow::settle_ms;
use super::tests::{PEN, TICK_MS, fails, known, notice};
use super::{Known, State, Tally, Tick, Watch, is_leap};

/// The app's picture, 136 x 40, with `over` written at the start of the rows they name (from
/// the picture's top), the rest of the bar blank, sea glyphs between and the panel's frame.
pub(super) fn picture(at: (usize, usize), over: &[(usize, &str)]) -> Vec<u8> {
    let mut out = PEN.to_string();
    for row in 0..40 {
        let fill = match row {
            0 => ' ',
            37..=39 => '─',
            _ => '\u{2584}',
        };
        let text = over.iter().find(|(r, _)| *r == row).map_or("", |(_, t)| *t);
        let pad = fill.to_string().repeat(136 - text.chars().count());
        let (to_row, to_col) = (at.1 + row + 1, at.0 + 1);
        out.extend(format!("\x1b[{to_row};{to_col}H{text}{pad}").chars());
    }
    out.into_bytes()
}

/// One working session called harbour, as the bar, a label and the panel say it.
pub(super) fn harbour_working() -> Vec<(usize, &'static str)> {
    let top = "usage unknown · 1 session · 0 t/s · 0 need you";
    vec![(0, top), (4, "harbour"), (37, "harbour ── working")]
}

/// The bar, label and panel of one blocked session.
fn harbour_blocked() -> Vec<(usize, &'static str)> {
    let top = "usage unknown · 1 session · 0 t/s · 1 need you";
    vec![
        (0, top),
        (4, "harbour question 3s"),
        (37, "harbour ── asks: x"),
    ]
}

/// What a watch over the app's window of `size` says of `writes` on one tick, with the model
/// `known`, and the watch itself.
fn in_window(
    size: (u16, u16),
    writes: &[Vec<u8>],
    known: Option<&[Known]>,
) -> (Watch, Result<(), String>) {
    let mut w = Watch::in_window(size.0, size.1, TICK_MS);
    let mut all = vec![ENTER.to_vec()];
    all.extend_from_slice(writes);
    let verdict = w.check(&Tick {
        writes: &all,
        known,
        event: false,
        sizes: (known.map_or(0, <[Known]>::len), 0, 0, 0, 0),
    });
    (w, verdict)
}

#[test]
fn rules_2_to_4_read_the_picture_where_a_wide_window_centres_it() {
    let k = [known(State::Working)];
    for (window, at) in [
        ((136, 40), (0, 0)),
        ((150, 45), (7, 2)),
        ((200, 41), (32, 0)),
    ] {
        let writes = [picture(at, &harbour_working())];
        assert_eq!(in_window(window, &writes, Some(&k)).1, Ok(()), "{window:?}");
    }
    // The same words one row off are not found: the panel is read from the picture's own
    // rows, not the window's.
    let mut off = harbour_working();
    off[2] = (36, "harbour ── working");
    let writes = [picture((7, 2), &off)];
    fails(
        in_window((150, 45), &writes, Some(&k)).1,
        "rule 3: the panel",
    );
    let blocked = [known(State::Blocked)];
    let writes = [picture((7, 2), &harbour_working())];
    fails(
        in_window((150, 45), &writes, Some(&blocked)).1,
        "rule 2: blocked",
    );
}

#[test]
fn rule_4_reads_the_hud_of_a_centred_picture_from_its_own_corner() {
    let top = "usage unknown · 1 session · 0 t/s · 0 need you";
    let overdrawn = top.replacen("unknown", "\u{2584}nknown", 1);
    let writes = [picture((7, 2), &[(0, &overdrawn)])];
    fails(in_window((150, 45), &writes, None).1, "rule 4: the top bar");
    let mut panel = harbour_working();
    panel[2] = (37, "harbour \u{2584}");
    let want = "rule 4: the panel is overdrawn at row 37 col 8";
    let writes = [picture((7, 2), &panel)];
    assert_eq!(in_window((150, 45), &writes, None).1, Err(want.to_string()));
}

#[test]
fn rule_4_the_picture_is_the_size_the_app_promises_and_centred() {
    let at = |x, y| [picture((x, y), &harbour_working())];
    fails(
        in_window((150, 45), &at(0, 0), None).1,
        "rule 4: the picture is 136 x 40 at (0, 0)",
    );
    fails(
        in_window((150, 45), &at(14, 5), None).1,
        "rule 4: the picture is 136 x 40 at (14, 5)",
    );
    // A picture a column short.
    let line = "\u{2584}".repeat(135);
    let rows: Vec<String> = (0..40)
        .map(|r| format!("\x1b[{};8H{line}", r + 3))
        .collect();
    let narrow = format!("{PEN}{}", rows.concat()).into_bytes();
    fails(
        in_window((150, 45), &[narrow], None).1,
        "rule 4: the picture is 135 x 40",
    );
    fails(
        in_window((150, 45), &[], None).1,
        "rule 4: nothing is drawn in a 150 x 45 window",
    );
}

/// The notice a window `cols` x `rows` too small for the picture shows on its middle row.
fn too_small_notice(cols: usize, rows: usize, text: &str) -> Vec<u8> {
    let start = cols.saturating_sub(text.len()) / 2;
    format!(
        "\x1b[22;38;2;1;2;3;48;2;0;0;0m\x1b[{};{}H{text}",
        rows / 2 + 1,
        start + 1
    )
    .into_bytes()
}

#[test]
fn a_window_too_small_shows_its_notice_and_nothing_else() {
    let said = "window too small: need 136 x 40, have 100 x 30";
    let good = [too_small_notice(100, 30, said)];
    // The model has a blocked session and the screen shows no label: there is nothing to read.
    let k = [known(State::Blocked)];
    assert_eq!(in_window((100, 30), &good, Some(&k)).1, Ok(()));
    // A row narrower than the notice shows the start of it.
    let narrow = [too_small_notice(20, 30, "window too small:")];
    assert_eq!(in_window((20, 30), &narrow, None).1, Ok(()));
    let mut text = too_small_notice(100, 30, said);
    text.extend_from_slice(b"\x1b[4;1Hx");
    fails(
        in_window((100, 30), &[text], None).1,
        "rule 4: a too-small window draws more",
    );
    let mut ink = too_small_notice(100, 30, said);
    ink.extend_from_slice(b"\x1b[4;1H\x1b[48;2;9;9;9m ");
    fails(
        in_window((100, 30), &[ink], None).1,
        "rule 4: a too-small window draws more",
    );
    fails(
        in_window((100, 30), &[], None).1,
        "rule 4: a too-small window does not say so",
    );
    let wrong = [too_small_notice(100, 30, "all is well")];
    fails(
        in_window((100, 30), &wrong, None).1,
        "rule 4: a too-small window does not say so",
    );
    // One column or one row short of the picture is too small, and a picture there is no notice.
    for window in [(135, 40), (136, 39)] {
        fails(
            in_window(window, &[], None).1,
            "rule 4: a too-small window does not say so",
        );
    }
}

/// The bytes of the settings screen drawn over a `cols` x `rows` window by the app's own code,
/// leaving out the cell at `without` if given.
fn settings_over(cols: u16, rows: u16, without: Option<(u16, u16)>) -> Vec<u8> {
    let frame_style = Style {
        fg: Rgb::new(1, 2, 3),
        bg: Rgb::new(0, 0, 0),
        bold: false,
    };
    let mut frame = Frame::new(
        cols,
        rows,
        Cell::Glyph {
            ch: ' ',
            style: frame_style,
        },
    );
    let info = ScreenInfo {
        path: "/x/settings.json",
        home: "",
        problem: None,
        hints: &[],
    };
    SettingsScreen::open(&Prefs::default()).draw(&mut frame, &info);
    let mut out: Vec<String> = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            if let Some(Cell::Glyph { ch, style }) = frame.get(col, row)
                && Some((col, row)) != without
                && (ch != ' ' || style.bg != Rgb::new(0, 0, 0))
            {
                let (f, b) = (style.fg, style.bg);
                out.push(format!(
                    "\x1b[22;38;2;{};{};{};48;2;{};{};{}m\x1b[{};{}H{ch}",
                    f.r,
                    f.g,
                    f.b,
                    b.r,
                    b.g,
                    b.b,
                    row + 1,
                    col + 1
                ));
            }
        }
    }
    out.concat().into_bytes()
}

/// What a watch of `size` says of `writes` with the settings screen reported open or closed.
fn with_settings(size: (u16, u16), writes: &[Vec<u8>], open: bool) -> Result<(), String> {
    let mut w = Watch::in_window(size.0, size.1, TICK_MS);
    w.settings_open(open);
    let mut all = vec![ENTER.to_vec()];
    all.extend_from_slice(writes);
    w.check(&Tick {
        writes: &all,
        known: None,
        event: false,
        sizes: (0, 0, 0, 0, 0),
    })
}

#[test]
fn the_settings_box_over_a_too_small_notice_passes_only_while_the_settings_are_open() {
    let said = "window too small: need 136 x 40, have 119 x 28";
    let notice = too_small_notice(119, 28, said);
    let both = [notice.clone(), settings_over(119, 28, None)];
    assert_eq!(with_settings((119, 28), &both, true), Ok(()));
    // The same frame with the settings closed is more than the notice.
    fails(
        with_settings((119, 28), &both, false),
        "rule 4: a too-small window draws more",
    );
    // A cell of the box's frame missing, or anything drawn beside the box, still fails.
    let broken = [notice.clone(), settings_over(119, 28, Some((31, 9)))];
    fails(
        with_settings((119, 28), &broken, true),
        "rule 4: the settings screen is open",
    );
    let mut stray = both.to_vec();
    stray.push(b"\x1b[4;1Hx".to_vec());
    fails(
        with_settings((119, 28), &stray, true),
        "rule 4: a too-small window draws more",
    );
    // No box at all while the settings are open is also a break.
    fails(
        with_settings((119, 28), &[notice], true),
        "rule 4: the settings screen is open",
    );
}

#[test]
fn the_settings_notice_over_a_window_narrower_than_the_box_passes_only_while_open() {
    let said = "window too small: need 136 x 40, have 50 x 30";
    let both = [too_small_notice(50, 30, said), settings_over(50, 30, None)];
    assert_eq!(with_settings((50, 30), &both, true), Ok(()));
    fails(
        with_settings((50, 30), &both, false),
        "rule 4: a too-small window does not say so",
    );
}

#[test]
fn the_tally_counts_the_ticks_each_rule_judged() {
    let k = [known(State::Working)];
    let writes = [picture((7, 2), &harbour_working())];
    let (w, verdict) = in_window((150, 45), &writes, Some(&k));
    assert_eq!(verdict, Ok(()));
    let judged = Tally {
        ticks: 1,
        fleet: 1,
        judged: 1,
        budgeted: 0,
    };
    assert_eq!(w.tally(), judged);
    // With no model the fleet is drawn but not judged.
    let (w, _) = in_window((150, 45), &writes, None);
    let unjudged = Tally {
        judged: 0,
        ..judged
    };
    assert_eq!(
        w.tally(),
        Tally {
            fleet: 0,
            ..unjudged
        }
    );
    let two = Tally {
        ticks: 2,
        fleet: 4,
        judged: 6,
        budgeted: 8,
    };
    let sum = Tally {
        ticks: 3,
        fleet: 5,
        judged: 7,
        budgeted: 8,
    };
    assert_eq!(judged.plus(two), sum);
    let full = Tally {
        ticks: 200,
        fleet: 100,
        judged: 60,
        budgeted: 50,
    };
    assert_eq!(
        full.line(),
        "judged: rules 1,4,5,7 100% of 200 ticks; rules 2,3 60% of 100 fleet ticks; rule 6 25%"
    );
    assert!(Tally::none().line().contains("0% of 0 fleet"));
}

#[test]
fn a_window_too_small_has_no_fleet_to_judge() {
    let k = [known(State::Working)];
    let said = "window too small: need 136 x 40, have 100 x 30";
    let (w, verdict) = in_window((100, 30), &[too_small_notice(100, 30, said)], Some(&k));
    assert_eq!(verdict, Ok(()));
    let want = Tally {
        ticks: 1,
        ..Tally::none()
    };
    assert_eq!(w.tally(), want);
}

#[test]
fn rule_5_counts_the_run_s_own_entries_when_the_watch_is_told_of_them() {
    let twice = [
        notice("ccw-1", "question waiting"),
        notice("ccw-2", "question waiting"),
    ];
    let mut writes = vec![ENTER.to_vec(), picture((7, 2), &harbour_working())];
    writes.extend_from_slice(&twice);
    let tick = |w: &mut Watch, writes: &[Vec<u8>], known: Option<&[Known]>| {
        w.check(&Tick {
            writes,
            known,
            event: false,
            sizes: (known.map_or(0, <[Known]>::len), 0, 0, 0, 0),
        })
    };
    let mut told_nothing = Watch::in_window(150, 45, TICK_MS);
    fails(
        tick(&mut told_nothing, &writes, None),
        "rule 5: 1 notices repeat",
    );
    let mut told = Watch::in_window(150, 45, TICK_MS);
    told.enter();
    told.enter();
    assert_eq!(tick(&mut told, &writes, None), Ok(()));
    // The model's own changes between ticks do not count in a watch told by the run: only
    // `enter` does, so an entry the oracle never saw is not hidden by one it did.
    let mut w = Watch::in_window(150, 45, TICK_MS);
    let first = [ENTER.to_vec(), picture((7, 2), &harbour_working())];
    let working = [known(State::Working)];
    assert_eq!(tick(&mut w, &first, Some(&working)), Ok(()));
    let mut more = vec![picture((7, 2), &harbour_blocked())];
    more.extend_from_slice(&twice);
    let blocked = [known(State::Blocked)];
    fails(
        tick(&mut w, &more, Some(&blocked)),
        "rule 5: 1 notices repeat",
    );
}

#[test]
fn a_clock_jump_longer_than_any_one_shot_is_a_leap() {
    assert!(!is_leap(0));
    assert!(!is_leap(TICK_MS));
    assert!(!is_leap(settle_ms()));
    assert!(is_leap(settle_ms() + 1));
    assert!(is_leap(86_400_000));
}

/// The fine picture, 272 x 80: a blank top row and sea glyphs below, from `at`.
fn fine_picture(at: (usize, usize)) -> Vec<u8> {
    let mut out = PEN.to_string();
    for row in 0..80 {
        let fill = match row {
            0 => ' ',
            77..=79 => '─',
            _ => '\u{2584}',
        };
        let to = (at.1 + row + 1, at.0 + 1);
        out.extend(format!("\x1b[{};{}H{}", to.0, to.1, fill.to_string().repeat(272)).chars());
    }
    out.into_bytes()
}

/// What a watch over a window of `size` on a terminal with `caps` says of `writes`.
fn with_caps(size: (u16, u16), caps: ccworld_term::Caps, writes: Vec<u8>) -> Result<(), String> {
    let mut w = Watch::in_window(size.0, size.1, TICK_MS);
    w.set_caps(caps);
    w.check(&Tick {
        writes: &[ENTER.to_vec(), writes],
        known: None,
        event: false,
        sizes: (0, 0, 0, 0, 0),
    })
}

#[test]
fn rule_4_judges_the_fine_picture_only_where_the_terminal_can_scale_text() {
    let scaled = ccworld_term::Caps { text_scale: true };
    let plain = ccworld_term::Caps::default();
    let not_rule_4 = |r: Result<(), String>| {
        let said = r.err().unwrap_or_default();
        assert!(!said.starts_with("rule 4"), "{said}");
    };
    not_rule_4(with_caps((274, 82), scaled, fine_picture((1, 1))));
    fails(
        with_caps((274, 82), plain, fine_picture((1, 1))),
        "rule 4: the picture is 272 x 80",
    );
    fails(
        with_caps((274, 82), scaled, picture((69, 21), &harbour_working())),
        "rule 4: the picture is 136 x 40",
    );
    fails(
        with_caps((274, 82), scaled, fine_picture((0, 0))),
        "rule 4: the picture is 272 x 80 at (0, 0)",
    );
    // One row short of the fine size: the coarse picture is drawn, whatever the terminal can do.
    not_rule_4(with_caps(
        (271, 79),
        scaled,
        picture((67, 19), &harbour_working()),
    ));
}

#[test]
fn rule_5_sends_no_notice_for_a_window_the_terminal_called_focused_for_long_enough() {
    let quiet = (ccworld::app::run::ASK_DEADLINE_MS + ccworld::app::run::HOLD_MS) / TICK_MS + 3;
    let tick = |w: &mut Watch, writes: &[Vec<u8>]| {
        w.check(&Tick {
            writes,
            known: None,
            event: false,
            sizes: (0, 0, 0, 0, 0),
        })
    };
    let setup = [ENTER.to_vec(), picture((7, 2), &harbour_working())];
    let mut w = Watch::in_window(150, 45, TICK_MS);
    w.enter();
    assert_eq!(tick(&mut w, &setup), Ok(()));
    for _ in 0..quiet - 1 {
        w.all_focused(true);
    }
    // Not yet long enough: a check may still be in flight.
    assert_eq!(tick(&mut w, &[notice("ccw-1", "question waiting")]), Ok(()));
    // A plan limit is about no window.
    w.all_focused(true);
    let limit = ccworld_term::Notification {
        id: "ccw-3".to_string(),
        title: "Plan limit reached".to_string(),
        body: "resets 5pm".to_string(),
    };
    let bytes = ccworld_term::notify::notification_bytes(&limit).unwrap();
    assert_eq!(tick(&mut w, &[bytes]), Ok(()));
    // Any answer that is not "every window" starts the count again.
    w.all_focused(false);
    w.enter();
    assert_eq!(tick(&mut w, &[notice("ccw-4", "question waiting")]), Ok(()));
    for _ in 0..quiet {
        w.all_focused(true);
    }
    w.enter();
    fails(
        tick(&mut w, &[notice("ccw-2", "plan ready for approval")]),
        "rule 5: a notice was sent for a window the terminal said was focused",
    );
}
