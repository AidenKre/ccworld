// Tests for how mutation-gate.mjs mutates the checkout itself in CI (docs/decisions/0136): when it
// does, what it passes cargo-mutants, where it confirms and proves, that a checkout not clean
// before the run or changed in a tracked file fails it, and that new untracked paths are removed.
// Each runs the script in a throwaway git repository with a stand-in
// cargo, so nothing here reads this repository or cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, existsSync, lstatSync, mkdtempSync, readdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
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
// they are started, a `commit` to make there, paths to `stage` or `remove`, `stray` ones to make
// (a file, a `link` to somewhere, or a `repo` of its own; each name is its bytes, one per
// character), a directory to `lock`, what to `say` and the `status` to exit with.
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
// Whether git finds a repository from below the top, as build.rs asks it to from a crate.
fs.mkdirSync('target/below', { recursive: true });
const found = require('node:child_process').spawnSync('git', ['rev-parse', '--short', 'HEAD'], { cwd: 'target/below' }).status === 0;
const ceiling = process.env.GIT_CEILING_DIRECTORIES;
fs.appendFileSync(bin + (mutating ? '/runs' : '/calls') + '.jsonl', JSON.stringify({ args, cwd: process.cwd(), tmpdir: process.env.TMPDIR, found, ceiling }) + '\\n');
const does = mutating ? spec.run : spec.proof;
if (mutating) {
  fs.mkdirSync('target/mutants.out/log', { recursive: true });
  // A null report is a run that wrote none.
  if (spec.report) fs.writeFileSync('target/mutants.out/outcomes.json', JSON.stringify(spec.report));
  fs.writeFileSync('target/mutants.out/log/m1.log', spec.log);
}
const bytes = (name) => Buffer.from(name, 'latin1');
for (const [name, text] of Object.entries(does.write ?? {})) fs.writeFileSync(name, text);
for (const { path: name, link, repo, text = 'x' } of does.stray ?? []) {
  fs.mkdirSync(bytes(require('node:path').dirname(name)), { recursive: true });
  if (link) fs.symlinkSync(link, bytes(name));
  else if (repo) execFileSync('git', ['init', '-q', name]);
  else fs.writeFileSync(bytes(name), text);
}
for (const name of does.stage ?? []) execFileSync('git', ['add', name]);
for (const name of does.remove ?? []) fs.rmSync(name);
if (does.lock) fs.chmodSync(does.lock, 0o555);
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

test('a long list of changes is cut short', () => {
  const s = gate({ prepare: (dir) => [...Array(23).keys()].forEach((n) => writeFileSync(join(dir, `mine${n}`), '')) });
  assert.equal(s.r.status, 2, s.r.stdout);
  assert.match(s.r.stderr, /\n {2}and 3 more$/m);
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
    'a source deleted': { remove: ['new.rs'] },
    'a file added to the index': { write: { 'junk.txt': 'x' }, stage: ['junk.txt'] },
    'a commit made': { write: { 'new.rs': MUTANT }, commit: true },
  };
  for (const [why, run] of Object.entries(cases)) {
    const s = gate({ run: { ...run, stray: [{ path: 'left.txt' }] } });
    assert.equal(s.r.status, 2, `${why}: ${s.r.stdout}`);
    assert.match(s.r.stderr, /after cargo mutants ran, the checkout is not as it was/, why);
    assert.match(s.r.stderr, run.commit ? /HEAD moved from [0-9a-f]+ to [0-9a-f]+/ : /new\.rs|junk\.txt/, why);
    assert.deepEqual(s.calls, [], why);
    assert.equal(s.recorded, false, why);
    // The gate restores and removes nothing: what was left is there to read.
    for (const [name, text] of Object.entries(run.write ?? {})) assert.equal(readFileSync(join(s.dir, name), 'utf8'), text, why);
    assert.ok(existsSync(join(s.dir, 'left.txt')), why);
  }
});

test('a run that leaves no report still fails on a mutant left in place', () => {
  // With the checkout as it was, no report means nothing to mutate, which records.
  assert.equal(gate({ report: null }).recorded, true);
  const s = gate({ run: { write: { 'new.rs': MUTANT } }, report: null });
  assert.equal(s.r.status, 2, s.r.stdout);
  assert.equal(s.recorded, false);
});

const gone = (dir, name) => lstatSync(Buffer.concat([Buffer.from(`${dir}/`), Buffer.from(name, 'latin1')]), { throwIfNoEntry: false }) === undefined;

test('new untracked paths are printed, removed and nothing else, and the shard goes on', () => {
  const outside = realpathSync(mkdtempSync(join(tmpdir(), 'place-outside-')));
  writeFileSync(join(outside, 'precious'), 'keep');
  const names = [
    'junk.txt',
    'stray/deep/er/file',
    'stray/other',
    'with space',
    'two\nlines',
    'a "quote"',
    '-rf',
    '?? new.rs',
    Buffer.from('p\u00e5ske', 'utf8').toString('latin1'),
    // Only Linux takes a name that is not UTF-8.
    ...(process.platform === 'linux' ? ['not-utf8-\xff'] : []),
  ];
  const links = [
    { path: 'to-outside', link: outside },
    { path: 'to-file-outside', link: join(outside, 'precious') },
    { path: 'to-source', link: 'new.rs' },
    { path: 'stray/to-nowhere', link: '/nonexistent/x' },
  ];
  for (const status of [0, 2, 3]) {
    const stray = [...names.map((path) => ({ path })), ...links, { path: 'nested', repo: true }, { path: 'target/kept', text: 'built' }];
    const s = gate({ run: { stray, status } });
    assert.equal(s.r.status, 0, s.r.stderr);
    assert.equal(s.recorded, true);
    assert.equal(s.calls.length, 2, 'the confirm step runs after');
    for (const name of [...names, ...links.map((l) => l.path), 'nested', 'stray']) assert.ok(gone(s.dir, name), JSON.stringify(name));
    assert.match(s.r.stdout, /removing the untracked path "junk\.txt", which was not there before cargo mutants ran$/m);
    assert.match(s.r.stdout, /removing the untracked path "two\\nlines"/);
    assert.match(s.r.stdout, /removing the untracked path "p\u00e5ske"/);
    assert.equal(s.r.stdout.match(/removing the untracked path/g).length, names.length + links.length + 1);
    assert.equal(readFileSync(join(outside, 'precious'), 'utf8'), 'keep');
    assert.equal(readFileSync(join(s.dir, 'new.rs'), 'utf8'), SOURCE);
    assert.equal(readFileSync(join(s.dir, 'target/kept'), 'utf8'), 'built');
    intact(s);
  }
});

test('a file the unmutated tests write is removed too, and a source they change fails the shard', () => {
  const junk = gate({ proof: { stray: [{ path: 'junk.txt' }] } });
  assert.equal(junk.r.status, 0, junk.r.stderr);
  assert.equal(junk.recorded, true);
  assert.ok(gone(junk.dir, 'junk.txt'));
  assert.match(junk.r.stdout, /not there before the unmutated tests ran$/m);
  const changed = gate({ proof: { write: { 'new.rs': MUTANT } } });
  assert.equal(changed.r.status, 2, changed.r.stdout);
  assert.match(changed.r.stderr, /after the unmutated tests ran[^\n]*\n {2}M "new\.rs"$/m);
  assert.equal(changed.recorded, false);
  intact(changed);
});

test('a checkout that removing the new paths does not make clean fails the shard', () => {
  // The stray .gitignore hides a file that shows once it is gone.
  const stray = [{ path: 'd/.gitignore', text: 'hidden\n' }, { path: 'd/hidden' }, { path: 'd/shown' }];
  const s = gate({ run: { stray } });
  assert.equal(s.r.status, 2, s.r.stdout);
  assert.match(s.r.stderr, /still not as it was[^\n]*\n {2}\?\? "d\/hidden"$/m);
  assert.equal(s.recorded, false);
  assert.deepEqual(s.calls, []);
});

test('a new path that cannot be removed fails the shard', () => {
  // Root removes from a read-only directory all the same.
  if (process.getuid() === 0) return;
  const s = gate({ run: { stray: [{ path: 'locked/file' }], lock: 'locked' } });
  chmodSync(join(s.dir, 'locked'), 0o755);
  assert.equal(s.r.status, 2, s.r.stdout);
  assert.match(s.r.stderr, /could not remove "locked\/file"/);
  assert.equal(s.recorded, false);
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
    assert.equal(readFileSync(join(s.dir, 'notes.txt'), 'utf8'), 'mine\n', why);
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
const repositoryOf = (s) => [...s.runs, ...s.calls].map((c) => [c.found, c.ceiling]);

test('in place no build or test finds the repository, so each names the build as a copy does', () => {
  const confirmed = gate();
  const whole = gate({ report: { caught: 1, missed: 0, timeout: 0, unviable: 0, outcomes: [] } });
  const unviable = gate({ report: { caught: 0, missed: 0, timeout: 0, unviable: 1, outcomes: [] } });
  const proven = gate(baseline);
  for (const s of [confirmed, whole, unviable, proven]) {
    assert.equal(s.r.status, 0, s.r.stderr);
    assert.ok(s.calls.length > 0);
    assert.deepEqual(repositoryOf(s), repositoryOf(s).map(() => [false, s.dir]));
  }
  // A copy has no repository to hide, and its commands are left as they were.
  const copied = gate({ env: { ...SHARD, MUTATION_IN_PLACE: '0' } });
  assert.equal(copied.r.status, 0, copied.r.stderr);
  assert.deepEqual(copied.runs.map((c) => [c.found, c.ceiling]), [[true, undefined]]);
  assert.deepEqual(copied.calls.map((c) => c.ceiling), copied.calls.map(() => undefined));
});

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

test('the baseline of an in-place change fails on a dirty checkout, a failing test or a test that changes a source', () => {
  const dirty = gate({ ...baseline, prepare: (dir) => writeFileSync(join(dir, 'new.rs'), MUTANT) });
  assert.equal(dirty.r.status, 2, dirty.r.stdout);
  assert.deepEqual(dirty.calls, []);
  const red = gate({ ...baseline, proof: { say: failing, status: 100 } });
  assert.equal(red.r.status, 1, red.r.stdout);
  assert.match(red.r.stderr, /the build of a failed on the unmutated checkout/);
  intact(red);
  const changes = gate({ ...baseline, proof: { write: { 'new.rs': MUTANT } } });
  assert.equal(changes.r.status, 2, changes.r.stdout);
  assert.match(changes.r.stderr, /after the unmutated tests ran/);
  intact(changes);
  const junk = gate({ ...baseline, proof: { stray: [{ path: 'junk.txt' }] } });
  assert.equal(junk.r.status, 0, junk.r.stderr);
  assert.ok(gone(junk.dir, 'junk.txt'));
});
