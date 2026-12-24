# Constraints

Last reviewed: 2026-12-03 by @AidenKre

This file is ccworld's quality bar: what a change must satisfy before it lands, and the
command that decides. Most of the code here is written by agents and not read line by line,
so the bar is enforced by checks, not by review. Every rule has a reason beside it. A rule
whose reason no longer holds should be changed here, in the open, not worked around.

## Running the checks

| Stage | When | Budget | What runs |
|-------|------|--------|-----------|
| `make check-fast` | after every edit | under 5 s | floor guard, format |
| `make check-task` | before work is handed back | under 90 s | `check-fast`, then lint, doc build, the whole test suite (`make test-suite`), secret scan |
| `make check-full` | before a pull request, and in CI on every pull request and week; a push to `main` runs it without mutation testing | no limit | `check-task`'s checks, with the suite run under coverage of changed lines in place of `make test-suite`, then mutation testing of changed code and dependency policy |

The budgets are the reason each check sits where it does: a check that stalls the edit loop
gets switched off, and a switched-off check is worse than none because the bar still looks
like it exists. A check that outgrows its budget moves one stage later; it is not deleted.

In Claude Code the first two stages run by themselves (`.claude/settings.json` calls
`scripts/agent-hook.sh`). Any other agent or person runs the `make` targets by hand.

Tools: the Rust toolchain pinned in `rust-toolchain.toml` (installed by `rustup toolchain
install`), Node 18 or later (for the scripts in `scripts/`), and `cargo-llvm-cov`,
`cargo-mutants`, `cargo-nextest` (which runs the tests of each mutant), `cargo-deny`, `gitleaks`
and `diff-cover` (`brew install cargo-llvm-cov cargo-mutants cargo-nextest cargo-deny gitleaks`, then
`uv tool install diff-cover` or `pipx install diff-cover`). A missing tool fails the check;
it never counts as a pass.

## Floor (always enforced)

Checked on the lines a change touches by `make guard` (`scripts/floor-guard.mjs`), at every
stage. These are the cheap roads to a green build, and none of them is allowed.

- No new suppressions: `#[allow]`, `#[expect]`, `rustfmt::skip`, coverage exclusions, `gitleaks:allow`, a `.gitleaksignore` entry
- No unfinished work: `todo!()`, `unimplemented!()`, or a comment marking work still to do where the implementation should be
- No test made easier: none ignored, commented out or deleted, and no assertion taken out of a test that stays
- No commented-out code: version control remembers it; a comment that is really dead code misleads whoever reads it next
- Source files are at most 500 lines: past that a file holds several jobs, and anyone changing one of them has to read all of it
- No secrets in source
- No absolute home-directory paths: nothing may tie the code to one machine, and such a path is the mark of a file copied from a real session
- No real session data in the repository: fixtures are written by hand or scrubbed, because this repository is public and transcripts hold private work
- This file and the checkers' configuration are not weakened to make a change pass

## Enforced

| Dimension | Rule | Why | Checked by | Stage |
|-----------|------|-----|------------|-------|
| Format | Zero differences from `rustfmt`'s default style | Diffs stay about the change; nobody argues style | `make fmt` (`cargo fmt --check`) | fast |
| Types and lint | Zero warnings from the compiler and from the lint policy below | See the policy | `make lint` (`cargo clippy -D warnings`) | task |
| Doc comments | Every module, and every item another module can see, has one; every link in them resolves | Agents arrive with no memory of the code. The module comment is how the next one learns what a file is for without reading all of it | `make lint` (`missing_docs_in_private_items`), `make docs` (`cargo doc -D warnings`) | task |
| Tests | Every test passes, on Linux and on macOS | It must not be locked to one machine | `make test-suite` (`cargo nextest` with the `ci` profile, the whole suite); the whole suite in `make coverage` (`cargo llvm-cov`), and `make test` (`cargo nextest`, then the doctests) on macOS in CI | task, CI |
| Test isolation | Tests run with an empty home directory, no terminal socket and no configuration directories | A test that reads the developer's own sessions or talks to a running terminal passes on one machine by accident and proves nothing | the `HERMETIC` wrapper in `Makefile`, around every test run | task, CI |
| Coverage | Changed lines ≥ 80% covered | High enough that new behaviour needs a test, low enough to leave room for thin glue such as `main`. It runs in CI because it needs the whole suite instrumented, which took 372 to 752 s, far past check-task's 90 s | `make coverage` (`diff-cover` over the report the test run already wrote) | CI |
| Assertion quality | ≥ 80% of the mutants in changed code are caught by a test | Coverage shows a line ran, not that anything checked it. The agent writes both the code and its tests, so this is the check that the tests would notice the code breaking. 80 matches coverage and leaves room for the few breaks no test can sensibly observe | `make mutants` (`cargo-mutants` on the diff, scored by `scripts/mutation-gate.mjs`) | CI, on pull requests and the weekly run, not on a push to `main` (decision 0089) |
| Secrets | No finding | The repository is public | `make secrets` (`gitleaks`, always with `--redact`) | task |
| Dependencies: advisories | No RustSec advisory and no yanked version in the dependency tree | A vulnerability database is an outside opinion the code cannot argue with; it also changes while the code stands still, hence the weekly run | `make deps` (`cargo deny`) | CI |
| Dependencies: licences | Only the permissive licences listed in `deny.toml` | ccworld is MIT and ships as one binary | `make deps` | CI |
| Dependencies: sources | crates.io only, no wildcard versions | Builds must be repeatable | `make deps` | CI |
| Dependencies: additions | Every new dependency is reported for the owner to approve | Each one is permanent weight in a program meant to be light, and one more party to trust. The standard library comes first | `make guard` | every stage |
| Toolchain | Built and checked with the one version in `rust-toolchain.toml` | A new compiler brings new lints; moving the pin is a change of its own, never a side effect | `rustup` reads the file | every stage |
| Merging | `main` changes only through a pull request whose `check-full` run passed and whose `test-macos` run did not fail. A `test-macos` that ran must pass. One that got no runner (cancelled with zero steps) counts only if the whole suite (`make test`) passed on the owner's Mac at that exact commit, and the pull request names the commit, the command and the result (docs/decisions/0194) | Without this the checks are a notice, not a gate | GitHub branch protection on `main`; whoever merges, for a `test-macos` that got no runner | merge |

### Lint policy

The levels live in the root `Cargo.toml` under `[workspace.lints]`, with thresholds in `clippy.toml`. They are
warnings there and errors in the checks.

| Group | Lints | Why |
|-------|-------|-----|
| No unsafe code | `unsafe_code` is forbidden | Nothing ccworld does needs it, and `forbid` cannot be overridden lower down |
| No panics outside tests | `unwrap_used`, `expect_used`, `panic`, `unreachable`, `todo`, `unimplemented`, `string_slice`, `exit` | ccworld runs all day in a full-screen terminal; a panic or a hard exit leaves that terminal broken. `string_slice` is here because names come from the file system and are not always ASCII |
| One writer to the terminal | `print_stdout`, `print_stderr`, `dbg_macro` | A stray print lands in the middle of a frame |
| No discarded errors | `let_underscore_must_use`, with the compiler's own `unused_must_use` | The Rust form of an empty catch block |
| Visible suppressions | `allow_attributes`, `allow_attributes_without_reason` | A suppression must say why, and must stop compiling once it is no longer needed |
| Documented seams | `missing_docs_in_private_items`, narrowed in `clippy.toml` to modules and items visible outside their module | Private helpers are exempt on purpose: a comment forced onto every function is noise |
| Pedantic | all of `clippy::pedantic` except the three below | It catches lossy casts (a negative coordinate turned into a huge index), needless copies and unclear code while they are cheap to fix |
| Function size | at most 100 lines and at most 7 arguments | Past that a function is doing several jobs |

Switched off, for the whole project: `cast_precision_loss` (integer to float is routine in
drawing code and the loss is irrelevant at screen sizes), `must_use_candidate` and
`missing_errors_doc` (both are for published libraries; this is an application).

## Conventions (written, not checked)

No tool can judge these, so they rest on the agent following `AGENTS.md` and on review. They
are listed here so that nobody mistakes them for enforced rules.

- A bug fix comes with a test that fails without the fix.
- A comment says why, never what: a constraint, a measured number, the cause of a workaround. No narration of the code, no history of how it changed.
- One logical change per commit and per pull request, with the reason in the message.
- A choice that constrains future code gets a record in `docs/decisions/`.

## Decided, not yet enforced

These come from the design and are binding on new code, but nothing checks them yet. Each
names what will. Until then they are judged in review, and that is a weaker guarantee.

| Rule | Why | Becomes enforced when |
|------|-----|-----------------------|
| Terminal-specific code sits behind one adapter; nothing outside it names a terminal or its protocols | Other terminals come later | The module layout exists: split it into its own crate so the compiler enforces the boundary |
| Reading another program's files happens in one module, which accepts unknown fields and survives missing ones | Those formats are undocumented and change between versions | The first reader lands: fixture tests for an old, a current and a damaged file |
| A full frame is painted, encoded and diffed well inside the tick | It has to be light enough to leave running | The renderer lands: measure it, record it below, hold it |
| At every window size the memory footprint stays under budget: footprint mean under 15 MB, footprint median under 15 MB, footprint p99 under 20 MB (1 MB = 1,000,000 B). The size to work against is 680 x 200 | It runs all day beside other programs. The large window is the hard case: what fits there fits in the smaller ones | Every size meets it and the bench runs in CI: `ccworld bench --live 60 --size 680x200 --check` already judges it, and fails today |
| At every window size the process stays under 58 million E-cycles a second of its own process (the old 2% of one core, restated; the goal is 40 million), where E-cycles are the cycles `proc_pid_rusage` reports minus its performance-core cycles, per second of wall time, with the process pinned to the efficiency cores by `taskpolicy -c background`; and a frame takes at most 15 ms at the 99th percentile (`frame_p99`, and `tick_p99` in the live bench) | CPU is battery and heat all day. Time on a core depends on which core macOS picks and at what clock: the same work read 1.75% to 3.2% of a core, while cycles pinned to the efficiency cores do not move with the placement. A frame has 100 to 200 ms, so one of 15 ms is not seen | A change is measured paired against its merge-base main, on one machine in one run, on a frozen synthetic fixture at 680 x 200, with `CCWORLD_SNOW_CATCH_UP=1` in both arms (a pinned copy otherwise skips the snow frames, decision 0166). Nothing in CI checks it: a runner does not give the counters |
| The targets for time, CPU and memory are for one machine: a MacBook Pro with the Apple M4 Pro chip, 12-core CPU, 16-core GPU and 24 GB of memory. A figure from another machine names it and is not judged against them | The same work takes another time and another share of a core on another chip, so a limit without its machine says nothing | Figures carry the name of the machine they were measured on; today nothing checks it |
| A performance figure is recorded with the window size (columns x rows) it was measured at, and a figure of the running app with memory (footprint mean, median, p99) and CPU together | Memory and CPU grow with the window, so a figure without its size can be compared with nothing, and one alone hides what was traded for it | `ccworld profile report` and `bench --live` print all of them now; nothing checks a figure written by hand |
| Changes to a person's own configuration are shown first, asked for, and reversible | It edits files that belong to the user | The setup command lands: a test that install followed by remove restores the file byte for byte |

## Measured, not yet enforced

Record the value, then refuse to get worse. A drop of more than 0.5 points is a finding; the
tolerance absorbs drift when an unrelated file moves the number.

Measured 2026-12-04 on an Apple M4 Pro, macOS 27.2.1, release binary, other agents' builds
not running (background system load about 130% of one core on 14 cores). The binary size, frame,
bytes, CPU, RSS and first-frame rows were measured again for task fu11 the same way, with no
cargo or rustc running (load average 1.0 to 1.5). Commands: `cargo
build --release -p ccworld --features dev`; `ccworld bench --frames 200` (272 x 80, 12 ships); `ccworld bench --live 60`
under `/usr/bin/time -l`; `ccworld hook` with HOME in a temporary directory.

| Metric | Today | Direction |
|--------|-------|-----------|
| Project line coverage | 99.05% (14,762 of 14,903 lines; the lcov of `make coverage`, all workspace members, all features, test code included) | must not fall |
| Crates in the dependency tree | 0 | each addition approved by the owner |
| Release binary size | 2,183,824 bytes (task fu11: +15,696 for the cell-remembering octant encoder) | must not grow without a reason |
| Frame cost, compose + diff | mean 423 to 426 us, p99 1,647 to 1,660 us over 3 runs of `ccworld bench` at 272 x 80, basic fleet, measured 2026-12-09 at load average 6 to 9 (budget: mean under 3 ms, p99 at most 15 ms) | must not grow |
| Changed cells per frame | mean 1,050 (4.8% of 21,760), p95 2,127, from `ccworld bench --frames 200` at 272 x 80, basic fleet, measured 2026-12-09 (budget: mean at most 10% at every window size; the owner decided on 2026-12-10, for the drifting snow of record 0112, a separate limit for light or medium snow in every benched window, 15% then, and no limit on changed cells with heavy or extra heavy, every other budget binding them; on 2026-12-12 the owner set it to at most 20% with light or normal snow (goal 15%), the hard limit being 20% and 15% the goal, and normal snow is the bench's default snow; scenes with no snow keep 10%) | must not grow |
| Output bytes per frame (bench) | mean 27,937, p95 63,575, max 237,004, from `ccworld bench --frames 200` at 272 x 80, basic fleet, measured 2026-12-09 (budget: mean under 100 KB = 100,000 B at every window size up to 4000 x 1000, the supported maximum, which the owner decided on 2026-12-09; larger windows are not supported and not measured; met at every size measured, see the per-size rows; the 272 x 80 bench test also keeps it under 40,000 B) | must not grow |
| Output bytes per frame (live, 20 sessions) | mean 28,150 to 28,151, p95 79,048 to 79,131, p99 237,345, max 279,567 over 2 runs of `ccworld bench --live 60` at 272 x 80, measured 2026-12-09 | must not grow |
| Frame cost per window size, full fleet at the plan limit | Measured 2026-12-09 on the tree with PR 260 (#222) merged and density scaling (record 0063), with `ccworld bench --frames 200` over 4 runs at load average 7 to 10, which inflates times. Mean compose + diff, p99: 136 x 40 203 to 211 us, 551 to 584 us; 204 x 60 339 to 351 us, 905 to 946 us; 272 x 80 502 to 519 us, 1,353 to 1,447 us; 408 x 120 942 to 959 us, 2,524 to 2,580 us (the budget of the frame-cost row above, mean under 3 ms and p99 at most 15 ms, holds at every size) | must not grow |
| Changed cells per frame per window size | Mean (share of the window's cells), p95: 136 x 40 434 (7.9%), 992; 204 x 60 686 (5.6%), 1,808; 272 x 80 1,040 (4.7%), 2,987; 408 x 120 2,004 (4.0%), 6,301 (budget: mean at most 10% at every size); the bench test pins each share to within 0.5 points. Since the snow row of issue 315 the bench's default scenes carry normal snow, and the pins are 136 x 40 12.5%, 204 x 60 9.1%, 272 x 80 5.5%, 408 x 120 3.1%, judged against the snow limit above. Measured outside the bench with the same 200 frames: 540 x 160 3,285 (3.8%), 10,776; 680 x 200 3,357 (2.4%), 11,048; 1000 x 400 3,502 (0.8%), 11,553; 4000 x 1000 3,667 (0.0%), 11,250 | must not grow |
| Output bytes per frame per window size (bench, full fleet) | Mean, p95, max: 136 x 40 13,505, 30,041, 51,148; 204 x 60 19,671, 51,221, 71,656; 272 x 80 28,186, 82,686, 103,962; 408 x 120 50,857, 160,350, 187,440. The same on every run. Budget: mean under 100,000 at every window size up to 4000 x 1000, the supported maximum (larger windows are not supported and not measured), and it is kept. Measured outside the bench with the same 200 frames after the snowfall, the alarm beam, the aurora and the far swell stopped growing past 540 x 160 cells (record 0063), by a one-off harness that calls the bench's own measure function with a size, since `ccworld bench` takes none: 540 x 160 80,536; 600 x 180 81,241; 680 x 200 82,456, p95 274,586, max 320,392; 1000 x 400 86,471, 295,068, 368,879; 2000 x 600 89,822; 4000 x 1000 93,690, 284,029, 640,987. Before that they were 97,051 at 600 x 180, 119,544 at 680 x 200, 299,135 at 1000 x 400, 891,648 at 2000 x 600 and 2,913,335 at 4000 x 1000. The bench test holds the four sizes under it, and a second test holds 680 x 200 over 80 counted frames | must not grow |
| Output bytes per frame per window size (open sea, basic fleet) | The worst case of the supported range, measured as the row above: mean, p95, max: 540 x 160 85,598, 214,309, 837,777; 600 x 180 91,736; 680 x 200 94,766, 211,314, 1,061,784; 720 x 210 95,522 (the highest measured); 800 x 240 95,331; 1000 x 400 90,852, 185,597, 1,080,170; 2000 x 600 88,007; 4000 x 1000 85,138, 180,251, 1,580,188. Before the far swell was thinned by the square of the odds, the same fleet was 98,212 at 680 x 200, 111,240 at 1000 x 400 and 117,016 at 4000 x 1000, and with the swell thinned by the odds alone 123,813 at 680 x 200 | must not grow |
| Scene build per window size | 136 x 40 4.1 ms; 204 x 60 9.5 ms; 272 x 80 17.0 to 17.3 ms; 408 x 120 38.8 to 39.3 ms (`ccworld bench`, 4 runs); outside the bench, one run each at load average 6 to 9: 680 x 200 110 ms, 1000 x 400 327 ms, 2000 x 600 1.1 s, 4000 x 1000 3.6 s; it runs on a resize, not on a tick | must not grow |
| Process RSS after each window size's bench phase | Includes every earlier phase of the same bench process, so it is not a per-size figure, and macOS `ps` gives the current size, not a peak. After 136 x 40 24.8 to 26.4 MB; after 204 x 60 25.6 to 26.7 MB; after 272 x 80 25.6 to 29.1 MB; after 408 x 120 35.5 to 37.7 MB; the whole bench process peaks at 35.7 MB (`/usr/bin/time -l`). The 408 x 120 step (about 10 MB over the phase before) is the one that shows a size's own memory | must not grow |
| Process CPU, live bench 60 s | 8.6 to 8.7 billion instructions retired over 3 interleaved runs of the tree of PR 49 (now main), against 8.9 to 9.0 billion for the main before it, about 3% fewer; 0.56 to 0.65 s of CPU (user + sys) = 0.9% to 1.1% of a core, with the main before it alongside at 0.52 to 1.00 s, so the noise of a run is about 2x. The earlier 1.7% to 2.1% (1.02 to 1.26 s) was taken at load average about 3 and is inflated by it; 0.9% to 1.1% is a quieter-machine figure (load average 2.8 at the start of these runs, 12 at the end), not a code gain, and only the instruction counts compare across the two. Budget: under 2%. 5.4 billion of the instructions, 0.23 s of each run, are the 100-frame bench and the transcript reads at start; the rest is 55 million instructions a second. Busy samples of the main thread: compose 58% (`Encoder::encode` with `two_colours` and `mean` 24%, scene painting 24%), diff 22%, session and event polling 19% | must not grow |
| Peak RSS, live bench 60 s | 26.5 to 26.9 MB over 3 runs (sampled 17.7 to 25.2 MB while running; flat) | must not grow |
| First frame, 20 x 2 MiB transcripts | 141 to 147 ms (budget: at most 500 ms) | must not grow |
| `ccworld hook`, 5 MB payload | median 8.3 ms, max 10.9 ms over 10 runs (budget: at most 50 ms) | must not grow |
| `ccworld hook`, 20 calls/s for 60 s (1,200 calls of 1.7 KB, 4 sessions) | per call mean 8.61 ms, p99 12.45 ms, max 13.32 ms; 6.35 s CPU in all; 175,800 bytes written; 1,200 of 1,200 lines intact | must not grow |
| JSON, one 4 MiB string-heavy line | 3,051 to 3,110 us (budget: at most 40 ms) | must not grow |
| JSON, 10,000 lines of 320 B | 5,129 to 5,393 us (budget: at most 20 ms) | must not grow |
| `make check-task` wall time | 69 s through the shared queue (queued 0 s, load average about 3.2) for a one-line change to `model::notify`, measured 2026-12-05 on the tree of PR 51 (budget: under 90 s; met). The lib suite alone, from CI's logs of that tree: 75.6 s in test-macos and 138.5 s in check-full (which runs it under coverage). The earlier "399 s OVER" for the gallery test was before PR 44 and no longer holds | must stay under 90 s |

## Not applicable

Web performance and accessibility scanners (Lighthouse, axe) need a URL, and ccworld is a
terminal program. They are left out, not forgotten.

## Exceptions

An exception lets one rule be broken in one place for a limited time. It needs an owner and
an expiry at most 90 days out: long enough to plan the fix, short enough to remember why.
At expiry it is fixed or renewed by the owner, never left to lapse silently.

| ID | Rule | Path | Reason | Owner | Expires |
|----|------|------|--------|-------|---------|

## Changing the bar

Tightening is always welcome and needs no ceremony. Loosening is a decision for the
repository owner, and it is meant to be loud:

- The floor guard reports any new exception, lowered number, removed rule, lint switched
  off, new dependency, or edit to a checker's configuration (`Makefile`, `clippy.toml`,
  `deny.toml`, `.gitleaks.toml`, `rust-toolchain.toml`, the CI workflow, and the scripts in
  `scripts/`).
- In CI that report is its own job, `bar-review`. It never fails: it writes the finding to
  the job summary and labels the pull request `bar-change`, and that label is the notice to
  the owner. It is deliberately not required for merging. The coordinating agent merges once
  every required check passes, and names the bar change in its report to the owner.
- A pull request that changes the bar (CONSTRAINTS.md, check targets, CI, test stages) does
  not merge until the owner approves it by adding the `owner-approved` label. The
  coordinator's merge script holds such pull requests until then. This is the only
  exception to the coordinator merging on its own. Nothing automated and no agent ever adds
  that label.
- CI mechanics (the workflow, Makefile targets, `scripts/`, test stages) may change freely in
  our own pull requests when each change makes CI measurably greener or faster. Getting
  green by deleting, skipping or ignoring a test, weakening an assertion, or lowering the
  80% coverage or mutation minimum is never allowed; a flaky test is fixed at its root.
- A change to the bar goes in its own commit, with the reason in the message. It never
  rides along with the feature that was failing.
- An agent that believes a rule is wrong for a case stops and says so. It does not add the
  suppression, skip the test, edit the number or add the exception row itself.
