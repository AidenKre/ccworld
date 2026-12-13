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

In place, cargo-mutants, the confirm step and the unmutated tests run with
`GIT_CEILING_DIRECTORIES` set to the checkout's root (the gate's own git calls do not), so git
finds no repository from a crate and `build.rs` names every build `unknown`, as in a copy. Without
it a mutant would be named `<commit>-dirty` and the confirm step `<commit>`, and a test that fails
only on the first would catch every mutant.

The checkout must be clean (`git status`, untracked files included) before the run, or nothing
runs. After cargo-mutants, and again after the confirm step or the unmutated tests, a moved HEAD or
a tracked file that differs from it makes the gate exit 2 and record nothing; it restores no file.
cargo-mutants puts a source back with LF line ends, so a changed source with CRLF would fail this;
there is none. Where the only differences are new untracked paths that git does not ignore, the
gate prints each, removes exactly those (a link, not its target) and the directories that leaves
empty, checks that the tree is clean, and goes on.

A copy keeps such files and nothing looks: a mutant's junk stays for the later mutants of its job,
and the confirm step leaves that copy for a fresh one. In place the junk is removed only once
cargo-mutants has finished, so later mutants of the shard see it too, but it cannot fail the shard.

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
The mutated tree now has `.git` and `target/` where a copy had neither, as the coverage run's tree
does; code that looks for `.git` in the files themselves still finds it. Ignored files and empty directories that a
test leaves are not seen. A mutant that changes a tracked file still fails its shard, on every run
of that change; revisit if that happens for a mutant no test can be written against. Shards of 16 mutants or more still copy. The saving depends on a warm `target/`, which
this decision does not provide.
