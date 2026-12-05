//! The failure message of the scenario stories. It must not know about sessions, the app or
//! the clock.

/// A failure message: one summary line with the tick, then at most `MAX_ROWS` rows as
/// `row N want: ... / got: ...`, and the whole `screen` only when `verbose`. Failures are
/// read by agents, so a full screen on every miss costs more than it tells.
pub(super) fn report(
    summary: &str,
    rows: &[(u16, String, String)],
    tick: u64,
    screen: &str,
    verbose: bool,
) -> String {
    const MAX_ROWS: usize = 10;
    let mut lines = vec![format!(
        "{summary} (tick {tick}, {} differing rows)",
        rows.len()
    )];
    for (row, want, got) in rows.iter().take(MAX_ROWS) {
        lines.push(format!("row {row} want: {want} / got: {}", got.trim_end()));
    }
    if rows.len() > MAX_ROWS {
        lines.push(format!("... {} more rows", rows.len() - MAX_ROWS));
    }
    if verbose {
        lines.push(screen.to_string());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::report;
    /// The failure formatter: a summary with the tick, at most ten `row N want / got` lines, and the
    /// whole screen only when verbose.
    #[test]
    fn a_failure_report_is_short_and_shows_the_screen_only_when_verbose() {
        let rows: Vec<(u16, String, String)> = (0..12)
            .map(|r| (r, format!("want{r}"), format!("got{r}  ")))
            .collect();
        let short = report("lacks it", &rows, 7, "SCREEN", false);
        let lines: Vec<&str> = short.lines().collect();
        assert_eq!(lines[0], "lacks it (tick 7, 12 differing rows)");
        assert_eq!(lines[1], "row 0 want: want0 / got: got0");
        assert_eq!(lines[10], "row 9 want: want9 / got: got9");
        assert_eq!(lines[11], "... 2 more rows");
        assert_eq!(lines.len(), 12);
        let few = report("x", &rows[..2], 0, "SCREEN", false);
        assert_eq!(few.lines().count(), 3);
        assert!(!few.contains("more rows") && !few.contains("SCREEN"));
        let full = report("x", &rows[..1], 0, "SCREEN", true);
        assert!(full.ends_with("\nSCREEN"), "{full}");
    }
}
