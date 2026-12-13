# 0136. A mutation shard that runs one job mutates the CI checkout

Date: 2026-12-12
Status: accepted; adds to 0129

## Context
cargo-mutants copies the tree without `target/`, so a shard's first build is from nothing, 57 to
81 s. Copying `target/` too did not help: rustc's incremental cache is not reused at another path.
In one place a rebuild after a one-line edit takes 4.7 s, against 44 s cold.

## Decision
CI sets `MUTATION_IN_PLACE=1` on `mutants` and `mutants-baseline`. A shard that runs one job (under
16 mutants, 0114) then passes `--in-place` in place of `--jobs` and `--gitignore`, which it
conflicts with, and confirms its catches in the checkout. `mutants-baseline` computes the shard
size from the same count and proves the checkout when the shards will mutate theirs, a copy when
they will copy, which holds while both jobs run on runners with the same cores. The variable is honoured only with `GITHUB_ACTIONS=true` and without
`MUTATION_JOBS`: `make mutants` and `make pre-push` always copy.

The checkout must be clean (`git status`, untracked files included) before the run, or nothing
runs. It must be at the same commit and clean again after cargo-mutants, and after the confirm
step or the unmutated tests, or the gate exits 2 and records nothing. The gate restores nothing. cargo-mutants
puts a source back with LF line ends, so a changed source with CRLF would fail this; there is none.

## A mutant left in a source
cargo-mutants puts the source back after each mutant: after a test timeout, and after SIGINT,
SIGTERM or SIGHUP. SIGKILL, running out of memory, a lost runner or the job's time limit can leave
a mutant. If cargo-mutants alone dies, the gate fails on its exit and on the dirty checkout; if the
job dies, no record exists and `check-full` fails on the missing shard.

## Alternatives
- `--copy-target=true`: keeps `--jobs`, but the copy is at another path and rebuilds.
- In place wherever a local tree is clean: a killed run would leave a mutant in a developer's
  source, and edits made during the run would be tested or overwritten.
- Restoring a dirty checkout and going on: the outcomes may already depend on what changed.

## Consequences
The mutated tree now has `.git`, `target/` and the build's commit name (`-dirty` for a mutant)
where a copy had none, as the coverage run's tree does. A mutant or test that writes a file into
the tree, such as a path mutated to empty, now fails its shard where a copy kept it unseen, and
does so on every run of that change. Revisit if that happens for a mutant no test can be written
against. Shards of 16 mutants or more still copy. The saving depends on a warm `target/`, which
this decision does not provide.
