//! The report as text for a person and as one JSON object for a script.
//!
//! Must not know: files, or how the figures were added up.

use std::fmt::Write as _;

use super::super::line::quote;
use super::figures::Stats;
use super::rows::{DrawnRow, Row, Unit, drawn_rows, rows};
use super::sizes::Sizes;
use super::sources;
use super::{BUCKETS, Report, STATES, VISIBILITY};

/// The phases of a frame, in the order the sampler times them.
const PHASES: [&str; 4] = ["poll", "notify", "compose", "present"];
/// Said under the figures: why the 'without' ones are estimates (docs/decisions/0053).
const ESTIMATE_NOTE: &str = "CPU and RSS 'without profiler' are estimates: the profiler's time is its wall-clock \
time, at least the CPU it used, and its memory is its own estimate of its buffers (decision 0053).";
/// Said after it: what the footprint rows do and do not hold (docs/decisions/0117).
const FOOTPRINT_NOTE: &str = "Footprint is as measured, the profiler included. Where it takes the \
footprint program, it is read every 11 samples, the calls' own wall time is the row above, and \
that program's CPU is in no CPU figure (decision 0117).";

/// The longest line the notes of the drawn verdicts have.
pub(super) const WIDTH: usize = 80;

/// A figure of `unit` for a person.
pub(super) fn show(unit: Unit, value: Option<u64>) -> String {
    let Some(v) = value else {
        return "-".to_string();
    };
    match unit {
        Unit::PctX100 => format!("{}.{:02}%", v / 100, v % 100),
        Unit::Bytes => format!("{}.{:02} MB", v / 1_000_000, v % 1_000_000 / 10_000),
        Unit::Us => format!("{v} us"),
        Unit::BytesSent => format!("{v} B"),
        Unit::BytesPerS => format!("{v} B/s"),
    }
}

/// A duration in milliseconds as `1h 05m 09s`.
pub(super) fn duration(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}h {:02}m {:02}s", s / 3600, s % 3600 / 60, s % 60)
}

/// Lines of `cells`, each column as wide as its widest cell, the first left and the rest
/// right aligned.
fn table(cells: &[Vec<String>]) -> String {
    let width = |c: usize| {
        cells
            .iter()
            .filter_map(|r| r.get(c))
            .map(|s| s.chars().count())
            .max()
    };
    let mut out = String::new();
    for row in cells {
        let mut line = String::new();
        for (c, cell) in row.iter().enumerate() {
            let w = width(c).unwrap_or(0);
            if c == 0 {
                write!(line, "{cell:<w$}").ok();
            } else {
                write!(line, "  {cell:>w$}").ok();
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// The text of a group row: its time and the figures that mean something per group.
fn group_cells(name: &str, s: &Stats) -> Vec<String> {
    vec![
        name.to_string(),
        duration(s.time_ms),
        show(Unit::PctX100, s.cpu_mean_wo),
        show(Unit::Bytes, s.rss_mean_wo),
        show(Unit::Us, s.frame_mean_us),
        show(Unit::BytesSent, s.bytes_per_frame),
        show(Unit::BytesPerS, s.bytes_per_s),
    ]
}

/// The table of one kind of group.
fn groups(title: &str, names: &[&str], stats: &[Stats]) -> String {
    let head = [
        "",
        "time",
        "CPU mean",
        "RSS mean",
        "frame mean",
        "per frame",
        "per second",
    ];
    let mut cells = vec![head.map(String::from).to_vec()];
    cells.extend(names.iter().zip(stats).map(|(n, s)| group_cells(n, s)));
    format!(
        "\n{title} (CPU and RSS without the profiler)\n{}",
        table(&cells)
    )
}

/// What is said under the drawn verdicts, whatever they are.
const DRAWN_NOTE: &str = "Each figure is judged against the same budget over the time the \
picture was drawn only. The report has no minimum of drawn time for a verdict, since it has no \
rule for a run too short to judge: any drawn time is judged, and no drawn time gives '-'. Frame \
time is only made while drawn, so its p99 is the one above.";

/// `text` broken at spaces into lines of at most `width` characters; a longer word has a line
/// to itself.
pub(super) fn wrap(text: &str, width: usize) -> String {
    let mut out = String::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            out.push_str(&line);
            out.push('\n');
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    out.push_str(&line);
    out.push('\n');
    out
}

/// The verdicts for the drawn time alone, in a table of their own so that the table above stays
/// as wide as it was, with the notes that say what they leave out.
fn drawn_verdicts(report: &Report) -> String {
    let mut cells = vec![
        ["figure", "drawn", "budget", "verdict"]
            .map(String::from)
            .to_vec(),
    ];
    for DrawnRow { row, verdict } in drawn_rows(report).iter().filter(|d| d.row.budget.is_some()) {
        cells.push(vec![
            row.name.to_string(),
            show(row.unit, row.without.or(row.measured)),
            row.budget.map_or("-".to_string(), |b| {
                let sign = if b.at_limit { "<=" } else { "<" };
                format!("{sign} {}", show(row.unit, Some(b.limit)))
            }),
            verdict.word().to_string(),
        ]);
    }
    let mut out = format!(
        "\nVerdict for the drawn time alone ({} of {})\n{}\n{}",
        duration(report.drawn.time_ms),
        duration(report.all.time_ms),
        table(&cells),
        wrap(DRAWN_NOTE, WIDTH),
    );
    out.push_str(&sources::drawn(report));
    if report.undated_ms > 0 {
        let left_out = format!(
            "{} of the time covered is from runs that did not count hidden ticks (decision \
0128). It is left out here, and with no other drawn time a verdict is unknown, not met.",
            duration(report.undated_ms),
        );
        out.push_str(&wrap(&left_out, WIDTH));
    } else if report.drawn.time_ms == 0 {
        out.push_str(&wrap(
            "The picture was never drawn in the time covered.",
            WIDTH,
        ));
    }
    out
}

/// The line saying how long the picture was hidden, and when any of it was, the drawn and
/// hidden figures side by side so that a figure can be judged for the time it was in sight.
fn visibility(report: &Report) -> String {
    let [drawn, hidden] = &report.visibility;
    let total = duration(report.all.time_ms);
    if hidden.time_ms == 0 {
        return format!("\n0 s hidden: the picture was drawn the whole {total} covered.\n");
    }
    let mut out = format!(
        "\n{} s hidden ({} of {total}): nothing was composed or drawn then (decision 0099), so \
that time has CPU and memory but no frames. The figures above and in the tables further down \
cover all of it, hidden time included; the drawn row below is for the time the picture was in \
sight.\n",
        hidden.time_ms / 1000,
        duration(hidden.time_ms),
    );
    let head = [
        "",
        "time",
        "CPU mean",
        "CPU p95",
        "RSS mean",
        "footprint mean",
        "footprint median",
        "footprint p99",
        "frame mean",
        "per frame",
        "per second",
    ];
    let mut cells = vec![head.map(String::from).to_vec()];
    for (name, s) in VISIBILITY.iter().zip([drawn, hidden]) {
        cells.push(vec![
            (*name).to_string(),
            duration(s.time_ms),
            show(Unit::PctX100, s.cpu_mean_wo),
            show(Unit::PctX100, s.cpu_p95_wo),
            show(Unit::Bytes, s.rss_mean_wo),
            show(Unit::Bytes, s.footprint_mean),
            show(Unit::Bytes, s.footprint_median),
            show(Unit::Bytes, s.footprint_p99),
            show(Unit::Us, s.frame_mean_us),
            show(Unit::BytesSent, s.bytes_per_frame),
            show(Unit::BytesPerS, s.bytes_per_s),
        ]);
    }
    write!(
        out,
        "\nBy whether the picture was drawn (CPU and RSS without the profiler)\n{}",
        table(&cells)
    )
    .ok();
    out
}

/// The line naming the window sizes, their shares of the time and how often they changed.
fn window_sizes(sizes: &Sizes) -> String {
    let mut parts: Vec<String> = sizes
        .named
        .iter()
        .map(|s| {
            let share = show(Unit::PctX100, Some(s.share_pct_x100));
            format!("{}x{} {share}", s.cols, s.rows)
        })
        .collect();
    if sizes.others > 0 {
        parts.push(format!(
            "{} other{} {}",
            sizes.others,
            if sizes.others == 1 { "" } else { "s" },
            show(Unit::PctX100, Some(sizes.others_pct_x100)),
        ));
    }
    let seen = if parts.is_empty() {
        "unknown".to_string()
    } else {
        format!(
            "{}; changed {} time{}",
            parts.join(", "),
            sizes.changes,
            if sizes.changes == 1 { "" } else { "s" },
        )
    };
    format!("\nWindow sizes (columns x rows): {seen}\n")
}

/// The report for a person.
pub fn text(report: &Report) -> String {
    let skipped = if report.skipped > 0 {
        format!(", {} skipped for having no samples", report.skipped)
    } else {
        String::new()
    };
    let mut out = format!(
        "ccworld profile report: {} run{}{skipped}, {} covered\n\n",
        report.runs,
        if report.runs == 1 { "" } else { "s" },
        duration(report.all.time_ms),
    );
    let mut cells = vec![
        [
            "figure",
            "measured",
            "without profiler",
            "budget",
            "verdict",
        ]
        .map(String::from)
        .to_vec(),
    ];
    for row in rows(report) {
        cells.push(vec![
            row.name.to_string(),
            show(row.unit, row.measured),
            show(row.unit, row.without),
            row.budget.map_or("-".to_string(), |b| {
                let sign = if b.at_limit { "<=" } else { "<" };
                format!("{sign} {}", show(row.unit, Some(b.limit)))
            }),
            row.verdict().word().to_string(),
        ]);
    }
    out.push_str(&table(&cells));
    out.push_str(&sources::notes(report));
    out.push_str(&drawn_verdicts(report));
    out.push_str(&report.writes.text(report.runs));
    write!(out, "\n{ESTIMATE_NOTE}\n{FOOTPRINT_NOTE}\n").ok();
    out.push_str(&visibility(report));
    out.push_str(&groups("By ships on the map", &BUCKETS, &report.buckets));
    out.push_str(&groups(
        "By what the ships are doing",
        &STATES,
        &report.states,
    ));
    out.push_str("\nShare of frame time\n");
    for (name, share) in PHASES.iter().zip(report.all.phase_share) {
        writeln!(out, "  {name:<8} {}", show(Unit::PctX100, share)).ok();
    }
    out.push_str(&window_sizes(&report.sizes));
    out.push_str("\nRuns and their builds\n");
    for run in &report.run_builds {
        writeln!(out, "  {:<20}  {}", run.file, run.build).ok();
    }
    out
}

/// A string as JSON text.
fn string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    quote(text, &mut out);
    out
}

/// A number, or null.
fn number(value: Option<u64>) -> String {
    value.map_or_else(|| "null".to_string(), |v| v.to_string())
}

/// An object from its members, each already JSON text.
fn object(members: &[(&str, String)]) -> String {
    let parts: Vec<String> = members
        .iter()
        .map(|(k, v)| format!("{}:{v}", string(k)))
        .collect();
    format!("{{{}}}", parts.join(","))
}

/// An array from its items, each already JSON text.
fn array(items: impl IntoIterator<Item = String>) -> String {
    let parts: Vec<String> = items.into_iter().collect();
    format!("[{}]", parts.join(","))
}

/// One figure as an object.
fn row_json(row: &Row, drawn: &DrawnRow) -> String {
    object(&[
        ("name", string(row.key)),
        ("unit", string(row.unit.word())),
        ("measured", number(row.measured)),
        ("without_profiler", number(row.without)),
        ("budget", number(row.budget.map(|b| b.limit))),
        ("verdict", string(row.verdict().word())),
        ("drawn_measured", number(drawn.row.measured)),
        ("drawn_without_profiler", number(drawn.row.without)),
        ("drawn_verdict", string(drawn.verdict.word())),
    ])
}

/// One group as an object. CPU and RSS are the figures without the profiler.
fn group_json(name: &str, s: &Stats) -> String {
    object(&[
        ("name", string(name)),
        ("time_ms", number(Some(s.time_ms))),
        ("cpu_mean_pct_x100", number(s.cpu_mean_wo)),
        ("rss_mean_bytes", number(s.rss_mean_wo)),
        ("frame_mean_us", number(s.frame_mean_us)),
        ("bytes_per_frame", number(s.bytes_per_frame)),
        ("bytes_per_s", number(s.bytes_per_s)),
    ])
}

/// The drawn and hidden time as two objects, with the footprint and the 95th percentile of CPU
/// that a group of the other splits leaves out.
fn visibility_json(report: &Report) -> String {
    array(VISIBILITY.iter().zip(&report.visibility).map(|(n, s)| {
        object(&[
            ("name", string(n)),
            ("time_ms", number(Some(s.time_ms))),
            ("cpu_mean_pct_x100", number(s.cpu_mean_wo)),
            ("cpu_p95_pct_x100", number(s.cpu_p95_wo)),
            ("rss_mean_bytes", number(s.rss_mean_wo)),
            ("footprint_mean_bytes", number(s.footprint_mean)),
            ("footprint_median_bytes", number(s.footprint_median)),
            ("footprint_p99_bytes", number(s.footprint_p99)),
            ("frame_mean_us", number(s.frame_mean_us)),
            ("bytes_per_frame", number(s.bytes_per_frame)),
            ("bytes_per_s", number(s.bytes_per_s)),
        ])
    }))
}

/// The named window sizes as objects.
fn sizes_json(sizes: &Sizes) -> String {
    array(sizes.named.iter().map(|s| {
        object(&[
            ("cols", number(Some(s.cols))),
            ("rows", number(Some(s.rows))),
            ("share_pct_x100", number(Some(s.share_pct_x100))),
        ])
    }))
}

/// The report as one line of JSON. Percent is times 100, as in the run files.
pub fn json(report: &Report) -> String {
    let list = |names: &[&str], stats: &[Stats]| {
        array(names.iter().zip(stats).map(|(n, s)| group_json(n, s)))
    };
    let phases = PHASES
        .iter()
        .zip(report.all.phase_share)
        .map(|(n, share)| object(&[("name", string(n)), ("share_pct_x100", number(share))]));
    object(&[
        ("runs", number(Some(report.runs))),
        ("skipped", number(Some(report.skipped))),
        ("time_ms", number(Some(report.all.time_ms))),
        ("estimate_note", string(ESTIMATE_NOTE)),
        ("runs_from_totals", number(Some(report.from_totals))),
        ("cpu_readings_ms", number(Some(report.all.cpu_read_ms))),
        (
            "footprint_readings_ms",
            number(Some(report.all.footprint_read_ms)),
        ),
        (
            "drawn_cpu_readings_ms",
            number(Some(report.drawn.cpu_read_ms)),
        ),
        (
            "figures",
            array(
                rows(report)
                    .iter()
                    .zip(drawn_rows(report))
                    .map(|(row, drawn)| row_json(row, &drawn)),
            ),
        ),
        ("writes", report.writes.json()),
        ("drawn_verdict_ms", number(Some(report.drawn.time_ms))),
        ("undated_ms", number(Some(report.undated_ms))),
        ("by_ships", list(&BUCKETS, &report.buckets)),
        ("by_activity", list(&STATES, &report.states)),
        ("hidden_ms", number(Some(report.visibility[1].time_ms))),
        ("by_visibility", visibility_json(report)),
        ("phases", array(phases)),
        ("window_sizes", sizes_json(&report.sizes)),
        ("window_others", number(Some(report.sizes.others))),
        (
            "window_others_pct_x100",
            number(Some(report.sizes.others_pct_x100)),
        ),
        ("window_changes", number(Some(report.sizes.changes))),
        (
            "run_builds",
            array(
                report.run_builds.iter().map(|run| {
                    object(&[("file", string(&run.file)), ("build", string(&run.build))])
                }),
            ),
        ),
    ])
}

#[cfg(test)]
mod tests;
