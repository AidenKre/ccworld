//! What `ccworld hook` and `ccworld statusline` cost: each run as a child with a home of its
//! own, with a large payload and a usual one.
//!
//! Must not know: what the commands do with their payload.

use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use super::budget;
use super::figure::{Figure, Unit};
use crate::sys;

/// Runs of each command with each payload.
const RUNS: usize = 10;
/// The large payload, the one the hook's budget is stated for, and a usual one, in bytes.
const PAYLOADS: [(&str, usize); 2] = [("5 MB", 5_000_000), ("1.7 KB", 1_700)];

/// Runs a command (`hook` or `statusline`) once on a payload and says how long it took.
pub type Runner<'a> = dyn FnMut(&str, &[u8]) -> io::Result<Duration> + 'a;

/// A payload of `bytes` bytes that both commands accept.
fn payload(bytes: usize) -> Vec<u8> {
    let head = "{\"hook_event_name\":\"PostToolUse\",\"session_id\":\"bench-cost\",\
                \"cwd\":\"/work/bench\",\"tool_name\":\"Read\",\"rate_limits\":{\"five_hour\":\
                {\"used_percentage\":10,\"resets_at\":1800000000}},\"tool_response\":\"";
    let mut out = head.as_bytes().to_vec();
    out.resize(bytes - 2, b'x');
    out.extend_from_slice(b"\"}");
    out
}

/// A runner that starts `exe` with `home` as its whole environment.
pub fn child<'a>(
    exe: &'a Path,
    home: &'a Path,
) -> impl FnMut(&str, &[u8]) -> io::Result<Duration> + 'a {
    move |command, input| sys::time_run(exe, command, home, input)
}

/// The median and largest of `times_us`, which it sorts.
fn middle_and_largest(times_us: &mut [u64]) -> (u64, u64) {
    times_us.sort_unstable();
    let n = times_us.len();
    let median = u64::midpoint(times_us[(n - 1) / 2], times_us[n / 2]);
    (median, times_us[n - 1])
}

/// Runs both commands ten times with each payload through `run`, writing a line for each.
/// The hook's large payload is judged, in milliseconds rounded up; the rest is recorded.
pub fn measure(run: &mut Runner, out: &mut dyn Write) -> io::Result<Vec<Figure>> {
    let mut figures = Vec::new();
    for (command, median_key, max_key) in [
        ("hook", "hook_median", "hook_max"),
        ("statusline", "statusline_median", "statusline_max"),
    ] {
        for (size, bytes) in PAYLOADS {
            let input = payload(bytes);
            let mut times = Vec::with_capacity(RUNS);
            for _ in 0..RUNS {
                let took = run(command, &input)?;
                times.push(u64::try_from(took.as_micros()).unwrap_or(u64::MAX));
            }
            let (median, max) = middle_and_largest(&mut times);
            writeln!(
                out,
                "{command}, {size}: median {median} us · largest {max} us"
            )?;
            let scenario = format!("{command} {size}");
            for (key, us) in [(median_key, median), (max_key, max)] {
                figures.push(if command == "hook" && size == PAYLOADS[0].0 {
                    Figure {
                        key,
                        ..Figure::judged(&budget::HOOK, &scenario, us.div_ceil(1000))
                    }
                } else {
                    Figure::recorded(key, &scenario, us, Unit::Us)
                });
            }
        }
    }
    Ok(figures)
}

#[cfg(test)]
mod tests;
