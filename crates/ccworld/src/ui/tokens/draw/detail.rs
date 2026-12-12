//! Drawing one session's periods in the box of the token table: the same columns as the table,
//! one row for each hour or day, newest first, and their total.
//!
//! Must not know: keys, where the periods come from, how the table itself is drawn.

use ccworld_term::Frame;

use super::{Geometry, INSET, Line, TokensScreen, TokensView, cells};
use crate::clock::{Hours, day_month, time_of_day, weekday};
use crate::text::{clean, truncate, width};
use crate::tokens::range::{Period, Row, When, permille};
use crate::tokens::{Label, Tally};
use crate::ui::settings::put;
use crate::ui::text::Tone;

/// The key line while periods are shown.
const KEYS: &str = "[ ] range · j k scroll · d/Esc back · u close";

/// How a period is called: the weekday and the hour for an hour, with the date when the range
/// holds an hour of the day twice, and the weekday and the date for a day.
fn period_text(when: When, dated: bool, hours: Hours) -> String {
    match when {
        When::Hour { start_s, offset_s } if dated => format!(
            "{} {} {}",
            weekday(start_s, offset_s),
            day_month(start_s, offset_s),
            time_of_day(start_s, offset_s, hours)
        ),
        When::Hour { start_s, offset_s } => format!(
            "{} {}",
            weekday(start_s, offset_s),
            time_of_day(start_s, offset_s, hours)
        ),
        When::Day(day) => {
            let s = u64::try_from(day.saturating_mul(86_400)).unwrap_or(0);
            format!("{} {}", weekday(s, 0), day_month(s, 0))
        }
    }
}

/// The cells of a table row for `tally`, as the columns write them; no session, so no state.
fn row_of(tally: Tally, share_permille: Option<u16>, cold_permille: Option<u16>) -> Row {
    Row {
        session: String::new(),
        label: Label::default(),
        live: false,
        tally,
        share_permille,
        cold_permille,
    }
}

impl TokensScreen {
    /// Draws the periods of the open detail inside the box at `g`, which is already drawn.
    /// Scrolls no further than the last period.
    pub(super) fn draw_detail(&mut self, frame: &mut Frame, g: &Geometry, view: &TokensView) {
        let x = g.x + INSET;
        let (visible, n) = (g.visible(), view.periods.len());
        if let Some(detail) = &mut self.detail {
            detail.top = detail.top.min(n.saturating_sub(visible));
        }
        let top = self.detail.as_ref().map_or(0, |d| d.top);
        // From 24 hours back the range has 25 hours, so a time of day can come twice.
        let dated = self.range.hours_back().is_some_and(|n| n >= 24);
        self.draw_title(frame, (x, g.y + 1), g.inner(), view);
        self.draw_line(
            frame,
            (x, g.y + 2),
            g.session_w(),
            &Line::Header {
                first: "Period",
                periods: true,
            },
        );
        let rule = "─".repeat(g.inner());
        put(frame, x, g.y + 3, &rule, Tone::Dim);
        let rows_y = g.y + 4;
        let rows: Vec<Row> = view
            .periods
            .iter()
            .map(|p| row_of(p.tally, p.share_permille, p.cold_permille))
            .collect();
        for (line, period) in view.periods.iter().enumerate().skip(top).take(visible) {
            let at = (x, rows_y + cells(line - top));
            let shown = Line::Period(&rows[line], period_text(period.when, dated, view.hours));
            self.draw_line(frame, at, g.session_w(), &shown);
        }
        if n == 0 {
            let words = "No usage for this session in this range.";
            let col = x + cells(g.inner().saturating_sub(width(words)) / 2);
            put(frame, col, rows_y + cells(visible / 2), words, Tone::Quiet);
        }
        put(frame, x, rows_y + cells(visible), &rule, Tone::Dim);
        if n > 0 {
            let total = total_of(view.periods);
            let at = (x, rows_y + cells(visible) + 1);
            self.draw_line(frame, at, g.session_w(), &Line::Total(&total));
        }
        let (words, tone) = match &self.note {
            Some(note) => (clean(note), Tone::Alert),
            None => (KEYS.to_owned(), Tone::Quiet),
        };
        let at = (x, rows_y + cells(visible) + 2);
        put(frame, at.0, at.1, &truncate(&words, g.inner()), tone);
    }
}

/// The sum of `periods`.
fn total_of(periods: &[Period]) -> Row {
    let mut sum = Tally::default();
    for period in periods {
        sum.add(&period.tally);
    }
    let share = (sum.counts.output > 0).then_some(1000);
    row_of(sum, share, permille(sum.cold, sum.counted))
}
