# 0025. Mutation testing in CI runs each test binary under a 6 GiB address-space cap

Date: 2026-12-07
Status: accepted

## Context

Twice in December 2026 one mutant took a whole `mutants` shard down. One was a mutated
constant that asked for about 190 GB. The other was a mutated parser that kept pushing
words in a loop. Each time the test binary filled the 16 GB runner, and GitHub reported
"the hosted runner lost communication". That shard left no record, so `check-full` gave
the change no score. A mutant like this has broken the code, and the tests would have
noticed, but the runner died before the tests could fail.

The `ubuntu-latest` runner has 4 vCPUs, 15983 MB of memory and 3071 MB of swap.
`vm.overcommit_memory` is 0, so the kernel grants any single request smaller than memory
plus swap, about 19 GB, and a request that size is then written to page by page.
`scripts/mutation-gate.mjs` runs two mutants at a time there.

Measured on that runner on 2026-12-07, while the whole suite ran at the mutants job's build
settings, each test binary's peak was:

| Process | Peak address space | Peak resident |
|---------|--------------------|---------------|
| largest test binary (`ccworld-term` unit tests) | 2.03 GiB | 89 MiB |
| largest resident test binary (`ccworld` unit tests) | 0.78 GiB | 453 MiB |
| rustc | 2.42 GiB | 1.32 GiB |

## Decision

The `mutants` job sets `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER` to
`prlimit --as=6442450944 --core=0 --`. Cargo then starts every test binary through
`prlimit`, which does two things:

- it limits that process's address space to 6 GiB, and anything the test binary starts
  inherits the limit;
- it switches off its core dump.

When a runaway mutant reaches the limit, its allocation fails and Rust aborts with "memory
allocation of N bytes failed". That test binary fails, cargo-mutants counts the mutant as
caught, and the shard goes on to the next one. The compiler, the linker, cargo-mutants and
the gate script are not limited.

The core dump has to be off for this to work. The runner sends core dumps to
`systemd-coredump`. Without `--core=0`, each aborted process spent its 20-second test
timeout writing a 4 GiB core. Meanwhile it still held its memory, 9 GB for two of them, and
the mutant was scored as a timeout. With `--core=0` both such mutants were caught within
2.5 s.

Why 6 GiB:

- The limit is three times the largest legitimate test binary measured above.
- In the worst case two test binaries sit at the limit at once, which is 12 GiB. That leaves
  about 4 GB on the runner for the builds and the system.

The limit cannot hide a mistake. cargo-mutants first runs the unmutated suite under the
same limit. A limit that is too low fails that baseline run, and the gate then fails with
exit 2 instead of scoring anything.

Tested on CI with a throwaway pull request that was never merged. It added a loop that a
mutant turns into endless pushing, and a size that a mutant turns into 12 GiB. All 13
mutants were caught in 9 s:

- the two endless loops in 2.4 and 2.5 s, failing at an 8 GiB request;
- the 12 GiB request in 0.1 s.

The shard recorded its counts as usual.

## Alternatives

- `ulimit -v` on the whole step. This would also limit rustc, the linker and Node. Those
  reserve large ranges of virtual memory they never use, so the limit would have to be
  high enough for them, which is too high to help the test binaries.
- A cgroup memory limit (`systemd-run --scope -p MemoryMax=...`) around `make mutants`. When
  the kernel kills a process for exceeding the limit, systemd's default `OOMPolicy=stop`
  stops the whole scope. That kills cargo-mutants, so the shard fails rather than the one
  mutant. The scope also needs `sudo`, which strips the environment the gate reads
  (`MUTATION_SHARD`, `BASE_REF`) and leaves files in `target/` owned by root.
- A shorter test timeout. A loop that allocates fills 16 GB in seconds, long before any
  timeout that normal tests could live with.
- Larger runners. The owner has ruled them out.

## Consequences

- A mutant that allocates without bound now counts as caught within seconds, and the other
  mutants in its shard still run.
- The limit applies only to CI's `mutants` job. `make pre-push` runs locally on macOS, which
  has no `prlimit` and does not enforce address-space limits. A local run is guarded by
  watching the machine's memory instead.
- Doctests do not run through cargo's runner, so they are not limited. None exist yet.
- If a test ever needs more than 6 GiB of address space, the baseline run will fail loudly.
  At that point, raise the limit here and in `ci.yml` together, keeping two test binaries at
  the limit within the runner's memory.
