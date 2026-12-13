// Tests for how mutation-gate.mjs mutates the checkout itself in CI (docs/decisions/0136): when it
// does, what it passes cargo-mutants, where it confirms and proves, and that a checkout that is
// not clean fails the run. Each runs the script in a throwaway git repository with a stand-in
// cargo, so nothing here reads this repository or cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { availableParallelism, tmpdir } from 'node:os';
import { join } from 'node:path';
import { GATE, logOf, mutantLog, outcome, repo } from './mutation-gate-test-support.mjs';

const SOURCE = 'fn f() -> bool { true }\n';
const MUTANT = 'fn f() -> bool { false }\n';
const CI = { GITHUB_ACTIONS: 'true', MUTATION_IN_PLACE: '1' };
const SHARD = { ...CI, MUTATION_SHARD: '0/1', MUTATION_BASELINE: 'skip' };
const failing = '        FAIL [   0.012s] (1/9) a world::tests::sails';

const gitIn = (dir, ...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd: dir, encoding: 'utf8' });

// A clean checkout whose last commit changes `new.rs`, with target/ ignored as in this repository.
const checkout = () => {
  const dir = realpathSync(repo());
  writeFileSync(join(dir, '.gitignore'), '/target/\n');
  gitIn(dir, 'add', '.gitignore');
  gitIn(dir, 'commit', '-q', '-m', 'ignore');
  writeFileSync(join(dir, 'new.rs'), SOURCE);
  gitIn(dir, 'add', 'new.rs');
  gitIn(dir, 'commit', '-q', '-m', 'change');
  return dir;
};

// Runs the gate against the change of `checkout()` with a stand-in cargo. `run` and `proof` say
// what a mutants run and a build or test do beyond their ordinary answer: files to `write` where
// they are started, a `commit` to make there, what to `say` and the `status` to exit with.
const gate = ({ env = SHARD, mutants = [{ package: 'a' }], report, run = {}, proof = {}, prepare, args = [] } = {}) => {
  const bin = realpathSync(mkdtempSync(join(tmpdir(), 'place-cargo-')));
  const temp = realpathSync(mkdtempSync(join(tmpdir(), 'place-tmp-')));
  const spec = {
    mutants,
    run,
    proof,
    report: report === undefined ? { caught: 1, missed: 0, timeout: 0, unviable: 0, outcomes: [outcome('m1', 'm1.log')] } : report,
    log: mutantLog(failing),
  };
  writeFileSync(join(bin, 'spec.json'), JSON.stringify(spec));
  writeFileSync(
    join(bin, 'cargo'),
    `#!${process.execPath}
const fs = require('node:fs');
const { execFileSync } = require('node:child_process');
const bin = ${JSON.stringify(bin)};
const spec = JSON.parse(fs.readFileSync(bin + '/spec.json', 'utf8'));
const args = process.argv.slice(2);
if (args.includes('--list')) {
  console.log(JSON.stringify(spec.mutants));
  process.exit(0);
}
const mutating = args[0] === 'mutants';
fs.appendFileSync(bin + (mutating ? '/runs' : '/calls') + '.jsonl', JSON.stringify({ args, cwd: process.cwd(), tmpdir: process.env.TMPDIR }) + '\\n');
const does = mutating ? spec.run : spec.proof;
if (mutating) {
  fs.mkdirSync('target/mutants.out/log', { recursive: true });
  // A null report is a run that wrote none.
  if (spec.report) fs.writeFileSync('target/mutants.out/outcomes.json', JSON.stringify(spec.report));
  fs.writeFileSync('target/mutants.out/log/m1.log', spec.log);
}
for (const [name, text] of Object.entries(does.write ?? {})) fs.writeFileSync(name, text);
if (does.commit) execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-qam', 'moved']);
if (does.say) process.stderr.write(does.say + '\\n');
else if (!mutating && args.includes('-E')) process.stderr.write('        PASS [   0.001s] (1/1) a world::tests::sails\\n');
process.exitCode = does.status ?? 0;
`,
    { mode: 0o755 },
  );
  const dir = checkout();
  prepare?.(dir);
  const mode = args.length > 0 ? args : ['--min', '80'];
  const r = spawnSync('node', [GATE, ...mode, '--base', 'HEAD~1'], { cwd: dir, encoding: 'utf8', env: { PATH: `${bin}:${process.env.PATH}`, TMPDIR: temp, ...env } });
  const lines = (name) => logOf(bin, name).map((l) => JSON.parse(l));
  return { r, dir, temp, runs: lines('runs.jsonl'), calls: lines('calls.jsonl'), recorded: existsSync(join(dir, 'target/mutants-shards/shard-0.json')) };
};
const inPlace = (s) => s.runs[0].args.includes('--in-place');
const intact = (s) => {
  assert.ok(existsSync(join(s.dir, '.git')), 'the checkout’s repository is gone');
  assert.ok(existsSync(join(s.dir, 'new.rs')), 'the checkout’s source is gone');
};

test('a shard with one job in CI mutates the checkout, and confirms its catches there', () => {
  const s = gate();
  assert.equal(s.r.status, 0, s.r.stderr);
  assert.equal(s.recorded, true);
  assert.match(s.r.stdout, /mutates the checkout itself \(--in-place\)/);
  const { args } = s.runs[0];
  assert.equal(inPlace(s), true);
  for (const flag of ['--jobs', '--gitignore=true', '--leak-dirs']) assert.ok(!args.includes(flag), flag);
  assert.ok(args.includes('--baseline=skip'));
  assert.equal(s.runs[0].tmpdir, s.temp);
  assert.deepEqual(s.calls.map((c) => [c.cwd, c.tmpdir]), [[s.dir, s.temp], [s.dir, s.temp]]);
  assert.deepEqual(readdirSync(s.temp), []);
  intact(s);
  assert.equal(readFileSync(join(s.dir, 'new.rs'), 'utf8'), SOURCE);
});

test('the proofs that run the whole suite run it in the checkout, and leave it there', () => {
  const unnamed = gate({ report: { caught: 1, missed: 0, timeout: 0, unviable: 0, outcomes: [] } });
  const unviable = gate({ report: { caught: 0, missed: 0, timeout: 0, unviable: 1, outcomes: [] } });
  for (const s of [unnamed, unviable]) {
    assert.equal(s.r.status, 0, s.r.stderr);
    assert.equal(s.recorded, true);
    assert.equal(s.calls.length, 2);
    for (const call of s.calls) assert.equal(call.cwd, s.dir);
    intact(s);
  }
});

test('a test that fails on the checkout fails an in-place shard, which keeps the checkout', () => {
  const s = gate({ proof: { say: failing, status: 100 } });
  assert.equal(s.r.status, 1, s.r.stderr);
  assert.equal(s.recorded, false);
  intact(s);
});

test('a checkout with changes of its own is not mutated, and keeps them', () => {
  const cases = { 'new.rs': MUTANT, 'notes.txt': 'mine\n' };
  for (const [name, text] of Object.entries(cases)) {
    const s = gate({ prepare: (dir) => writeFileSync(join(dir, name), text) });
    assert.equal(s.r.status, 2, s.r.stdout);
    assert.match(s.r.stderr, new RegExp(`has changes of its own, so nothing was run:\\n.*${name}`));
    assert.deepEqual(s.runs, []);
    assert.equal(readFileSync(join(s.dir, name), 'utf8'), text);
    assert.equal(s.recorded, false);
  }
});

test('a mutant left in a source, or a file written to the checkout, fails the shard before anything reads it', () => {
  const cases = {
    'a mutant left, every mutant caught': { write: { 'new.rs': MUTANT } },
    'a mutant left, some missed': { write: { 'new.rs': MUTANT }, status: 2 },
    'a mutant left, some timed out': { write: { 'new.rs': MUTANT }, status: 3 },
    'a mutant left by a run that crashed': { write: { 'new.rs': MUTANT }, status: 70 },
    'a file added': { write: { 'junk.txt': 'x' } },
    'a commit made': { write: { 'new.rs': MUTANT }, commit: true },
  };
  for (const [why, run] of Object.entries(cases)) {
    const s = gate({ run });
    assert.equal(s.r.status, 2, `${why}: ${s.r.stdout}`);
    assert.match(s.r.stderr, /after cargo mutants ran, the checkout is not as it was/, why);
    assert.match(s.r.stderr, run.commit ? /HEAD moved from [0-9a-f]+ to [0-9a-f]+/ : /new\.rs|junk\.txt/, why);
    assert.deepEqual(s.calls, [], why);
    assert.equal(s.recorded, false, why);
    // The gate restores nothing: what was left is there to read.
    for (const [name, text] of Object.entries(run.write)) assert.equal(readFileSync(join(s.dir, name), 'utf8'), text, why);
  }
});

test('a run that leaves no report still fails on a mutant left in place', () => {
  // With the checkout as it was, no report means nothing to mutate, which records.
  assert.equal(gate({ report: null }).recorded, true);
  const s = gate({ run: { write: { 'new.rs': MUTANT } }, report: null });
  assert.equal(s.r.status, 2, s.r.stdout);
  assert.equal(s.recorded, false);
});

test('a test that writes to the checkout while it confirms fails the shard', () => {
  const s = gate({ proof: { write: { 'junk.txt': 'x' } } });
  assert.equal(s.r.status, 2, s.r.stdout);
  assert.match(s.r.stderr, /after the unmutated tests ran[^\n]*\n {2}\?\? junk\.txt/);
  assert.equal(s.recorded, false);
  intact(s);
});

test('a long list of changes is cut short', () => {
  const write = Object.fromEntries([...Array(23).keys()].map((n) => [`junk${n}`, '']));
  const s = gate({ run: { write } });
  assert.equal(s.r.status, 2, s.r.stdout);
  assert.match(s.r.stderr, /\n {2}and 3 more$/m);
});

test('a run outside CI, a local run, an unsharded run and one not asked all copy the tree', () => {
  const { MUTATION_IN_PLACE, ...unasked } = SHARD;
  const { GITHUB_ACTIONS, ...elsewhere } = SHARD;
  const cases = {
    'not asked': unasked,
    'asked not to': { ...SHARD, MUTATION_IN_PLACE: '0' },
    'not on a GitHub runner': elsewhere,
    'a local run': { ...SHARD, MUTATION_JOBS: '2' },
    'no shard': CI,
  };
  for (const [why, env] of Object.entries(cases)) {
    // With a change of its own, which only an in-place run refuses.
    const s = gate({ env, prepare: (dir) => writeFileSync(join(dir, 'notes.txt'), 'mine\n') });
    assert.equal(s.r.status, 0, `${why}: ${s.r.stderr}`);
    assert.equal(inPlace(s), false, why);
    assert.ok(s.runs[0].args.includes('--gitignore=true'), why);
    assert.ok(s.runs[0].args.includes('--jobs'), why);
  }
  const bad = gate({ env: { ...SHARD, MUTATION_IN_PLACE: 'yes' } });
  assert.equal(bad.r.status, 2);
  assert.match(bad.r.stderr, /MUTATION_IN_PLACE must be 0 or 1/);
  assert.deepEqual(bad.runs, []);
});

// Two jobs need four cores; on a smaller runner every shard has one.
const TWO = availableParallelism() >= 4;
const many = (n) => Array(n).fill({ package: 'a' });

test('a shard of 16 mutants has two jobs, which copy the tree, and one of 15 mutates the checkout', () => {
  const long = gate({ mutants: many(16) });
  assert.equal(long.r.status, 0, long.r.stderr);
  assert.equal(inPlace(long), !TWO);
  assert.equal(long.runs[0].args.includes('--leak-dirs'), TWO);
  assert.equal(inPlace(gate({ mutants: many(15) })), true);
});

const baseline = { args: ['--baseline-only'], env: CI };

test('the baseline of shards that mutate the checkout proves the checkout', () => {
  const s = gate(baseline);
  assert.equal(s.r.status, 0, s.r.stderr);
  assert.equal(s.calls.length, 2);
  for (const call of s.calls) assert.equal(call.cwd, s.dir);
  intact(s);
});

test('the baseline of shards that copy proves a copy', () => {
  // 240 mutants are 15 shards of 16, each with two jobs; 225 are 15 of 15.
  const long = gate({ ...baseline, mutants: many(240) });
  const short = gate({ ...baseline, mutants: many(225) });
  const unasked = gate({ ...baseline, env: {} });
  for (const s of [long, short, unasked]) assert.equal(s.r.status, 0, s.r.stderr);
  assert.equal(long.calls[0].cwd === long.dir, !TWO);
  assert.equal(short.calls[0].cwd, short.dir);
  assert.notEqual(unasked.calls[0].cwd, unasked.dir);
  intact(long);
});

test('the baseline of an in-place change fails on a dirty checkout, a failing test or a test that writes to it', () => {
  const dirty = gate({ ...baseline, prepare: (dir) => writeFileSync(join(dir, 'new.rs'), MUTANT) });
  assert.equal(dirty.r.status, 2, dirty.r.stdout);
  assert.deepEqual(dirty.calls, []);
  const red = gate({ ...baseline, proof: { say: failing, status: 100 } });
  assert.equal(red.r.status, 1, red.r.stdout);
  assert.match(red.r.stderr, /the build of a failed on the unmutated checkout/);
  intact(red);
  const writes = gate({ ...baseline, proof: { write: { 'junk.txt': 'x' } } });
  assert.equal(writes.r.status, 2, writes.r.stdout);
  assert.match(writes.r.stderr, /after the unmutated tests ran/);
  intact(writes);
});
