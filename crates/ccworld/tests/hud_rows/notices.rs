//! R38: the notices beside the top bar.

use super::*;

const NO_HOOKS: &str = "no hooks: run ccworld setup to see blocked sessions";

/// R38: notices sit flush right on row 0, joined in order, cleaned of controls, empty ones
/// skipped, and never touching the bar.
#[test]
fn notices_sit_flush_right_cleaned_and_joined() {
    let v = view_of(vec![]);
    let notices = vec![
        String::new(),
        "\u{1b}\u{7}\u{200b}\u{202e}".into(),
        "remote control is off\u{1b}[0m\u{9b}".into(),
        NO_HOOKS.into(),
    ];
    let grid = draw(&v, None, &notices);
    let row = row_text(&grid, 0);
    // The escape goes and its printable tail stays, so the notice cannot drive the terminal.
    let want = format!("remote control is off[0m · {NO_HOOKS}");
    assert!(row.ends_with(&format!("{want}.")), "{row}");
    assert_eq!(grid.get(COLS - 2, 0).map(|c| c.1), Some(Tone::Alert));
    assert!(
        row.contains("usage unknown · 0 sessions · 0 t/s · 0 need you...."),
        "{row}"
    );
}

/// R38: when the bar leaves fewer than a notice's minimum columns the notice is dropped
/// rather than drawn over the bar.
#[test]
fn a_notice_never_overwrites_the_bar() {
    let mut v = view_of(vec![]);
    v.total = 40;
    v.hidden = (0..28).map(|i| format!("h{i}")).collect();
    v.plan_limit = Some(PlanLimit {
        window: "five_hour".into(),
        resets_at_s: AT_1305,
    });
    v.usage = Some(Usage {
        five_hour: Some(win(100, AT_1305)),
        seven_day: Some(win(100, DAY0 + 2 * 86_400 + 9 * 3600)),
    });
    let grid = draw(&v, None, &[NO_HOOKS.to_string()]);
    let row = row_text(&grid, 0);
    assert!(row.contains("+28 hidden"), "{row}");
    assert!(!row.contains("no hooks"), "{row}");
}
