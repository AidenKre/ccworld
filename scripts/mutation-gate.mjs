#!/usr/bin/env node
// mutation-gate.mjs: mutation testing on the lines a change touched, with a threshold.
//
// cargo-mutants does the work: it breaks the code in small ways (a `>` becomes `<`, a
// function returns 0) and runs the tests against each break. A break that no test notices is
// a "missed mutant", and it means the tests run that code without checking what it does.
// This script only builds the diff, runs cargo-mutants on it and applies the minimum score.
//
// Usage: node scripts/mutation-gate.mjs --min <percent> [--base <ref>]
// Exit:  0 the score meets the minimum, or the change has nothing to mutate
//        1 the score is below the minimum
//        2 the check could not run
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { availableParallelism } from 'node:os';

const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > -1 ? process.argv[i + 1] : undefined;
};
const bail = (msg) => {
  console.error('mutation-gate: ' + msg);
  process.exit(2);
};
const base = arg('--base') ?? 'origin/main';
const min = Number(arg('--min'));
if (!Number.isFinite(min) || min <= 0 || min > 100) bail('--min <percent> is required');

const git = (args, { diffExit = false } = {}) => {
  try {
    return execFileSync('git', args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 256 * 1024 * 1024 });
  } catch (e) {
    return diffExit && e.status === 1 && typeof e.stdout === 'string' ? e.stdout : null;
  }
};

const top = git(['rev-parse', '--show-toplevel'])?.trim();
if (!top) bail('not inside a git work tree');
process.chdir(top);
const mergeBase = git(['merge-base', base, 'HEAD'])?.trim();
if (!mergeBase) bail('no merge base against ' + base);

// The same view of the change as the floor guard: committed, staged, unstaged and untracked.
const tracked = git(['diff', mergeBase, '--', '*.rs']);
if (tracked === null) bail('could not diff against ' + mergeBase);
const untrackedFiles = git(['ls-files', '--others', '--exclude-standard', '--', '*.rs']);
if (untrackedFiles === null) bail('could not list untracked files');
const untracked = untrackedFiles
  .split('\n')
  .filter(Boolean)
  .map((f) => {
    const d = git(['diff', '--no-index', '/dev/null', f], { diffExit: true });
    if (d === null) bail('could not diff untracked file ' + f);
    return d;
  })
  .join('');
const diff = tracked + untracked;
if (diff.trim() === '') {
  console.log('mutation-gate: no Rust changes, nothing to mutate');
  process.exit(0);
}

// A report left by an earlier run must never be read as this run's result.
const outcomes = 'target/mutants.out/outcomes.json';
mkdirSync('target', { recursive: true });
rmSync('target/mutants.out', { recursive: true, force: true });
writeFileSync('target/mutants.diff', diff);

// Run one mutant per two cores, at most four. Serially, a 264-mutant change took 15 to over 30
// minutes on a 4-vCPU CI runner; each job also builds with every core and keeps its own copy of
// the tree, so more jobs than half the cores slow the builds down.
const jobs = String(Math.min(4, Math.max(1, Math.floor(availableParallelism() / 2))));
const run = spawnSync(
  'cargo',
  ['mutants', '--in-diff', 'target/mutants.diff', '--output', 'target', '--no-shuffle', '--jobs', jobs, '--all-features', '--', '--locked'],
  { stdio: 'inherit' },
);
if (run.error) bail('could not start cargo mutants: ' + run.error.message);
// 0: every mutant caught, or none found. 2: some missed. 3: some timed out. Anything else is a failure to run.
if (![0, 2, 3].includes(run.status)) bail('cargo mutants exited with ' + run.status);
if (!existsSync(outcomes)) {
  if (run.status !== 0) bail('cargo mutants reported findings but wrote no report');
  console.log('mutation-gate: the change has no code to mutate');
  process.exit(0);
}

let report;
try {
  report = JSON.parse(readFileSync(outcomes, 'utf8'));
} catch (e) {
  bail('could not read ' + outcomes + ': ' + e.message);
}
const { caught, missed, timeout } = report;
if (![caught, missed, timeout].every(Number.isInteger)) bail('unexpected report format in ' + outcomes);

// A mutant that makes the tests hang was noticed, so it counts as caught. A mutant that does
// not compile says nothing about the tests and is left out.
const judged = caught + missed + timeout;
if (judged === 0) {
  console.log('mutation-gate: no viable mutants in the change');
  process.exit(0);
}
const score = (100 * (caught + timeout)) / judged;
const line = `mutation-gate: ${caught + timeout} of ${judged} mutants caught (${score.toFixed(1)}%), minimum ${min}%`;
if (score >= min) {
  console.log(line);
  process.exit(0);
}
console.error(line);
console.error('Each MISSED line above is a change to the code that no test noticed. Add assertions that would; see target/mutants.out/missed.txt.');
process.exit(1);
