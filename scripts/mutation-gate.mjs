#!/usr/bin/env node
// mutation-gate.mjs: mutation testing on the lines a change touched, with a threshold.
//
// cargo-mutants does the work: it breaks the code in small ways (a `>` becomes `<`, a
// function returns 0) and runs the tests against each break. A break that no test notices is
// a "missed mutant", and it means the tests run that code without checking what it does.
// This script only builds the diff, runs cargo-mutants on it and applies the minimum score. How the
// tests are ordered, what their output says, the proof of the unmutated tree and the check of a
// checkout mutated in place are in the mutation-gate-*.mjs modules beside it; it must not know how
// any of those four is done.
//
// CI splits one run across runners (docs/decisions/0012, 0067). With --plan it lists the change's
// mutants and prints, as a JSON list, the shard numbers CI should run. With MUTATION_SHARD=k/n
// in the environment it runs cargo-mutants' shard k (0 to n-1) and only records the counts in
// target/mutants-shards/shard-k.json; with MUTATION_SHARDS_FROM=<dir> it runs nothing and
// judges the sum of every shard's record. With none of these it runs and judges the whole change.
//
// MUTATION_BASELINE=skip makes the gate run cargo-mutants without its unmutated baseline, with a
// fixed test timeout (mutation-gate-unmutated.mjs); a local run (MUTATION_JOBS) keeps its baseline all the same. CI then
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
// cargo-mutants mutates a copy of the tree. With MUTATION_IN_PLACE=1 on a GitHub runner, a shard
// that runs one job mutates the checkout instead (--in-place), so that its target/ is reused, and
// confirms and proves in that same tree; it, and --baseline-only for such shards, run nothing where
// the checkout is not clean, fail where a tracked file or HEAD then changed, and remove paths that
// are merely new (docs/decisions/0136).
//
// Usage: node scripts/mutation-gate.mjs --min <percent> [--base <ref>]
//        node scripts/mutation-gate.mjs --build-only
//        node scripts/mutation-gate.mjs --plan [--base <ref>]
//        node scripts/mutation-gate.mjs --baseline-only [--base <ref>]
// Exit:  3 a local run (MUTATION_JOBS set) has more mutants than the local cap, and ran none
//        0 the score meets the minimum, the change has nothing to mutate, a shard recorded, a plan printed, the unmutated tree passed, or the workspace built
//        1 a --build-only build failed, the score is below the minimum, the unmutated tree or a test that caught failed on it, or the baseline was skipped and every mutant of the whole change was unviable
//        2 the check could not run, a shard's record is missing or does not match, or an in-place run's checkout was not clean or did not stay as it was
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { availableParallelism, tmpdir } from 'node:os';
import { join } from 'node:path';
import { bail, cargoEnv, git, localJobs } from './mutation-gate-common.mjs';
import { reportCatchers } from './mutation-gate-log.mjs';
import { chooseTestTool, toolConfig } from './mutation-gate-order.mjs';
import { holdTree, inPlaceAsked, placedEnv } from './mutation-gate-tree.mjs';
import { buildWorkspace, confirmCatches, failUnmutated, proveUnmutated, UNBASELINED_TIMEOUT_S } from './mutation-gate-unmutated.mjs';

const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > -1 ? process.argv[i + 1] : undefined;
};
const base = arg('--base') ?? 'origin/main';
const plan = process.argv.includes('--plan');
const baselineOnly = process.argv.includes('--baseline-only');
const buildOnly = process.argv.includes('--build-only');
const min = Number(arg('--min'));
if (!plan && !baselineOnly && !buildOnly && (!Number.isFinite(min) || min <= 0 || min > 100)) bail('--min <percent> is required');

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

// A local run with more mutants than this would run past about 15 minutes at the rate measured
// on 2026-12-04 (4.7 s a mutant with two jobs, 270 mutants in 21 minutes), so it exits 3
// without sampling or skipping any.
const LOCAL_MAX_MUTANTS = 150;
const SECONDS_PER_MUTANT = 6;
// The baseline build and the tree copy that run before the first mutant, measured at 3 minutes;
// the estimate below is per mutant and leaves them out.
const BASELINE_MINUTES = 3;
const TOO_BIG = 3;

const top = git(['rev-parse', '--show-toplevel'])?.trim();
if (!top) bail('not inside a git work tree');
process.chdir(top);
// What a push to main saves for the shards of pull requests to build on (docs/decisions/0137).
// Built as they build in place, repository hidden; it needs no change and no base.
if (buildOnly) {
  const failed = buildWorkspace({ tree: top, env: placedEnv(cargoEnv, top) });
  if (failed) console.error(`mutation-gate: ${failed}`);
  process.exit(failed ? 1 : 0);
}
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
const change = { top, mergeBase, diff };
// How a proof runs where the mutants ran in place: in the checkout, its repository hidden.
const placed = { tree: top, env: placedEnv(cargoEnv, top) };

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

// The shards CI runs for a change of `count` mutants.
const shardsFor = (count) => {
  const aimed = Math.min(ONE_WAVE, Math.ceil(count / SHARD_AIM));
  const needed = Math.min(MAX_SHARDS, Math.ceil(count / PER_SHARD));
  return Math.max(1, aimed, needed);
};
// Run one mutant per two cores, at most four, and one alone in a short shard. Serially, a 264-mutant change took 15 to over 30
// minutes on a 4-vCPU CI runner; each job also builds with every core and keeps its own copy of
// the tree, so more jobs than half the cores slow the builds down.
// MUTATION_JOBS caps it further for a local run (`make pre-push` sets 2); it never raises it.
// An unsharded run is as long as a shard can be.
const jobsFor = (perShard) => {
  const mostJobs = perShard < TWO_JOBS_FROM ? 1 : Math.max(1, Math.floor(availableParallelism() / 2));
  return Math.min(4, localJobs || 4, mostJobs);
};

if (plan) {
  const count = diff.trim() === '' ? 0 : listMutants().length;
  const shards = shardsFor(count);
  console.error(`mutation-gate: ${count} mutants in the change, so ${shards} shard${shards === 1 ? '' : 's'}`);
  console.log(JSON.stringify([...Array(shards).keys()]));
  process.exit(0);
}

if (baselineOnly) {
  const mutants = diff.trim() === '' ? [] : listMutants();
  // The tree the shards of this change will mutate is the one to prove, on a runner like theirs.
  const inPlace = mutants.length > 0 && inPlaceAsked() && jobsFor(mutants.length / shardsFor(mutants.length)) === 1;
  const unchanged = inPlace ? holdTree() : null;
  const failed = proveUnmutated(change, mutants, inPlace ? placed : {});
  unchanged?.('the unmutated tests ran');
  failUnmutated(failed);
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

const jobs = jobsFor(perShard);
// --in-place allows neither --jobs nor any option of the copy it does not make.
const inPlace = shardMatch !== null && jobs === 1 && inPlaceAsked();
const unchanged = inPlace ? holdTree() : null;
if (inPlace) console.log('mutation-gate: one job, so cargo-mutants mutates the checkout itself (--in-place)');
const treeFlags = inPlace ? ['--in-place'] : ['--gitignore=true'];
const jobFlags = inPlace ? [] : ['--jobs', String(jobs)];
// Round-robin deals the mutants out one by one. Slices keep a file's mutants together, and so its
// missed and timed-out ones, the slowest (docs/decisions/0067); the longest shard of a run has been
// 1.06 to 1.32 times the mean.
const shardFlags = shardMatch ? ['--shard', shardArg, '--sharding', 'round-robin'] : [];
const testTool = chooseTestTool();
const nextestFlags = testTool === 'nextest' ? toolConfig(change).map((flag) => `--cargo-test-arg=${flag}`) : [];
const baselineFlags = baselineSkipped ? ['--baseline=skip', '--timeout', String(UNBASELINED_TIMEOUT_S)] : [];
// A shard that will confirm its catches in a copy keeps cargo-mutants' scratch directories, already
// built, in a temporary directory of its own: everything in it is this run's, to use and to remove.
// In place the checkout is the tree that is already built.
const confirming = shardMatch !== null && baselineSkipped;
const home = confirming && !inPlace ? mkdtempSync(join(tmpdir(), 'gm-')) : null;
if (home !== null) {
  process.on('exit', () => {
    try {
      rmSync(home, { recursive: true, force: true });
    } catch (e) {
      console.error(`mutation-gate: warning: could not remove ${home}: ${e.message}`);
    }
  });
}
const copyEnv = home === null ? cargoEnv : { ...cargoEnv, TMPDIR: home };
const runEnv = inPlace ? placed.env : copyEnv;
const leakFlags = home === null ? [] : ['--leak-dirs'];
const run = spawnSync(
  'cargo',
  // --caught and --unviable print every mutant with its build and test time, which is where a slow
  // shard's time is read from.
  ['mutants', ...shardFlags, '--in-diff', 'target/mutants.diff', '--output', 'target', ...treeFlags, '--no-shuffle', '--caught', '--unviable', ...jobFlags, '--test-tool', testTool, '--profile', 'ci', '--all-features', ...baselineFlags, ...leakFlags, ...nextestFlags, '--', '--locked'],
  { stdio: 'inherit', env: runEnv },
);
// Before anything else reads the run or the tree: a mutant left in place makes both worthless, and
// the confirm step must not find files the mutants' tests wrote.
unchanged?.('cargo mutants ran');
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
  if (baselineSkipped && unviable > 0 && caught + missed + timeout === 0) failUnmutated(proveUnmutated(change, listed, inPlace ? placed : {}));
  const unconfirmed = confirming ? confirmCatches(change, report, listed, { tree: inPlace ? top : null, home, env: runEnv }) : null;
  // The tests of the two proofs ran in the checkout too, and may have written to it.
  unchanged?.('the unmutated tests ran');
  if (unconfirmed !== null) {
    console.error(`mutation-gate: ${unconfirmed}. What this runner caught cannot be told from what fails on it anyway, so the shard records nothing.`);
    process.exit(1);
  }
  const missedTxt = 'target/mutants.out/missed.txt';
  record({ caught, missed, timeout, unviable }, existsSync(missedTxt) ? readFileSync(missedTxt, 'utf8').split('\n').filter(Boolean) : []);
}
judge({ caught, missed, timeout, unviable });
