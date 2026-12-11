# 0110. Mutation shards are small, within one wave of fifteen, dealt round-robin

Date: 2026-12-11
Status: accepted; supersedes the shard size of 0067, whose limit on a shard's size stands

## Context

A code pull request waits for its slowest shard. At 36 mutants a shard, shards took 20 to 48
minutes (runs 48728001180 to 48732151662, `cargo test`). A shard spends about 3 minutes on
setup and the unmutated baseline (87 to 114 s build, 35 to 86 s test) before its first mutant;
the rest grows with its mutants. Public repositories get free runners, 20 jobs at once. Half of
recent code changes had 88 mutants or fewer.

## Decision

The plan takes one shard per 10 mutants, at most 15, so that with the three coverage parts
(0109) and the macOS tests a run fits in the 20 jobs. A change too big for that gets one shard
per 36 mutants, at most 40, as in 0067, so no shard is ever bigger than before. Shards take
their mutants round-robin, because slices keep a file's mutants together, and with them the
slow ones (0067); the longest shard of a run has been 1.06 to 1.32 times the mean, cause not
shown, and whether round-robin narrows that is not measured. Every mutant is still in exactly
one shard, a missing shard still fails `check-full`, and the 60 minute job limit and 80%
minimum stand.

## First measurement under nextest

Job 149835651435 (35 mutants, 4 missed): 162 s to the end of the baseline, then 969 s, 27.7 s a
mutant. A missed mutant took 59 to 90 s to build and 117 to 133 s to test. From that one shard,
10 mutants make a shard of about 7.4 minutes, and 15 shards keep changes of up to about 190
mutants within 10 minutes of the push.

## Alternatives

- Keeping 36: a median change keeps three shards and waits for 29 mutants in a row.
- Fewer than 10: each shard pays the 3 minutes again, and a median change would fill the 20 jobs.
- nextest ending running tests at the first failure, and the slowest tests run last: tried with
  three lines broken by hand. A break was noticed in 0.5, 1.6 and 7.8 s by default, 0.4, 1.4 and
  7.4 s with immediate ending, and 0.4, 1.4 and 17.1 s with slow tests last. Not worth a setting.

## Consequences

More runner minutes a run, each extra shard about 3. Two large pull requests pushed together
share the 20 jobs and queue. The rate above is one shard on one runner; revisit the 10 when
more are in. Changes over about 190 mutants take longer than 10 minutes.
