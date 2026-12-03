// Tests for mutation-gate.mjs in its two CI modes (docs/decisions/0010): a shard records its
// counts, and check-full sums every shard's record. Each test builds a throwaway git
// repository and runs the script there, so nothing here reads this repository or cargo.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const GATE = fileURLToPath(new URL('./mutation-gate.mjs', import.meta.url));
const EMPTY_DIFF = createHash('sha256').update('').digest('hex');

const repo = () => {
  const dir = mkdtempSync(join(tmpdir(), 'gate-'));
  const git = (...args) => execFileSync('git', args, { cwd: dir, stdio: 'ignore' });
  git('init', '-q');
  git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '--allow-empty', '-m', 'base');
  return dir;
};

const run = (dir, env) =>
  spawnSync('node', [GATE, '--min', '80', '--base', 'HEAD'], {
    cwd: dir,
    encoding: 'utf8',
    env: { PATH: process.env.PATH, ...env },
  });

const shard = (shardsDir, k, of, counts, extra = {}) => {
  mkdirSync(shardsDir, { recursive: true });
  const record = { shard: k, of, diff: EMPTY_DIFF, caught: 0, missed: 0, timeout: 0, unviable: 0, missedLines: [], ...counts, ...extra };
  writeFileSync(join(shardsDir, `shard-${k}.json`), JSON.stringify(record));
};

const fourShards = (dir, counts) => {
  const shards = join(dir, 'shards');
  counts.forEach((c, k) => shard(shards, k, 4, c));
  return shards;
};

test('a shard with nothing to mutate records zero counts for the change it saw', () => {
  const dir = repo();
  const r = run(dir, { MUTATION_SHARD: '2/4' });
  assert.equal(r.status, 0, r.stderr);
  const record = JSON.parse(readFileSync(join(dir, 'target/mutants-shards/shard-2.json'), 'utf8'));
  assert.deepEqual(record, { shard: 2, of: 4, diff: EMPTY_DIFF, caught: 0, missed: 0, timeout: 0, unviable: 0, missedLines: [] });
});

test('a shard that cannot run leaves no record, not even one from an earlier run', () => {
  const dir = repo();
  shard(join(dir, 'target/mutants-shards'), 1, 4, { caught: 9 });
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  // Only node and git on the PATH: cargo cannot be found, as when a shard breaks before its record.
  const path = `${dirname(process.execPath)}:/usr/bin:/bin`;
  const r = run(dir, { MUTATION_SHARD: '01/4', PATH: path });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /could not start cargo mutants/);
  assert.equal(existsSync(join(dir, 'target/mutants-shards/shard-1.json')), false);
});

test('a shard named outside 0..n-1 cannot run', () => {
  for (const bad of ['4/4', '1/0', 'one/4', '1/4/2']) {
    const r = run(repo(), { MUTATION_SHARD: bad });
    assert.equal(r.status, 2, bad);
    assert.match(r.stderr, /MUTATION_SHARD/);
  }
});

test('summed shards above the minimum pass with the usual score line and every missed line', () => {
  const dir = repo();
  const shards = fourShards(dir, [
    { caught: 10, missed: 1, unviable: 3, missedLines: ['a.rs:1:1: replace f -> bool with true'] },
    { caught: 5, timeout: 1 },
    { caught: 3, missed: 1, missedLines: ['b.rs:2:3: replace + with -'] },
    {},
  ]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /^MISSED {3}a\.rs:1:1: replace f -> bool with true$/m);
  assert.match(r.stdout, /^MISSED {3}b\.rs:2:3: replace \+ with -$/m);
  assert.match(r.stdout, /^mutation-gate: 19 of 21 mutants caught \(90\.5%\), minimum 80%$/m);
});

test('summed shards below the minimum fail', () => {
  const dir = repo();
  const shards = fourShards(dir, [{ caught: 4, missed: 1 }, { caught: 3, missed: 1 }, { missed: 1 }, { caught: 1 }]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards });
  assert.equal(r.status, 1);
  assert.match(r.stderr, /^mutation-gate: 8 of 11 mutants caught \(72\.7%\), minimum 80%$/m);
});

test('exactly the minimum passes', () => {
  const dir = repo();
  const shards = fourShards(dir, [{ caught: 4 }, { missed: 1 }, {}, {}]);
  assert.equal(run(dir, { MUTATION_SHARDS_FROM: shards }).status, 0);
});

test('shards that found nothing to mutate pass', () => {
  const dir = repo();
  const shards = fourShards(dir, [{}, {}, {}, { unviable: 2 }]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /no viable mutants/);
});

test('a missing shard is a failure to run, never an empty pass', () => {
  const dir = repo();
  const shards = join(dir, 'shards');
  for (const k of [0, 1, 3]) shard(shards, k, 4, {});
  const r = run(dir, { MUTATION_SHARDS_FROM: shards });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /shard 2 of 4 has no record/);
});

test('no shard reports at all is a failure to run', () => {
  const dir = repo();
  assert.equal(run(dir, { MUTATION_SHARDS_FROM: join(dir, 'absent') }).status, 2);
  mkdirSync(join(dir, 'empty'));
  assert.equal(run(dir, { MUTATION_SHARDS_FROM: join(dir, 'empty') }).status, 2);
});

test('shards that disagree on how many there are cannot be summed', () => {
  const dir = repo();
  const shards = join(dir, 'shards');
  shard(shards, 0, 2, {});
  shard(shards, 1, 3, {});
  shard(shards, 2, 3, {});
  assert.equal(run(dir, { MUTATION_SHARDS_FROM: shards }).status, 2);
});

test('a shard that tested a different change cannot be summed', () => {
  const dir = repo();
  const shards = fourShards(dir, [{}, {}, {}, {}]);
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const r = run(dir, { MUTATION_SHARDS_FROM: shards });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /tested a different change/);
});

test('a damaged shard report cannot be summed', () => {
  const dir = repo();
  const shards = fourShards(dir, [{}, {}, {}, {}]);
  writeFileSync(join(shards, 'shard-1.json'), '{"shard":1');
  assert.equal(run(dir, { MUTATION_SHARDS_FROM: shards }).status, 2);
  shard(shards, 1, 4, { caught: '3' });
  assert.equal(run(dir, { MUTATION_SHARDS_FROM: shards }).status, 2);
});
