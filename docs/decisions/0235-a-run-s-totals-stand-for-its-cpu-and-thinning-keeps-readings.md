# 0235. A run's totals stand for its CPU mean, and thinning keeps readings

Date: 2026-12-29
Status: accepted

## Context
A run file is held to 4 MiB by thinning its oldest samples (0053). CPU is read about every
10th sample and the footprint about every 11th, and each thinning dropped every second old
sample again, so the old hours of a long run lost nearly all their readings. A 15 h run
reported a CPU mean of 0.72% where its own last summary held 0.95%: its busiest hours had
samples and no CPU reading, and the report still called the whole time covered.

## Decision
- The report takes a run's CPU mean, the profiler's share of it, and RSS mean and peak from the
  totals in its last summary (`cpu_us`, `span_us`, `span_self_wall_us`, `span_log_us`,
  `rss_mean`, `rss_peak`, `self_rss_est`), which thinning does not touch. Runs are combined by
  the time they ran. A run with no summary, or one without these fields, gives its samples'
  figures, counted for the time it ran and not for the time its readings stand for.
- "Without profiler" for such a mean takes off the sampler's time of every cycle outside `ps`,
  as the summary has it. For RSS it takes off the last estimate of the profiler's buffers.
- p95 and max, the footprint, and the figures by ships, by activity and by visibility come from
  samples. When the readings left cover under 95% of the time, the report says how much they
  cover. A reading covers the window it was averaged over, or for the footprint the spacing
  the run's first line gives.
- Where no time was hidden or uncounted, the drawn time is all the time and is judged on the
  same CPU and RSS figures. Otherwise drawn CPU is from samples, and the report says so when
  readings are missing.
- Thinning takes plain samples first, then old summaries, then readings. Readings go by time:
  at most one with CPU and one with only a footprint is kept in each stretch of a width that
  doubles until the file fits, the oldest first.

## Alternatives
- Dropping every second reading, as plain samples go: the old hours halve at every thinning and
  end with none. CPU and footprint readings also alternate, so it could drop one sort whole.
- Totals for the footprint in the summary: a change of the run file's format, and runs already
  written would still have none.
- A larger cap or fewer readings: both are budgets this does not change.

## Consequences
A long run's file is mostly readings, so its frame figures rest on samples about as far apart
as the readings. Old summaries are gone sooner; only the last was ever read.
