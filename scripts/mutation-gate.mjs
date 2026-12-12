#!/usr/bin/env node
// mutation-gate.mjs: mutation testing on the lines a change touched, with a threshold.
//
// cargo-mutants does the work: it breaks the code in small ways (a `>` becomes `<`, a
// function returns 0) and runs the tests against each break. A break that no test notices is
// a "missed mutant", and it means the tests run that code without checking what it does.
// This script only builds the diff, runs cargo-mutants on it and applies the minimum score.
//
// CI splits one run across runners (docs/decisions/0012, 0067). With --plan it lists the change's
// mutants and prints, as a JSON list, the shard numbers CI should run. With MUTATION_SHARD=k/n
// in the environment it runs cargo-mutants' shard k (0 to n-1) and only records the counts in
// target/mutants-shards/shard-k.json; with MUTATION_SHARDS_FROM=<dir> it runs nothing and
// judges the sum of every shard's record. With none of these it runs and judges the whole change.
//
// MUTATION_BASELINE=skip makes the gate run cargo-mutants without its unmutated baseline, with the
// fixed test timeout below; a local run (MUTATION_JOBS) keeps its baseline all the same. CI then
// proves the unmutated tree once instead of in every shard: --baseline-only copies the tree as
// cargo-mutants does and builds and tests it with a mutant's commands. With the baseline skipped
// nothing in the run itself has shown that the tree builds, and a tree that does not compile makes every mutant
// unviable, so an unsharded run whose listed mutants are all unviable fails instead of passing as
// empty. A shard whose mutants are all unviable proves the unmutated tree on its own runner before
// it records, because a runner that can build nothing looks the same and its mutants would drop out
// of the score. The sum of the shards has no such rule: each shard has proven what it could not
// judge, and a change whose mutants cannot compile has to pass.
//
// After a run it prints which test caught each mutant, read from cargo-mutants' log of that mutant.
// A shard that skipped the baseline then runs those tests on the unmutated tree, on its own runner,
// and records nothing if one of them fails there.
//
// Usage: node scripts/mutation-gate.mjs --min <percent> [--base <ref>]
//        node scripts/mutation-gate.mjs --plan [--base <ref>]
//        node scripts/mutation-gate.mjs --baseline-only [--base <ref>]
// Exit:  3 a local run (MUTATION_JOBS set) has more mutants than the local cap, and ran none
//        0 the score meets the minimum, the change has nothing to mutate, a shard recorded, a plan printed, or the unmutated tree passed
//        1 the score is below the minimum, the unmutated tree or a test that caught failed on it, or the baseline was skipped and every mutant of the whole change was unviable
//        2 the check could not run, or a shard's record is missing or does not match
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, readlinkSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { availableParallelism, tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';

const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > -1 ? process.argv[i + 1] : undefined;
};
const bail = (msg) => {
  console.error('mutation-gate: ' + msg);
  process.exit(2);
};
const base = arg('--base') ?? 'origin/main';
const plan = process.argv.includes('--plan');
const baselineOnly = process.argv.includes('--baseline-only');
const min = Number(arg('--min'));
if (!plan && !baselineOnly && (!Number.isFinite(min) || min <= 0 || min > 100)) bail('--min <percent> is required');

// A shard spends setup and a first build from nothing before its first mutant's tests (2.3 to 3.7
// minutes when it also ran the unmutated tests, which is when SHARD_AIM was chosen),
// so its time is that plus its mutants: shards are kept small, about SHARD_AIM mutants, to finish a
// change early (docs/decisions/0115). At 6 a shard with no missed mutant ends close to when the
// coverage parts and the macOS tests do; over recent change sizes, a simulation of the measured
// costs gained little at 5 and nothing below. No more than ONE_WAVE of them, because the account runs 20
// jobs at once and the coverage parts, the macOS tests and the unmutated run (mutants-baseline)
// need theirs; a shard past that only queues. A change too big for one wave gets one shard per PER_SHARD mutants, at most MAX_SHARDS,
// so that even a slow shard finishes in about 45 of the job's 60 minutes (docs/decisions/0067).
// In CI run 48408707205 (1,418 mutants, 16 shards of 83 to 89) only two shards finished, at 38
// and 39 s a mutant; the cancelled ones had reached at most 45 to 73 s a mutant, slowed by missed
// mutants (a full test run each) and timeouts (190 to 310 s each). 36 mutants at 73 s is 44
// minutes, 48 with setup.
const SHARD_AIM = 6;
const ONE_WAVE = 15;
const PER_SHARD = 36;
const MAX_SHARDS = 40;

// cargo-mutants' second job builds the tree from nothing before its first mutant (100 to 160 s in
// CI), which a short shard does not earn back. Same runner, 9 mutants: 242 and 296 s with one job,
// 272 and 338 s with two. At 32 and 33 mutants the two were within 12 s of each other, so the exact
// number here matters little; long shards keep two, so that a timeout stalls only one of them
// (docs/decisions/0114).
const TWO_JOBS_FROM = 16;

// Mutants are built with the `ci` profile of Cargo.toml, which the coverage run uses too; it says
// why it is optimised, debugged and linked as it is. Each mutant's build reuses the one before
// (incremental), which rust-cache switches off for the whole CI job, so it is switched back on
// here. A CARGO_PROFILE_* variable from outside would quietly change what a mutant is built as, so
// none is passed on.
// A local run (MUTATION_JOBS set by `make pre-push`) also caps the cores of every build and test
// run, because cargo-mutants' --jobs only limits how many mutants run at once.
const localJobs = Number(process.env.MUTATION_JOBS) || 0;
const cargoEnv = {
  ...Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith('CARGO_PROFILE_'))),
  CARGO_INCREMENTAL: '1',
  ...(localJobs
    ? { CARGO_BUILD_JOBS: String(localJobs), RUST_TEST_THREADS: String(localJobs), NEXTEST_TEST_THREADS: String(localJobs) }
    : {}),
};
// The test timeout of a run without a baseline, in place of cargo-mutants' five times the
// baseline's test time. Over 250 CI runs (1,118 shards) that came to at most 724 s. This stays at
// least 1.1 times the largest seen: a timeout counts as caught, so a shorter one raises the score.
const UNBASELINED_TIMEOUT_S = 900;
// The unmutated tests of one package may take this long in --baseline-only, half the timeout above:
// a mutant's tests share their runner with another's, and a suite near the timeout would count
// mutants as caught that nothing noticed. The slowest seen took 145 s. The variable only shortens it.
const BASELINE_LIMIT_S = Math.min(Number(process.env.MUTATION_BASELINE_LIMIT_S) || Infinity, UNBASELINED_TIMEOUT_S / 2);
// A local run with more mutants than this would run past about 15 minutes at the rate measured
// on 2026-12-04 (4.7 s a mutant with two jobs, 270 mutants in 21 minutes), so it exits 3
// without sampling or skipping any.
const LOCAL_MAX_MUTANTS = 150;
const SECONDS_PER_MUTANT = 6;
// The baseline build and the tree copy that run before the first mutant, measured at 3 minutes;
// the estimate below is per mutant and leaves them out.
const BASELINE_MINUTES = 3;
const TOO_BIG = 3;

// Whether any of `files` may give rustdoc a doctest: a code block in a doc comment (fenced, or
// indented after a blank doc line), a block doc comment or a doc attribute (which can include
// a Markdown file). A condition such as `#[cfg(doc)]` adds no doc text and does not count.
// It errs towards yes, which only costs speed; a doctest it missed would silently go untested.
const mayHoldDoctests = (files) => {
  if (files === null) return true;
  for (const file of files.split('\n').filter(Boolean)) {
    let text;
    try {
      text = readFileSync(file, 'utf8');
    } catch {
      return true;
    }
    let afterBlank = true;
    for (const line of text.split('\n')) {
      if (/#!?\[.*\bdoc\s*[=(]|^\s*doc\s*=|\/\*\*[^*/]|\/\*\*$|\/\*!/.test(line)) return true;
      const doc = /^\s*\/\/[/!](?!\/)(.*)$/.exec(line);
      if (!doc) {
        afterBlank = true;
        continue;
      }
      const content = doc[1].replace(/^ /, '');
      if (/```|~~~/.test(content) || (afterBlank && /^( {4}|\t)/.test(content))) return true;
      afterBlank = content.trim() === '';
    }
  }
  return false;
};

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
// A stale origin/main would make the diff include changes already merged, so fetch first. Offline
// the local origin/main is used, with a warning.
if (spawnSync('git', ['fetch', '-q', 'origin', 'main'], { stdio: 'ignore' }).status !== 0) {
  console.error('mutation-gate: warning: could not fetch origin/main; using the local origin/main');
}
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
const diffHash = createHash('sha256').update(diff).digest('hex');

// The mutants cargo-mutants would test for the diff, which it reads from target/mutants.diff.
const listMutants = () => {
  mkdirSync('target', { recursive: true });
  writeFileSync('target/mutants.diff', diff);
  const list = spawnSync('cargo', ['mutants', '--list', '--json', '--in-diff', 'target/mutants.diff', '--all-features'], {
    env: cargoEnv,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
    maxBuffer: 256 * 1024 * 1024,
  });
  if (list.error) bail('could not start cargo mutants: ' + list.error.message);
  if (list.status !== 0) bail('cargo mutants --list exited with ' + list.status);
  let mutants = [];
  // cargo-mutants prints nothing, and exits 0, when the diff touches no code it can mutate.
  try {
    if (list.stdout.trim() !== '') mutants = JSON.parse(list.stdout);
  } catch (e) {
    bail('could not read the list of mutants: ' + e.message);
  }
  if (!Array.isArray(mutants)) bail('cargo mutants --list did not print a list');
  return mutants;
};

if (plan) {
  const count = diff.trim() === '' ? 0 : listMutants().length;
  const aimed = Math.min(ONE_WAVE, Math.ceil(count / SHARD_AIM));
  const needed = Math.min(MAX_SHARDS, Math.ceil(count / PER_SHARD));
  const shards = Math.max(1, aimed, needed);
  console.error(`mutation-gate: ${count} mutants in the change, so ${shards} shard${shards === 1 ? '' : 's'}`);
  console.log(JSON.stringify([...Array(shards).keys()]));
  process.exit(0);
}

// The tests run under nextest (docs/decisions/0087): a caught mutant stops at its first failing
// test instead of finishing that test binary, and every binary's tests share one pool of threads.
// nextest runs no doctests, so a tree that may hold one is tested with cargo test, as before.
const chooseTestTool = () => {
  const tool = mayHoldDoctests(git(['ls-files', '-co', '--exclude-standard', '--', '*.rs'])) ? 'cargo' : 'nextest';
  if (tool === 'cargo') console.log('mutation-gate: a doc comment may hold a doctest, which nextest would not run; testing with cargo test');
  return tool;
};
// Under nextest the tests likeliest to notice run first: the picture test of each gallery entry whose
// pins the change moved, then the tests of each changed file's module, then those of its top module,
// then the rest. A caught mutant stops at its first failing test, and in name order the tests of a
// late module such as `world` ran only after nearly all the others. The order is all that changes: a
// mutant that survives still runs every test (docs/decisions/0113).
// The config also ends a test still running after 4 periods of 30 s, and nextest counts that as a
// failure: a mutant that makes one test loop or wait forever is caught in two minutes instead of
// holding its shard until the whole run times out. The limit is about ten times the longest test.
// A tool config file ranks below a .config/nextest.toml in the tree, so it overrides nothing there.
const PER_TEST_LIMIT = '[profile.default]\nslow-timeout = { period = "30s", terminate-after = 4 }\n';
const toolConfig = () => {
  const changed = [...diff.matchAll(/^\+\+\+ b\/(?:\S*?\/)?src\/(\S+)\.rs$/gm)]
    .map((m) => m[1].replace(/\/mod$/, '').split('/'))
    .filter((parts) => !['lib', 'main'].includes(parts[0]) && parts.every((p) => /^\w+$/.test(p)));
  const pins = ['diff', '--name-only', mergeBase, '--', '*/tests/data/anim/*.txt'];
  const moved = [pins, ['ls-files', '--others', '--exclude-standard', '--', '*/tests/data/anim/*.txt']]
    .flatMap((args) => (git(args) ?? '').split('\n'))
    .map((f) => /([a-z0-9-]+)\.txt$/.exec(f)?.[1].replaceAll('-', '_'))
    .filter(Boolean);
  const tier = (names, end, priority) =>
    names.length === 0
      ? ''
      : `[[profile.default.overrides]]\nfilter = 'test(/^(${[...new Set(names)].sort().join('|')})${end}/)'\npriority = ${priority}\n`;
  const config =
    PER_TEST_LIMIT +
    tier(moved.map((n) => `gallery::pins::${n}`), '$', 100) +
    tier(changed.map((p) => p.join('::')), '::', 90) +
    tier(changed.map((p) => p[0]), '::', 50);
  mkdirSync('target', { recursive: true });
  const file = resolve('target/mutants-nextest.toml');
  writeFileSync(file, config);
  return [`--tool-config-file=ccworld-gate:${file}`];
};
// What cargo-mutants 27.1.0 leaves out of the tree it copies (its src/copy_tree.rs): version
// control directories and its own reports anywhere, the target directory at the top, and, only
// because the run passes --gitignore=true, whatever git ignores.
const NOT_COPIED = new Set(['.git', '.hg', '.bzr', '.svn', '_darcs', '.jj', '.pijul', 'mutants.out', 'mutants.out.old']);
// The files of the checkout that such a copy holds.
const copiedFiles = () => {
  const list = (args) => {
    const out = git(['ls-files', '-z', '--exclude-standard', ...args]);
    if (out === null) bail('could not list the files to copy');
    return out.split('\0').filter(Boolean);
  };
  const ignored = new Set(list(['--cached', '--ignored']));
  return list(['--cached', '--others']).filter((file) => {
    const parts = file.split('/');
    if (ignored.has(file) || parts[0] === 'target' || parts.some((p) => NOT_COPIED.has(p))) return false;
    return lstatSync(file, { throwIfNoEntry: false }) !== undefined;
  });
};
const copyTree = () => {
  const to = mkdtempSync(join(tmpdir(), `cargo-mutants-${basename(top)}-`));
  for (const file of copiedFiles()) {
    const dest = join(to, file);
    mkdirSync(dirname(dest), { recursive: true });
    if (lstatSync(file).isSymbolicLink()) symlinkSync(readlinkSync(file), dest);
    else copyFileSync(file, dest);
  }
  return to;
};

const ANSI = /\x1b\[[0-9;]*m/g;
// The status line of a failed test, as nextest prints it and then as cargo test does.
const FAILING_TEST = [
  /^ +(?:FAIL(?: \+ LEAK)?|LEAK-FAIL|TIMEOUT|ABORT|SIG[A-Z0-9]+) +\[ *[\d.]+s\] +(?:\( *\d+\/\d+\) +)?(\S+) +(\S+)$/m,
  /^test (.+) \.\.\. FAILED$/m,
];
const PASSED_TEST = /^ +(?:PASS|LEAK) +\[ *[\d.]+s\] +(?:\( *\d+\/\d+\) +)?(\S+) +(\S+)$/gm;
// The first failed test the output of a test run names; cargo test names no binary.
const failedTest = (output) => {
  const [nextest, plain] = FAILING_TEST;
  const found = nextest.exec(output);
  if (found) return { binary: found[1], name: found[2] };
  const named = plain.exec(output);
  return named ? { name: named[1] } : null;
};
const shown = ({ binary, name }) => (binary ? `${binary} ${name}` : name);

// Builds and tests `tree`, which is unmutated, as cargo-mutants 27.1.0 (its src/cargo.rs) builds and
// tests a mutant of the package `name`: the same profile, features, nextest config and flags.
// `only` limits the run to those tests. With `capture` the output is returned as well as printed.
// `phase` is the one that failed, or null.
const testUnmutated = (name, { tool, tree, env, capture = false, only = null }) => {
  const runner = tool === 'nextest' ? ['nextest', 'run'] : ['test'];
  const profile = tool === 'nextest' ? '--cargo-profile=ci' : '--profile=ci';
  const testFlags = [...(tool === 'nextest' ? toolConfig() : []), '--locked'];
  const filter = only === null ? [] : ['-E', only.map((t) => `(binary_id(=${t.binary}) & test(=${t.name}))`).join(' | ')];
  const flags = [profile, '--verbose', `--package=${name}`, '--all-features'];
  const phases = [
    ['build', [...runner, '--no-run', ...flags], undefined],
    ['tests', [...runner, ...flags, ...filter, ...testFlags], BASELINE_LIMIT_S * 1000],
  ];
  const piped = { encoding: 'utf8', stdio: ['inherit', 'pipe', 'pipe'], maxBuffer: 256 * 1024 * 1024 };
  let output = '';
  for (const [phase, args, timeout] of phases) {
    const r = spawnSync('cargo', args, { cwd: tree, env, timeout, ...(capture ? piped : { stdio: 'inherit' }) });
    if (capture) {
      process.stdout.write(r.stdout ?? '');
      process.stderr.write(r.stderr ?? '');
      output = `${r.stdout ?? ''}\n${r.stderr ?? ''}`.replace(ANSI, '');
    }
    const timedOut = r.error?.code === 'ETIMEDOUT';
    if (r.error || r.status !== 0) return { phase, timedOut, output };
  }
  return { phase: null, timedOut: false, output };
};

// Builds and tests an unmutated copy of the tree, or `tree`, whole, for each package in `mutants`,
// one at a time. cargo-mutants names a package as name@version; the name alone selects the same
// workspace package. Returns what failed, naming the test where the output was captured, or null.
const proveUnmutated = (mutants, { tree = null, env = cargoEnv, capture = false } = {}) => {
  if (mutants.some((m) => typeof m?.package !== 'string')) bail('cargo mutants --list named no package for a mutant');
  const packages = [...new Set(mutants.map((m) => m.package))].sort();
  if (packages.length === 0) return null;
  const tool = chooseTestTool();
  const testEnv = { ...env, INSTA_UPDATE: 'no', INSTA_FORCE_PASS: '0' };
  const copy = tree ?? copyTree();
  try {
    for (const name of packages) {
      const { phase, timedOut, output } = testUnmutated(name, { tool, tree: copy, env: testEnv, capture });
      const failed = phase === 'tests' ? failedTest(output) : null;
      const named = failed ? `: ${shown(failed)} fails on an unmutated tree` : '';
      if (timedOut) {
        return `the tests of ${name} ran past ${BASELINE_LIMIT_S} s in an unmutated copy of the tree, too close to the ${UNBASELINED_TIMEOUT_S} s timeout of a mutant${named}`;
      }
      if (phase) return `the ${phase} of ${name} failed in an unmutated copy of the tree${named}`;
    }
    return null;
  } finally {
    if (tree === null) rmSync(copy, { recursive: true, force: true });
  }
};
const failUnmutated = (failed) => {
  if (failed === null) return;
  console.error(`mutation-gate: ${failed}. No mutant's result means anything until this passes.`);
  process.exit(1);
};

if (baselineOnly) {
  const mutants = diff.trim() === '' ? [] : listMutants();
  failUnmutated(proveUnmutated(mutants));
  console.log(mutants.length === 0 ? 'mutation-gate: no mutants in the change, so nothing to prove' : 'mutation-gate: the unmutated tree passes as a mutant of it would be tested');
  process.exit(0);
}

// A mutant that makes the tests hang was noticed, so it counts as caught. A mutant that does
// not compile says nothing about the tests and is left out.
// Summed shards have no missed.txt here, so their missed lines are printed with the verdict.
const baselineMode = process.env.MUTATION_BASELINE ?? 'run';
if (!['run', 'skip'].includes(baselineMode)) bail('MUTATION_BASELINE must be run or skip');
const baselineSkipped = baselineMode === 'skip' && !localJobs;
// Only a skipped baseline makes this a failure, and only in an unsharded run. With a baseline, a
// broken tree has already failed it, so mutants that are all unviable are just mutants that cannot compile.
const brokenTree = ({ caught, missed, timeout, unviable }) => baselineSkipped && unviable > 0 && caught + missed + timeout === 0;
const brokenTreeMessage = ({ unviable }) =>
  `mutation-gate: ${unviable} mutant${unviable === 1 ? ' was' : 's were'} listed, but none could be judged: all ${unviable} ${unviable === 1 ? 'is' : 'are'} unviable. ` +
  'The baseline was skipped, so a tree that does not compile cannot be told from mutants that do not compile. Build and test the tree, then run again with the baseline.';
const judge = ({ caught, missed, timeout, unviable = 0 }, missedLines = null) => {
  const judged = caught + missed + timeout;
  if (!fromShards && brokenTree({ caught, missed, timeout, unviable })) {
    console.error(brokenTreeMessage({ unviable }));
    process.exit(1);
  }
  if (judged === 0) {
    console.log('mutation-gate: no viable mutants in the change');
    process.exit(0);
  }
  const score = (100 * (caught + timeout)) / judged;
  const line = `mutation-gate: ${caught + timeout} of ${judged} mutants caught (${score.toFixed(1)}%), minimum ${min}%`;
  const out = score >= min ? console.log : console.error;
  for (const l of missedLines ?? []) out('MISSED   ' + l);
  out(line);
  if (score >= min) process.exit(0);
  const where = missedLines ? '' : '; see target/mutants.out/missed.txt';
  console.error(`Each MISSED line above is a change to the code that no test noticed. Add assertions that would${where}.`);
  process.exit(1);
};
const COUNTS = ['caught', 'missed', 'timeout', 'unviable'];

// cargo-mutants keeps each mutant's output in a log of its own, which CI neither prints nor
// uploads, so the test that caught it is read from there: the `test`, or `why` none can be named.
const catchingTest = (logPath) => {
  let log;
  try {
    log = readFileSync(join('target/mutants.out', logPath), 'utf8').replace(ANSI, '');
  } catch {
    return { why: 'no log to read' };
  }
  // The mutant's diff and its build come before the first result line, and the diff is source code
  // that may quote a status line.
  const built = /^\*\*\* result: .*$/m.exec(log);
  const test = built ? failedTest(log.slice(built.index + built[0].length)) : null;
  return test ? { test } : { why: 'no failing test named in its log' };
};
// Only a report: nothing found or missing here changes a count or the verdict. No more lines than
// CATCHERS_SHOWN, which is above PER_SHARD, so the shards of a change of up to about 1,440 mutants
// name every catch.
const CATCHERS_SHOWN = 40;
const reportCatchers = (mutants) => {
  if (!Array.isArray(mutants)) return;
  const all = mutants.filter((m) => m?.summary === 'CaughtMutant');
  for (const m of all.slice(0, CATCHERS_SHOWN)) {
    const { test, why } = catchingTest(m.log_path);
    console.log(`CAUGHT BY ${test ? shown(test) : `(${why})`}: ${m.scenario?.Mutant?.name ?? '(unnamed mutant)'}`);
  }
  if (all.length > CATCHERS_SHOWN) console.log(`mutation-gate: ${all.length - CATCHERS_SHOWN} more caught mutants are not listed`);
};

// The names a nextest filterset holds without quoting.
const BINARY_ID = /^[\w./:-]+$/;
const TEST_NAME = /^[\w:]+$/;
// The tests that caught, or timed out on, a mutant of this run, by package, or `unknown`: why they
// cannot all be named.
const caughtBy = ({ outcomes, caught, timeout }) => {
  const counted = Array.isArray(outcomes) ? outcomes.filter((m) => ['CaughtMutant', 'Timeout'].includes(m?.summary)) : [];
  if (counted.length !== caught + timeout) return { unknown: `the report describes ${counted.length} of the ${caught + timeout} mutants counted as caught` };
  const tests = new Map();
  for (const m of counted) {
    const { test } = catchingTest(m.log_path);
    if (!BINARY_ID.test(test?.binary ?? '') || !TEST_NAME.test(test.name)) {
      return { unknown: `no test can be named for ${m.scenario?.Mutant?.name ?? 'a caught mutant'}` };
    }
    const name = test.binary.split('::')[0];
    if (!tests.has(name)) tests.set(name, new Map());
    tests.get(name).set(shown(test), test);
  }
  return { tests };
};
const filesUnder = (dir, at = '') =>
  readdirSync(join(dir, at), { withFileTypes: true }).flatMap((entry) => {
    const path = at === '' ? entry.name : `${at}/${entry.name}`;
    if (path === 'target') return [];
    return entry.isDirectory() ? filesUnder(dir, path) : [path];
  });
const sameFile = (a, b) => {
  const links = [a, b].map((path) => (lstatSync(path).isSymbolicLink() ? readlinkSync(path) : null));
  if (links.some((link) => link !== null)) return links[0] === links[1];
  return readFileSync(a).equals(readFileSync(b));
};
// The first file in which `dir` is not the tree a copy of the checkout would be, or null.
const difference = (dir) => {
  const extra = new Set(filesUnder(dir));
  for (const file of copiedFiles()) {
    if (!extra.delete(file) || !sameFile(file, join(dir, file))) return file;
  }
  return extra.values().next().value ?? null;
};
// A scratch directory cargo-mutants left in `home`, which holds a build already, if its sources are
// the checkout's: a mutant it did not undo would otherwise pass for the unmutated tree.
const leakedTree = (home) => {
  for (const name of readdirSync(home).filter((n) => n.startsWith('cargo-mutants-')).sort()) {
    const differs = difference(join(home, name));
    if (differs === null) return join(home, name);
    console.log(`mutation-gate: ${name} differs from the checkout in ${differs}`);
  }
  console.log('mutation-gate: no scratch directory holds the sources of the checkout, so confirming in a fresh copy');
  return null;
};
// With the baseline skipped nothing has shown that this runner passes the tests that caught, and a
// test that fails only here makes every mutant look caught. So each of them runs again, on the
// unmutated tree, as the mutants ran it; where they cannot all be named and seen to pass, the whole
// suite runs. Returns what failed, or null.
const confirmCatches = (report, listed, home, env) => {
  if (report.caught + report.timeout === 0) return null;
  if (listed.length === 0) return 'mutants were caught, but cargo mutants --list named none to take the packages from';
  let { tests, unknown } = caughtBy(report);
  const tree = leakedTree(home) ?? copyTree();
  try {
    const tool = chooseTestTool();
    const testEnv = { ...env, INSTA_UPDATE: 'no', INSTA_FORCE_PASS: '0' };
    for (const [name, byName] of tests ?? []) {
      const wanted = [...byName.keys()].sort();
      console.log(`mutation-gate: running the ${wanted.length} test(s) of ${name} that caught mutants on the unmutated tree`);
      const { phase, timedOut, output } = testUnmutated(name, { tool, tree, env: testEnv, capture: true, only: wanted.map((t) => byName.get(t)) });
      const failed = phase === 'tests' ? failedTest(output) : null;
      if (failed) return `${shown(failed)} fails on an unmutated tree on this runner`;
      if (timedOut) return `${wanted.join(', ')} ran past ${BASELINE_LIMIT_S} s on an unmutated tree on this runner`;
      const passed = new Set([...output.matchAll(PASSED_TEST)].map((m) => `${m[1]} ${m[2]}`));
      if (phase || !wanted.every((t) => passed.has(t))) {
        unknown = `the run of the tests of ${name} that caught mutants did not show each of them passing`;
        break;
      }
    }
    if (unknown === undefined) return null;
    console.log(`mutation-gate: ${unknown}, so the whole unmutated suite runs`);
    return proveUnmutated(listed, { tree, env, capture: true });
  } finally {
    rmSync(tree, { recursive: true, force: true });
  }
};

// A shard that failed or timed out left no record, and a record of another change judges a
// run that never happened: either one fails here rather than adding up to an empty pass.
const fromShards = process.env.MUTATION_SHARDS_FROM;
if (fromShards) {
  const names = existsSync(fromShards) ? readdirSync(fromShards).filter((f) => /^shard-\d+\.json$/.test(f)) : [];
  if (names.length === 0) bail('no shard records in ' + fromShards);
  const records = names.map((f) => {
    try {
      return JSON.parse(readFileSync(join(fromShards, f), 'utf8'));
    } catch (e) {
      return bail('could not read ' + f + ': ' + e.message);
    }
  });
  const of = records[0].of;
  if (!Number.isInteger(of) || records.some((r) => r.of !== of)) bail('the shard records disagree on how many shards there are');
  const absent = [...Array(of).keys()].filter((k) => !records.some((r) => r.shard === k));
  if (absent.length > 0) {
    const jobs = absent.map((k) => `mutants (${k})`).join(', ');
    bail(
      `${absent.length} of ${of} shards did not finish, so the change has no score: ${jobs}. ` +
        'A shard records its counts only at the end; one cut off by its time limit or broken by an error leaves none. ' +
        "The job's log shows which.",
    );
  }
  if (records.length !== of) bail(`expected ${of} shard records, found ${records.length}`);
  const sum = Object.fromEntries(COUNTS.map((c) => [c, 0]));
  const missedLines = [];
  for (const r of records) {
    if (r.diff !== diffHash) bail(`shard ${r.shard} tested a different change`);
    const counted = COUNTS.every((c) => Number.isInteger(r[c]) && r[c] >= 0);
    if (!counted || !Array.isArray(r.missedLines)) bail(`shard ${r.shard}'s record is damaged`);
    for (const c of COUNTS) sum[c] += r[c];
    missedLines.push(...r.missedLines);
  }
  judge(sum, missedLines);
}

const shardArg = process.env.MUTATION_SHARD;
const shardMatch = shardArg === undefined ? null : /^(\d+)\/(\d+)$/.exec(shardArg);
if (shardArg !== undefined && !(shardMatch && Number(shardMatch[1]) < Number(shardMatch[2]))) {
  bail('MUTATION_SHARD must be k/n with k from 0 to n-1');
}
// In a shard, every way of finishing writes the record and exits; the judging is check-full's.
// A record from an earlier run, restored with the build cache, must never stand for this one.
const recordFile = shardMatch ? `target/mutants-shards/shard-${Number(shardMatch[1])}.json` : null;
if (recordFile) rmSync(recordFile, { force: true });
const record = (counts, missedLines = []) => {
  if (!shardMatch) return;
  const r = { shard: Number(shardMatch[1]), of: Number(shardMatch[2]), diff: diffHash, ...counts, missedLines };
  mkdirSync('target/mutants-shards', { recursive: true });
  writeFileSync(recordFile, JSON.stringify(r));
  console.log(`mutation-gate: shard ${shardArg} recorded ${COUNTS.map((c) => `${r[c]} ${c}`).join(', ')}`);
  process.exit(0);
};
const NONE = { caught: 0, missed: 0, timeout: 0, unviable: 0 };

if (diff.trim() === '') {
  console.log('mutation-gate: no Rust changes, nothing to mutate');
  record(NONE);
  process.exit(0);
}

if (localJobs && !shardMatch) {
  const n = listMutants().length;
  console.log(`mutation-gate: ${n} mutants, about ${Math.ceil((n * SECONDS_PER_MUTANT) / 60) + BASELINE_MINUTES} min`);
  if (n > LOCAL_MAX_MUTANTS) {
    console.error(`mutation-gate: more than ${LOCAL_MAX_MUTANTS} mutants is too big to run locally; split the change or tell the coordinator. Nothing was run or sampled.`);
    process.exit(TOO_BIG);
  }
}

const listed = shardMatch ? listMutants() : [];
const perShard = shardMatch ? listed.length / Number(shardMatch[2]) : Infinity;

// A report left by an earlier run must never be read as this run's result.
const outcomes = 'target/mutants.out/outcomes.json';
mkdirSync('target', { recursive: true });
rmSync('target/mutants.out', { recursive: true, force: true });
writeFileSync('target/mutants.diff', diff);

// Run one mutant per two cores, at most four, and one alone in a short shard. Serially, a 264-mutant change took 15 to over 30
// minutes on a 4-vCPU CI runner; each job also builds with every core and keeps its own copy of
// the tree, so more jobs than half the cores slow the builds down.
// MUTATION_JOBS caps it further for a local run (`make pre-push` sets 2); it never raises it.
const mostJobs = perShard < TWO_JOBS_FROM ? 1 : Math.max(1, Math.floor(availableParallelism() / 2));
const jobs = String(Math.min(4, localJobs || 4, mostJobs));
// Round-robin deals the mutants out one by one. Slices keep a file's mutants together, and so its
// missed and timed-out ones, the slowest (docs/decisions/0067); the longest shard of a run has been
// 1.06 to 1.32 times the mean.
const shardFlags = shardMatch ? ['--shard', shardArg, '--sharding', 'round-robin'] : [];
const testTool = chooseTestTool();
const nextestFlags = testTool === 'nextest' ? toolConfig().map((flag) => `--cargo-test-arg=${flag}`) : [];
const baselineFlags = baselineSkipped ? ['--baseline=skip', '--timeout', String(UNBASELINED_TIMEOUT_S)] : [];
// A shard that will confirm its catches keeps cargo-mutants' scratch directories, already built, in
// a temporary directory of its own: everything in it is this run's, to use and to remove.
const confirming = shardMatch !== null && baselineSkipped;
const home = confirming ? mkdtempSync(join(tmpdir(), 'gm-')) : null;
if (home !== null) {
  process.on('exit', () => {
    try {
      rmSync(home, { recursive: true, force: true });
    } catch (e) {
      console.error(`mutation-gate: warning: could not remove ${home}: ${e.message}`);
    }
  });
}
const runEnv = home === null ? cargoEnv : { ...cargoEnv, TMPDIR: home };
const leakFlags = home === null ? [] : ['--leak-dirs'];
const run = spawnSync(
  'cargo',
  // --caught and --unviable print every mutant with its build and test time, which is where a slow
  // shard's time is read from.
  ['mutants', ...shardFlags, '--in-diff', 'target/mutants.diff', '--output', 'target', '--gitignore=true', '--no-shuffle', '--caught', '--unviable', '--jobs', jobs, '--test-tool', testTool, '--profile', 'ci', '--all-features', ...baselineFlags, ...leakFlags, ...nextestFlags, '--', '--locked'],
  { stdio: 'inherit', env: runEnv },
);
if (run.error) bail('could not start cargo mutants: ' + run.error.message);
// 0: every mutant caught, or none found. 2: some missed. 3: some timed out. Anything else is a failure to run.
if (![0, 2, 3].includes(run.status)) bail('cargo mutants exited with ' + run.status);
if (!existsSync(outcomes)) {
  if (run.status !== 0) bail('cargo mutants reported findings but wrote no report');
  console.log('mutation-gate: the change has no code to mutate');
  record(NONE);
  process.exit(0);
}

let report;
try {
  report = JSON.parse(readFileSync(outcomes, 'utf8'));
} catch (e) {
  bail('could not read ' + outcomes + ': ' + e.message);
}
const { caught, missed, timeout, unviable } = report;
if (![caught, missed, timeout].every(Number.isInteger)) bail('unexpected report format in ' + outcomes);
if (shardMatch || baselineSkipped) {
  if (!Number.isInteger(unviable)) bail('unexpected report format in ' + outcomes);
}
reportCatchers(report.outcomes);
if (shardMatch) {
  if (baselineSkipped && unviable > 0 && caught + missed + timeout === 0) failUnmutated(proveUnmutated(listed));
  const unconfirmed = confirming ? confirmCatches(report, listed, home, runEnv) : null;
  if (unconfirmed !== null) {
    console.error(`mutation-gate: ${unconfirmed}. What this runner caught cannot be told from what fails on it anyway, so the shard records nothing.`);
    process.exit(1);
  }
  const missedTxt = 'target/mutants.out/missed.txt';
  record({ caught, missed, timeout, unviable }, existsSync(missedTxt) ? readFileSync(missedTxt, 'utf8').split('\n').filter(Boolean) : []);
}
judge({ caught, missed, timeout, unviable });
