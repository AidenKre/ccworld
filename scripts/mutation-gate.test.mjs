// Tests for mutation-gate.mjs in its three CI modes (docs/decisions/0010 and 0012): the plan
// picks how many shards a change needs, a shard records its counts, and check-full sums every
// shard's record. Also the jobs and environment it gives cargo. Each test builds a throwaway git
// repository and runs the script there, so nothing here reads this repository or cargo.
// Run with `node --test scripts/*.test.mjs`.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { availableParallelism, tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { EMPTY_DIFF, fakeCargo, fourShards, GATE, repo, run, shard } from './mutation-gate-test-support.mjs';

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

test('summed shards below the minimum fail and print every missed line, not a file to look in', () => {
  const dir = repo();
  const shards = fourShards(dir, [
    { caught: 4, missed: 1, missedLines: ['a.rs:1:1: replace f -> bool with true'] },
    { caught: 3, missed: 1, missedLines: ['b.rs:2:3: replace + with -'] },
    { missed: 1, missedLines: ['c.rs:4:5: delete !'] },
    { caught: 1 },
  ]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards });
  assert.equal(r.status, 1);
  assert.match(r.stderr, /^mutation-gate: 8 of 11 mutants caught \(72\.7%\), minimum 80%$/m);
  for (const l of ['a.rs:1:1: replace f -> bool with true', 'b.rs:2:3: replace + with -', 'c.rs:4:5: delete !']) {
    assert.ok(r.stderr.includes('MISSED   ' + l), l);
  }
  assert.doesNotMatch(r.stderr, /missed\.txt/);
});

test('a shard record with a negative or fractional count cannot be summed', () => {
  for (const bad of [{ caught: -1 }, { missed: 1.5 }, { unviable: -2 }]) {
    const dir = repo();
    const shards = fourShards(dir, [{ caught: 9 }, {}, {}, {}]);
    shard(shards, 2, 4, bad);
    const r = run(dir, { MUTATION_SHARDS_FROM: shards });
    assert.equal(r.status, 2, JSON.stringify(bad));
    assert.match(r.stderr, /shard 2's record is damaged/);
  }
});

test('four real shard runs sum to the same verdict as one unsharded run', () => {
  const counts = [
    { caught: 5, missed: 1, timeout: 0, unviable: 2 },
    { caught: 3, missed: 0, timeout: 1, unviable: 0 },
    { caught: 2, missed: 2, timeout: 0, unviable: 1 },
    { caught: 0, missed: 0, timeout: 0, unviable: 0 },
  ];
  const missed = [['a.rs:1:1: replace f -> bool with true'], null, ['b.rs:2:3: replace + with -', 'b.rs:9:1: delete !'], null];
  const all = { caught: 10, missed: 3, timeout: 1, unviable: 3 };
  const bin = fakeCargo({
    ...Object.fromEntries(counts.map((c, k) => [k, { outcomes: c, missed: missed[k] }])),
    all: { outcomes: all, missed: missed.flat().filter(Boolean) },
  });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  const env = { PATH: `${bin}:${process.env.PATH}` };

  for (let k = 0; k < 4; k++) {
    const r = run(dir, { ...env, MUTATION_SHARD: `${k}/4` });
    assert.equal(r.status, 0, r.stderr);
    const record = JSON.parse(readFileSync(join(dir, `target/mutants-shards/shard-${k}.json`), 'utf8'));
    assert.deepEqual({ ...record, diff: undefined }, { shard: k, of: 4, diff: undefined, ...counts[k], missedLines: missed[k] ?? [] });
  }
  const args = readFileSync(join(bin, 'args.log'), 'utf8').trim().split('\n');
  assert.deepEqual(
    args.map((a) => /--shard (\S+)/.exec(a)?.[1]),
    ['0/4', '1/4', '2/4', '3/4'],
  );
  assert.ok(args.every((a) => a.startsWith('mutants ') && a.includes('--in-diff target/mutants.diff')));
  assert.ok(args.every((a) => a.includes('--sharding round-robin')));
  assert.ok(args.every((a) => a.includes('--caught --unviable')));
  // The copy a mutant is tested in leaves out ignored files, as the copy of --baseline-only does.
  assert.ok(args.every((a) => a.includes(' --gitignore=true ')));

  const summed = run(dir, { MUTATION_SHARDS_FROM: join(dir, 'target/mutants-shards') });
  const whole = run(dir, env);
  const line = /^mutation-gate: 11 of 14 mutants caught \(78\.6%\), minimum 80%$/m;
  assert.equal(summed.status, 1);
  assert.equal(whole.status, 1);
  assert.match(summed.stderr, line);
  assert.match(whole.stderr, line);
  assert.doesNotMatch(readFileSync(join(bin, 'args.log'), 'utf8').trim().split('\n').at(-1), /--shard/);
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
  assert.match(r.stderr, /1 of 4 shards did not finish, so the change has no score: mutants \(2\)\./);
  assert.match(r.stderr, /cut off by its time limit/);
});

test('every missing shard is named at once', () => {
  const dir = repo();
  const shards = join(dir, 'shards');
  for (const k of [1, 3]) shard(shards, k, 4, {});
  const r = run(dir, { MUTATION_SHARDS_FROM: shards });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /2 of 4 shards did not finish, so the change has no score: mutants \(0\), mutants \(2\)\./);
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

// A stand-in for `cargo mutants --list --json` that prints `count` mutants, or `raw` as given.
const listingCargo = ({ count = 0, raw, status = 0 }) => {
  const bin = mkdtempSync(join(tmpdir(), 'list-cargo-'));
  const out = raw ?? JSON.stringify(Array.from({ length: count }, (_, i) => ({ name: `m${i}` })));
  writeFileSync(join(bin, 'out.json'), out);
  const script = `#!/bin/sh
echo "$*" >> "${bin}/args.log"
cat "${bin}/out.json"
exit ${status}
`;
  writeFileSync(join(bin, 'cargo'), script, { mode: 0o755 });
  return bin;
};

const planRun = (dir, bin) =>
  spawnSync('node', [GATE, '--plan', '--base', 'HEAD'], {
    cwd: dir,
    encoding: 'utf8',
    env: { PATH: `${bin}:${process.env.PATH}` },
  });

test('the plan aims at 6 mutants a shard within one wave of 15, then 36 a shard up to 40', () => {
  const cases = [
    [1, [0]],
    [6, [0]],
    [7, [0, 1]],
    [9, [0, 1]],
    [10, [0, 1]],
    [11, [0, 1]],
    [45, [...Array(8).keys()]],
    [84, [...Array(14).keys()]],
    [85, [...Array(15).keys()]],
    [88, [...Array(15).keys()]],
    [90, [...Array(15).keys()]],
    [150, [...Array(15).keys()]],
    [151, [...Array(15).keys()]],
    [540, [...Array(15).keys()]],
    [541, [...Array(16).keys()]],
    [600, [...Array(17).keys()]],
    [1421, [...Array(40).keys()]],
    [1418, [...Array(40).keys()]],
    [1440, [...Array(40).keys()]],
    [1441, [...Array(40).keys()]],
    [5000, [...Array(40).keys()]],
  ];
  for (const [count, shards] of cases) {
    const dir = repo();
    writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
    const bin = listingCargo({ count });
    const r = planRun(dir, bin);
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(JSON.parse(r.stdout), shards, String(count));
    assert.match(r.stderr, new RegExp(`${count} mutants in the change, so ${shards.length} shards?$`, 'm'));
    const args = readFileSync(join(bin, 'args.log'), 'utf8').trim();
    assert.equal(args, 'mutants --list --json --in-diff target/mutants.diff --all-features');
    assert.equal(readFileSync(join(dir, 'target/mutants.diff'), 'utf8').includes('+fn f() {}'), true);
  }
});

test('a plan for a change with no Rust, or none cargo-mutants can mutate, is one shard', () => {
  const dir = repo();
  const bin = listingCargo({ count: 3 });
  const none = planRun(dir, bin);
  assert.equal(none.status, 0, none.stderr);
  assert.equal(none.stdout, '[0]\n');
  assert.equal(existsSync(join(bin, 'args.log')), false);

  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const silent = planRun(dir, listingCargo({ raw: '' }));
  assert.equal(silent.status, 0, silent.stderr);
  assert.equal(silent.stdout, '[0]\n');
  assert.match(silent.stderr, /0 mutants in the change, so 1 shard$/m);
});

test('a plan that cannot list the mutants fails to run instead of guessing', () => {
  const bad = [
    [{ status: 1 }, /cargo mutants --list exited with 1/],
    [{ raw: '[{' }, /could not read the list of mutants/],
    [{ raw: '{"a":1}' }, /did not print a list/],
  ];
  for (const [opts, message] of bad) {
    const dir = repo();
    writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
    const r = planRun(dir, listingCargo(opts));
    assert.equal(r.status, 2, JSON.stringify(opts));
    assert.match(r.stderr, message);
    assert.equal(r.stdout, '');
  }
});

test('the plan needs no minimum, and a run still does', () => {
  const r = spawnSync('node', [GATE, '--base', 'HEAD'], { cwd: repo(), encoding: 'utf8' });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /--min <percent> is required/);
});

test('cargo-mutants builds incrementally with the ci profile, even where CI switched incremental off', () => {
  const bin = mkdtempSync(join(tmpdir(), 'env-cargo-'));
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\nenv > "${bin}/env.log"\necho "$*" > "${bin}/args"\n`, { mode: 0o755 });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, CARGO_INCREMENTAL: '0', MUTATION_SHARD: '0/1', KEPT: 'yes' });
  assert.equal(r.status, 0, r.stderr);
  const env = readFileSync(join(bin, 'env.log'), 'utf8').split('\n');
  for (const line of ['CARGO_INCREMENTAL=1', 'KEPT=yes']) assert.ok(env.includes(line), line);
  assert.equal(env.filter((l) => l.startsWith('CARGO_INCREMENTAL=')).length, 1);
  assert.match(readFileSync(join(bin, 'args'), 'utf8'), / --profile ci /);
});

// The gate and the coverage run only name the profile; what they build is what Cargo.toml says.
test('the ci profile is dev, optimised a little, with debug assertions and overflow checks on', () => {
  const manifest = readFileSync(new URL('../Cargo.toml', import.meta.url), 'utf8');
  const section = /^\[profile\.ci\]\n((?:[^[\n].*\n)+)/m.exec(manifest)?.[1];
  assert.ok(section, 'no [profile.ci] in Cargo.toml');
  assert.deepEqual(section.trim().split('\n'), [
    'inherits = "dev"',
    'opt-level = 1',
    'debug = 0',
    'lto = "off"',
    'incremental = true',
    'debug-assertions = true',
    'overflow-checks = true',
  ]);
  const makefile = readFileSync(new URL('../Makefile', import.meta.url), 'utf8');
  assert.match(makefile, /cargo llvm-cov nextest --cargo-profile ci /);
});

test('MUTATION_JOBS caps the jobs cargo-mutants runs and never raises them', () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const bin = join(dir, 'bin');
  mkdirSync(bin);
  // A stand-in cargo that records its arguments and finds no mutants.
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\necho "$@" > "${dir}/args"\n`, { mode: 0o755 });
  const jobsOf = (env) => {
    const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, ...env });
    assert.equal(r.status, 0, r.stderr);
    return /--jobs (\d+)/.exec(readFileSync(join(dir, 'args'), 'utf8'))[1];
  };
  assert.equal(jobsOf({ MUTATION_JOBS: '1' }), '1');
  assert.ok(Number(jobsOf({ MUTATION_JOBS: '99' })) <= 4);
});

test('a shard of fewer than 16 mutants runs one job, a longer one a job per two cores', () => {
  const jobsOf = (count, of) => {
    const dir = repo();
    writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
    const bin = mkdtempSync(join(tmpdir(), 'jobs-cargo-'));
    writeFileSync(
      join(bin, 'cargo'),
      `#!/bin/sh\ncase "$*" in *--list*) node -e 'console.log(JSON.stringify(Array(${count}).fill({})))';; *) echo "$@" > "${bin}/args";; esac\n`,
      { mode: 0o755 },
    );
    const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: `0/${of}` });
    assert.equal(r.status, 0, r.stderr);
    return /--jobs (\d+)/.exec(readFileSync(join(bin, 'args'), 'utf8'))[1];
  };
  const perTwoCores = String(Math.min(4, Math.max(1, Math.floor(availableParallelism() / 2))));
  assert.equal(jobsOf(150, 10), '1');
  assert.equal(jobsOf(47, 5), '1');
  assert.equal(jobsOf(160, 10), perTwoCores);
  assert.equal(jobsOf(490, 15), perTwoCores);
});

test('a local run with more mutants than the cap exits 3 and runs none', () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const bin = join(dir, 'bin');
  mkdirSync(bin);
  // A stand-in cargo: --list prints 151 mutants, and any other call is recorded as a run.
  writeFileSync(
    join(bin, 'cargo'),
    `#!/bin/sh\ncase "$*" in *--list*) node -e 'console.log(JSON.stringify(Array(151).fill({})))';; *) touch "${dir}/ran";; esac\n`,
    { mode: 0o755 },
  );
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_JOBS: '2' });
  assert.equal(r.status, 3, r.stderr);
  assert.match(r.stdout, /151 mutants, about 19 min/);
  assert.match(r.stderr, /too big to run locally/);
  assert.equal(existsSync(join(dir, 'ran')), false);
});

test('a local run passes its cap to every build and test run', () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const bin = join(dir, 'bin');
  mkdirSync(bin);
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\necho "$CARGO_BUILD_JOBS $RUST_TEST_THREADS" > "${dir}/env"\n`, { mode: 0o755 });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_JOBS: '2' });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(readFileSync(join(dir, 'env'), 'utf8').trim(), '2 2');
});

test('a local run caps the threads of nextest as well as of cargo test', () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const bin = join(dir, 'bin');
  mkdirSync(bin);
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\necho "$NEXTEST_TEST_THREADS" > "${dir}/env"\n`, { mode: 0o755 });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_JOBS: '2' });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(readFileSync(join(dir, 'env'), 'utf8').trim(), '2');
});

test('no CARGO_PROFILE variable reaches cargo-mutants to change what the ci profile builds', () => {
  const bin = mkdtempSync(join(tmpdir(), 'env-cargo-'));
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\nenv > "${bin}/env.log"\n`, { mode: 0o755 });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() {}\n');
  const asked = { CARGO_PROFILE_DEV_DEBUG: '2', CARGO_PROFILE_CI_OPT_LEVEL: '0', CARGO_PROFILE_DEV_OVERFLOW_CHECKS: 'false' };
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, ...asked, MUTATION_SHARD: '0/1' });
  assert.equal(r.status, 0, r.stderr);
  const env = readFileSync(join(bin, 'env.log'), 'utf8').split('\n');
  assert.deepEqual(env.filter((l) => l.startsWith('CARGO_PROFILE_')), []);
});
