// mutation-gate-common.mjs: what every module of the mutation gate (scripts/mutation-gate.mjs)
// shares: how it gives up, how it asks git and the environment cargo runs in. It must not know which
// mutants run or how a run is judged, and importing it runs no program and writes nothing.

import { execFileSync } from 'node:child_process';

// Says why the gate could not run, and exits 2.
export const bail = (msg) => {
  console.error('mutation-gate: ' + msg);
  process.exit(2);
};

// What `git args` printed, or null where it failed; with `diffExit`, status 1 is an answer too.
export const git = (args, { diffExit = false, encoding = 'utf8' } = {}) => {
  try {
    return execFileSync('git', args, { encoding, stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 256 * 1024 * 1024 });
  } catch (e) {
    return diffExit && e.status === 1 && typeof e.stdout === 'string' ? e.stdout : null;
  }
};

// Mutants are built with the `ci` profile of Cargo.toml, which the coverage run uses too; it says
// why it is optimised, debugged and linked as it is. Each mutant's build reuses the one before
// (incremental), which rust-cache switches off for the whole CI job, so it is switched back on
// here. A CARGO_PROFILE_* variable from outside would quietly change what a mutant is built as, so
// none is passed on.
// A local run (MUTATION_JOBS set by `make pre-push`) also caps the cores of every build and test
// run, because cargo-mutants' --jobs only limits how many mutants run at once.

// The cap a local run puts on jobs, cores and threads; 0 in any other run.
export const localJobs = Number(process.env.MUTATION_JOBS) || 0;
// The environment of every cargo run of the gate, built as said above.
export const cargoEnv = {
  ...Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('CARGO_PROFILE_'))),
  CARGO_INCREMENTAL: '1',
  ...(localJobs
    ? { CARGO_BUILD_JOBS: String(localJobs), RUST_TEST_THREADS: String(localJobs), NEXTEST_TEST_THREADS: String(localJobs) }
    : {}),
};
