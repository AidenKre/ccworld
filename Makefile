# Check commands for ccworld.
#
# CONSTRAINTS.md is the source of truth for what each check enforces and why. These
# targets mirror its "Checked by" column; if the two disagree, CONSTRAINTS.md wins.
#
#   make check-fast   after an edit                floor guard, format                    (seconds)
#   make check-task   before handing work back     + lint, docs, the whole suite, secrets   (under 90 s)
#   make pre-push     before the first push      + mutation testing of the diff, niced, 2 jobs
#   make check-full   before a pull request, in CI + the whole suite with coverage, mutation testing,
#                                                    dependency policy

BASE ?= origin/main
# Set by the agent hook and by CI's required job; see scripts/floor-guard.mjs.
GUARD_FLAGS ?=
LCOV := target/lcov.info

# Tests never see the real machine. They get an empty home directory, no terminal socket
# and no configuration directories, so a test that depends on the developer's own files
# or on a running terminal fails here instead of passing by accident. Cargo and rustup
# keep their real directories, because those live in the home directory too.
TEST_HOME := $(CURDIR)/target/test-home
HERMETIC = rm -rf "$(TEST_HOME)" && mkdir -p "$(TEST_HOME)" && env \
	-u KITTY_LISTEN_ON -u KITTY_WINDOW_ID -u KITTY_PID -u CLAUDE_CONFIG_DIR \
	-u XDG_CONFIG_HOME -u XDG_DATA_HOME -u XDG_STATE_HOME -u XDG_CACHE_HOME -u XDG_RUNTIME_DIR \
	CARGO_HOME="$${CARGO_HOME:-$$HOME/.cargo}" RUSTUP_HOME="$${RUSTUP_HOME:-$$HOME/.rustup}" \
	HOME="$(TEST_HOME)"

# The one coverage run and the one verdict on it, whether the suite runs whole or in parts.
# `--cargo-profile` is the build profile; to `cargo llvm-cov nextest`, `--profile` names a
# nextest profile.
COVERAGE_RUN = $(HERMETIC) LLVM_PROFILE_FILE_NAME='ccworld-%8m.profraw' \
	cargo llvm-cov nextest --cargo-profile ci --all-features --locked --lcov
COVERAGE_JUDGE = diff-cover $(LCOV) --compare-branch $(BASE) --include-untracked --fail-under 80

.PHONY: check-fast check-task check-full check-full-checks check-static pre-push guard fmt lint docs test test-suite test-changed coverage coverage-part coverage-judge mutants mutants-baseline warm-mutants secrets deps

check-fast: guard fmt
check-task: check-fast lint docs test-suite secrets
# coverage runs every test test-suite would, so check-full does not run them twice.
check-full: check-full-checks mutants
# Everything in check-full but mutation testing. CI runs it beside the mutation shards: check-static
# and the coverage parts on runners of their own (docs/decisions/0087, 0109), and check-full's job
# there sums both.
check-full-checks: check-static coverage
check-static: check-fast lint docs secrets deps

# Before the first push of a pull request: check-task, then mutation testing of the diff alone, at
# the lowest priority and two jobs so the machine stays usable. Judged by CI's rule and minimum.
# The mutant copies go to a new temporary folder outside the repository, since some tests need one
# that no git repository holds. It is removed when the run ends or is interrupted. Exit 3 from the
# gate means the change has too many mutants to run here: split it.
pre-push:
	nice -n 19 env CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 NEXTEST_TEST_THREADS=2 $(MAKE) check-task
	tmp="$$(mktemp -d)" || exit 1; \
	trap 'rm -rf "$${tmp:?}"' EXIT; trap 'exit 130' INT; trap 'exit 143' HUP TERM; \
	$(HERMETIC) nice -n 19 env TMPDIR="$$tmp" MUTATION_JOBS=2 node scripts/mutation-gate.mjs --base $(BASE) --min 80

guard:
	node scripts/floor-guard.mjs --base $(BASE) $(GUARD_FLAGS)

fmt:
	cargo fmt --all --check

# The second run is the build a normal install gets, which no --all-features stage compiles.
lint:
	cargo clippy --all-targets --all-features --locked -- -D warnings
	cargo clippy --all-targets --locked -- -D warnings

# Doc comments must build, and every link in them must resolve.
docs:
	RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --all-features --locked --quiet

# The plain test run, for platforms where only the tests are checked. nextest runs every test
# binary's tests in one pool, and runs no doctests, so cargo test runs those.
test:
	$(HERMETIC) cargo nextest run --all-features --locked
	$(HERMETIC) cargo test --doc --all-features --locked

# The whole suite, built with the `ci` profile as the coverage run and the mutation gate are.
test-suite:
	$(HERMETIC) cargo nextest run --cargo-profile ci --all-features --locked

# The unit tests of the changed modules and every integration test, in no stage; see
# scripts/test-changed.mjs.
test-changed:
	$(HERMETIC) node scripts/test-changed.mjs --base $(BASE)

# One test run produces both the verdict and the coverage report (docs/decisions/0103).
# It builds with the `ci` profile of Cargo.toml, as the mutation gate does.
# nextest gives every test its own process and so its own coverage counters: in one process the
# lib tests' threads write the same counters, and on some runners that took the lib tests from
# about 750 s to 1,700 s, past the full-checks job's 30 minute limit. Pooled, merging names keep
# the profiles to a few files per binary instead of one per test process.
coverage:
	$(COVERAGE_RUN) --output-path $(LCOV)
	$(COVERAGE_JUDGE)

# CI splits the same run over several runners (docs/decisions/0109). Part k of n runs every n-th
# test and writes its own report; coverage-judge adds all n up and judges the sum, and fails if
# one is missing or measured other code.
COVERAGE_PART ?=
COVERAGE_PARTS ?= target/coverage-parts

coverage-part:
	mkdir -p "$(COVERAGE_PARTS)"
	$(COVERAGE_RUN) --partition count:$(COVERAGE_PART) \
		--output-path "$(COVERAGE_PARTS)/lcov-$(subst /,-of-,$(COVERAGE_PART)).info"

coverage-judge:
	mkdir -p $(dir $(LCOV))
	node scripts/merge-lcov.mjs "$(COVERAGE_PARTS)" $(LCOV)
	$(COVERAGE_JUDGE)

# CI's one run of the unmutated tree for the mutation shards, which skip their own baseline: the
# tree they mutate (the CI checkout, or a copy as cargo-mutants makes it), built and tested as a
# mutant of it would be.
mutants-baseline:
	$(HERMETIC) node scripts/mutation-gate.mjs --base $(BASE) --baseline-only

# CI's build on a push to main, saved for the mutation jobs of pull requests to start from: every
# package built as a mutant of it is, with no test run and nothing judged.
warm-mutants:
	$(HERMETIC) node scripts/mutation-gate.mjs --build-only

# Breaks the changed code on purpose and counts how many of the breaks a test notices.
mutants:
	$(HERMETIC) node scripts/mutation-gate.mjs --base $(BASE) --min 80

secrets:
	gitleaks dir . --redact --no-banner --verbose

# Not a check, and in no stage: the random tester (crates/ccworld/tests/hunt). It draws runs from
# seeds, holds every tick to the shared rules and prints one `seed=N rule=R steps=K` line plus a
# shrunk repro per failure. Niced, on two threads, and it waits while another worktree compiles.
# HUNT_SECS (default 600), HUNT_CASES, HUNT_SEED and HUNT_THREADS set the run.
HUNT_SECS ?= 600
.PHONY: hunt
hunt:
	$(HERMETIC) HUNT_SECS=$(HUNT_SECS) HUNT_CASES=$(HUNT_CASES) HUNT_SEED=$(HUNT_SEED) \
		HUNT_THREADS=$(HUNT_THREADS) CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=true \
		CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true nice -n 19 \
		cargo test --release -p ccworld --test hunt hunt_from_the_environment -- --nocapture

# Not a check: writes the animation gallery to target/gallery/README.md for looking at by eye.
.PHONY: gallery
gallery:
	cargo run --release --features gallery --example gallery -- target/gallery

# Not a check: rewrites the README's pictures in docs/media/ from the code, and fails when
# one is over the size budget of docs/decisions/0013-readme-media-is-committed.md.
.PHONY: readme-media
readme-media:
	cargo run --release --features gallery --example gallery -- --readme docs/media

deps:
	cargo deny --all-features check

# Runs the real binary in a real pseudo-terminal. Not part of check-full until the owner agrees.
.PHONY: e2e
e2e:
	cargo build --release --locked
	python3 -I scripts/e2e-pty.py target/release/ccworld

# Not a check: installs ccworld where `cargo install --path crates/ccworld --locked` does, built
# with profile-guided optimisation (docs/decisions/0170). FEATURES=dev installs the dev build. An
# instrumented build runs the bench in an empty home, then the installed build is made from what
# it ran. All of it is made in one temporary directory, removed however the run ends.
FEATURES ?=
# What the training paints besides the two live runs, which have the default snow and no ice:
# half-iced and frozen sea, the full fleet, and heavy snow, at a large and at the smallest window.
# Each is counted in frames, not seconds, so it costs a few seconds of the build.
PGO_SCENARIOS ?= 680x200/basic/half/5fps 680x200/full/frozen/5fps 680x200/basic/open/heavy/5fps \
	136x40/basic/half/5fps 136x40/full/frozen/10fps 136x40/basic/open/heavy/5fps
INSTALL = cargo install --path crates/ccworld --locked $(if $(FEATURES),--features "$(FEATURES)")

# The first build gets the bench from `--cfg`, not from a feature: Cargo names symbols by the
# features asked for, and a profile is matched to code by symbol name. Its build script is
# instrumented too: what that wrote is removed, so that a training run which writes nothing fails
# the merge instead of installing a build with no profile.
.PHONY: install
install:
	@set -e; \
	profdata="$$(dirname "$$(rustc --print target-libdir)")/bin/llvm-profdata"; \
	if [ ! -x "$$profdata" ]; then \
		echo "make install: there is no llvm-profdata at $$profdata" >&2; \
		echo "It comes with llvm-tools-preview, which rust-toolchain.toml lists. Install it with:" >&2; \
		echo "  rustup component add llvm-tools-preview" >&2; \
		exit 1; \
	fi; \
	tmp="$$(mktemp -d)"; \
	trap 'rm -rf "$${tmp:?}"' EXIT; trap 'exit 130' INT; trap 'exit 143' HUP TERM; \
	mkdir "$$tmp/home"; \
	export CARGO_TARGET_DIR="$$tmp/target"; \
	RUSTFLAGS="$$RUSTFLAGS -Cprofile-generate=$$tmp/raw --cfg feature=\"dev\"" \
		$(INSTALL) --root "$$tmp/instrumented"; \
	rm -rf "$${tmp:?}/raw"; \
	for size in 680x200 136x40; do \
		echo "make install: training on the bench at $$size for 30 s"; \
		env -i HOME="$$tmp/home" TMPDIR="$$tmp" PATH=/usr/bin:/bin LANG=en_US.UTF-8 \
			"$$tmp/instrumented/bin/ccworld" bench --live 30 --size "$$size" >/dev/null; \
	done; \
	for name in $(PGO_SCENARIOS); do \
		echo "make install: training on the bench scenario $$name"; \
		env -i HOME="$$tmp/home" TMPDIR="$$tmp" PATH=/usr/bin:/bin LANG=en_US.UTF-8 \
			"$$tmp/instrumented/bin/ccworld" bench --scenario "$$name" --frames 300 >/dev/null; \
	done; \
	"$$profdata" merge -o "$$tmp/merged.profdata" "$$tmp/raw"; \
	RUSTFLAGS="$$RUSTFLAGS -Cprofile-use=$$tmp/merged.profdata" $(INSTALL)
