# 0093. The profile report adds samples up by the time they stand for, and judges the figure without the profiler

Date: 2026-12-10
Status: superseded in part by 0103

## Context
`ccworld profile report` (#242) answers "how much does ccworld use with my workflow" from the
run files of 0053, so the profiler can stay off most of the time. Those files change shape as
they age: a run over about two hours is thinned (every second old sample dropped, then every
fourth), a run killed with SIGKILL has no final summary, and the last line may be cut short.
Percentiles of separate runs cannot be merged from the figures a run file keeps.

## Decision
- A sample counts for the time since the sample before it (`dt_ms`, from the start for the
  first), so a thinned stretch weighs what it stood for. Per-second figures are averaged by
  that time; per-frame figures (frame time, bytes per frame, the phases' shares) by frames
  within that time, because the mean of frames is not the mean of seconds. A sample whose time
  does not advance stands for nothing. Runs with no sample are left out and counted.
- Everything comes from sample lines except the frame time's 99th percentile, which samples do
  not carry: it is taken from each run's last summary, so a run killed within its first minute
  has none, and the report shows the highest of the runs. The pooled 99th percentile cannot be
  above the highest of the runs' own, so the figure is an upper bound, never an optimistic one.
  The CPU's p95 and maximum are those of the windows the samples carry, as 0053 says.
- CPU and RSS are shown as measured and "without the profiler". Per sample, the sampler's
  `self_wall_us` is taken out of the window the CPU figure covers, the debug log's busy time
  out of the time the sample stands for, and `self_rss_est` out of the resident memory; none
  goes below zero. Both are estimates, because `self_wall_us` is wall-clock time (0053), and
  the report says so. This is the per-sample form of 0053's `cpu_net_pct_x100`, taking the
  sampler's whole time (the `ps` call's wait included) rather than the part outside the call,
  so it can only lower the figure, which makes it the safer one to judge a budget on.
- The verdict is on the "without" figure. A figure equal to its budget is met. Only figures
  with a budget in CONSTRAINTS.md have one (CPU mean 2%, frame mean 3 ms, frame p99 10 ms,
  bytes per frame 100,000); the rest show `-`. The budgets are copies, in `profile::report::rows`.
- `profile clear` deletes only regular files named like a run (`run-<digits>.jsonl`), the
  same filter the sampler's pruning uses, after saying how many and how big, and asking on
  standard input unless `--yes`.

## Alternatives
- Weighting every sample alike: a thinned run would count its old hours at half or a quarter.
- Reading each run's final summary for the totals: exact, but a killed run's summary is up to a
  minute old, the by-ships and idle or busy tables need samples anyway, and the two sources
  would disagree.
- A merged histogram of frame times in the run file: a format change, out of scope.

## Consequences
- The p99 row can read `-` for a profile made only of short, killed runs.
- A change to a budget in CONSTRAINTS.md needs the same change in `rows.rs`.
