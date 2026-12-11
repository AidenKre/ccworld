# 0111. Mutants build without local ThinLTO

Date: 2026-12-11
Status: accepted; adds to 0087 and 0110, whose estimate of a shard's time was wrong

## Context

The first change on 0110's shards (run 48750071381, 185 mutants, 15 shards) took 569 to 1,081 s a
shard, not the 7.4 minutes expected: 48.5 s of wall time a mutant (32 to 70 by runner), not 27.7.
Setup and baseline were 170 to 235 s, there was no timeout, and the 12 missed mutants were about
15% of the work. The 15 shards used 12,086 runner seconds, which over all 20 jobs is more than
10 minutes however it is split.

Rebuilding after one broken line, on one Mac with two build jobs, two readings each:

| Setting (opt-level 1, line tables) | Rebuild |
|-|-|
| as before | 28.2, 28.1 s |
| `lto = "off"` | 5.5, 5.5 s |
| opt-level 0 | 4.0, 3.9 s |
| `lto = "off"`, not incremental | 50.4, 50.5 s |
| all integration tests in one binary, examples not built | about as before |

At opt-level 1 rustc by default optimises across the crate's codegen units (local ThinLTO),
which a one-line change pays for again in a crate of this size. The whole suite, 4,359 tests on
four threads, all pass either way and took 42.9 and 42.7 s with it, 45.6 and 45.6 s without.

## Decision

The mutation gate sets `CARGO_PROFILE_DEV_LTO=off`. Opt-level 1, debug assertions, overflow
checks, the tests run, the timeout rule and the 80% minimum are as before.

## Alternatives

- Opt-level 0: 1.5 s faster to rebuild, and the drawing tests many times slower (0012).
- One integration test binary: each of the 19 relinks in under a second; not worth the layout.

## Consequences

Not yet measured in CI. The shards print every mutant's build and test time, so the next change
shows what a mutant costs there and whether 0110's 10 a shard now holds.
