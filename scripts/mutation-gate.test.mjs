// Tests for mutation-gate.mjs in its three CI modes (docs/decisions/0010 and 0012): the plan
// picks how many shards a change needs, a shard records its counts, and check-full sums every
// shard's record. Each test builds a throwaway git
// repository and runs the script there, so nothing here reads this repository or cargo.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, mkdirSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { availableParallelism, tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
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

// A stand-in for cargo-mutants: it logs its arguments, then writes the report kept for its
// shard (`all` when unsharded) where cargo-mutants would, and exits 2 when a mutant was missed.
const fakeCargo = (reports) => {
  const bin = mkdtempSync(join(tmpdir(), 'fake-cargo-'));
  for (const [k, { outcomes, missed, logs = {} }] of Object.entries(reports)) {
    writeFileSync(join(bin, `outcomes-${k}.json`), JSON.stringify({ outcomes: [], total_mutants: 0, success: 0, ...outcomes }));
    if (missed) writeFileSync(join(bin, `missed-${k}.txt`), missed.map((l) => l + '\n').join(''));
    mkdirSync(join(bin, `log-${k}`));
    for (const [name, text] of Object.entries(logs)) writeFileSync(join(bin, `log-${k}`, name), text);
  }
  const script = `#!/bin/sh
case "$*" in *--list*) echo '[{"package":"a"}]'; exit 0 ;; esac
[ "$1" = mutants ] || exit 0
echo "$*" >> "${bin}/args.log"
k=all
while [ $# -gt 0 ]; do [ "$1" = --shard ] && k=\${2%/*}; shift; done
mkdir -p target/mutants.out
cp "${bin}/outcomes-$k.json" target/mutants.out/outcomes.json
cp -R "${bin}/log-$k" target/mutants.out/log
if [ -f "${bin}/missed-$k.txt" ]; then cp "${bin}/missed-$k.txt" target/mutants.out/missed.txt; exit 2; fi
`;
  writeFileSync(join(bin, 'cargo'), script, { mode: 0o755 });
  return bin;
};

// A mutant's log as cargo-mutants 27.1.0 writes it: the diff, then the build, then the tests.
const mutantLog = (tests, { diff = '' } = {}) => `
*** a.rs:1:1: replace f -> bool with true

*** mutation diff:
--- a.rs
+++ replace f -> bool with true
${diff}

*** /x/cargo nextest run --no-run --cargo-profile=ci

*** result: Success

*** /x/cargo nextest run --cargo-profile=ci
${tests}

*** result: Failure(100)
`;
const outcome = (name, log, summary = 'CaughtMutant') => ({ scenario: { Mutant: { name } }, summary, log_path: log && `log/${log}` });

// One caught mutant per kind of log; returns the gate's run over them.
const catching = (cases, { logged = true } = {}) => {
  const entries = Object.entries(cases);
  const bin = fakeCargo({
    all: {
      outcomes: {
        caught: entries.length,
        missed: 1,
        timeout: 0,
        unviable: 0,
        outcomes: [...entries.map(([name]) => outcome(name, `${name}.log`)), outcome('unnoticed', 'unnoticed.log', 'MissedMutant')],
      },
      logs: logged ? Object.fromEntries(entries.filter(([, text]) => text !== null).map(([name, text]) => [`${name}.log`, text])) : {},
    },
  });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  return run(dir, { PATH: `${bin}:${process.env.PATH}` });
};
const catchersOf = (r) => r.stdout.split('\n').filter((l) => l.startsWith('CAUGHT BY '));

test('each caught mutant is printed with the first test that failed in its log', () => {
  const quoted = '+        FAIL [   0.001s] (1/1) a quoted::from_the_source';
  const r = catching({
    fail: mutantLog(
      [
        '        PASS [   0.004s] (  1/120) ccworld model::tests::passes',
        '        FAIL [   0.012s] ( 12/120) ccworld gallery::pins::drifting_snow',
        '  stdout ───',
        '    test gallery::pins::drifting_snow ... FAILED',
        '        FAIL [   0.020s] ( 13/120) ccworld model::tests::later',
      ].join('\n'),
      { diff: quoted },
    ),
    hung: mutantLog(
      [
        '        SLOW [> 30.000s] (───) ccworld-json a::waits',
        ' TERMINATING [>120.000s] (───) ccworld-json a::waits',
        '     TIMEOUT [ 120.006s] (1/1) ccworld-json a::waits',
      ].join('\n'),
    ),
    crashed: mutantLog('     SIGSEGV [   0.100s] (2/9) ccworld::hunt paints'),
    leaked: mutantLog(' FAIL + LEAK [   0.100s] ccworld-term diff::tests::t'),
    coloured: mutantLog('        \x1b[31;1mFAIL\x1b[0m [   0.012s] (1/2) \x1b[35;1mccworld\x1b[0m tests::red'),
    libtest: mutantLog('running 2 tests\ntest diff::tests::kept ... ok\ntest src/a.rs - a::f (line 3) ... FAILED'),
    nameless: mutantLog('memory allocation of 9 bytes failed', { diff: quoted }),
    cut: 'FAIL',
    gone: null,
  });
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(catchersOf(r), [
    'CAUGHT BY ccworld gallery::pins::drifting_snow: fail',
    'CAUGHT BY ccworld-json a::waits: hung',
    'CAUGHT BY ccworld::hunt paints: crashed',
    'CAUGHT BY ccworld-term diff::tests::t: leaked',
    'CAUGHT BY ccworld tests::red: coloured',
    'CAUGHT BY src/a.rs - a::f (line 3): libtest',
    'CAUGHT BY (no failing test named in its log): nameless',
    'CAUGHT BY (no failing test named in its log): cut',
    'CAUGHT BY (no log to read): gone',
  ]);
  assert.match(r.stdout, /^mutation-gate: 9 of 10 mutants caught \(90\.0%\), minimum 80%$/m);
});

test('the names of the catching tests change neither the verdict nor the shard record', () => {
  const report = (extra) => ({ caught: 1, missed: 3, timeout: 0, unviable: 0, ...extra });
  const odd = [null, {}, { summary: 'CaughtMutant' }, { summary: 'CaughtMutant', log_path: 7 }, { summary: 'CaughtMutant', log_path: 'log' }];
  const results = [{}, { outcomes: 'odd' }, { outcomes: odd }].map((extra) => {
    const bin = fakeCargo({ all: { outcomes: report(extra) }, 0: { outcomes: report(extra) } });
    const dir = repo();
    writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
    const env = { PATH: `${bin}:${process.env.PATH}` };
    const whole = run(dir, env);
    const part = run(dir, { ...env, MUTATION_SHARD: '0/1' });
    const record = readFileSync(join(dir, 'target/mutants-shards/shard-0.json'), 'utf8');
    return [whole.status, whole.stderr.replace(/^.*warning.*\n/m, ''), part.status, JSON.parse(record)];
  });
  assert.equal(results[0][0], 1);
  assert.equal(results[0][2], 0);
  assert.deepEqual(results[1], results[0]);
  assert.deepEqual(results[2], results[0]);
});

test('a shard names its catches, and no more than 40 of them', () => {
  const caughtOf = (count) => {
    const outcomes = Array.from({ length: count }, (_, i) => outcome(`m${i}`, 'one.log'));
    const bin = fakeCargo({
      0: {
        outcomes: { caught: count, missed: 0, timeout: 0, unviable: 0, outcomes },
        logs: { 'one.log': mutantLog('        FAIL [   0.012s] (1/2) ccworld tests::one') },
      },
    });
    const dir = repo();
    writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
    const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: '0/1' });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, new RegExp(`shard 0/1 recorded ${count} caught`));
    return r.stdout;
  };
  const all = caughtOf(40);
  assert.equal(all.match(/^CAUGHT BY ccworld tests::one: m\d+$/gm).length, 40);
  assert.doesNotMatch(all, /not listed/);
  const cut = caughtOf(43);
  assert.equal(cut.match(/^CAUGHT BY /gm).length, 40);
  assert.match(cut, /^mutation-gate: 3 more caught mutants are not listed$/m);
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

// A stand-in cargo that records its arguments and finds no mutants; returns how the tests ran.
const testToolOf = (files) => {
  const dir = repo();
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
  const bin = join(dir, 'bin');
  mkdirSync(bin);
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\necho "$@" > "${dir}/args"\n`, { mode: 0o755 });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}` });
  assert.equal(r.status, 0, r.stderr);
  return { tool: /--test-tool (\S+)/.exec(readFileSync(join(dir, 'args'), 'utf8'))?.[1], stdout: r.stdout };
};

test('the tests run under nextest when no doc comment can hold a doctest', () => {
  const plain = [
    '//! A module.',
    '/// A function; ```code``` would be a fence, and so are the lines below if they were doc.',
    '// ```',
    '//// ```',
    '/// a paragraph',
    '///     with a deeper line that continues it',
    'fn f() { let _ = "src/**/x"; }',
  ].join('\n');
  const { tool, stdout } = testToolOf({ 'new.rs': '/// One.\nfn f() {}\n', 'other.rs': plain.replace('```code```', 'code') });
  assert.equal(tool, 'nextest');
  assert.doesNotMatch(stdout, /doctest/);
});

test('an attribute that only asks whether rustdoc is building adds no doctest', () => {
  const conditions = {
    cfg: '#[cfg(doc)]\nuse crate::Thing;\n',
    negated: '#![cfg(not(doc))]\n',
    'cfg_attr that adds no doc text': '#[cfg_attr(doc, allow(dead_code))]\nfn f() {}\n',
  };
  for (const [name, text] of Object.entries(conditions)) {
    assert.equal(testToolOf({ 'lib.rs': text }).tool, 'nextest', name);
  }
});

test('a doc comment that may hold a doctest keeps the tests under cargo test', () => {
  const doctests = {
    fenced: '/// x\n/// ```\n/// assert!(true);\n/// ```\nfn f() {}\n',
    tilde: '//! ~~~\n//! 1;\n//! ~~~\n',
    indented: '/// x\n///\n///     assert!(true);\nfn f() {}\n',
    'indented first': '///     assert!(true);\nfn f() {}\n',
    attribute: '#![doc = include_str!("README.md")]\n',
    'conditional attribute': '#[cfg_attr(doc, doc = include_str!("README.md"))]\nfn f() {}\n',
    'conditional attribute over several lines': '#[cfg_attr(\n    doc,\n    doc = include_str!("README.md")\n)]\nfn f() {}\n',
    'attribute list': '#[doc(alias = "g")]\nfn f() {}\n',
    'block comment': '/** x */\nfn f() {}\n',
    'block comment, opened alone': '/**\n x\n */\nfn f() {}\n',
    'inner block comment': '/*! x */\n',
  };
  for (const [name, text] of Object.entries(doctests)) {
    const { tool, stdout } = testToolOf({ 'new.rs': 'fn g() {}\n', 'lib.rs': text });
    assert.equal(tool, 'cargo', name);
    assert.match(stdout, /may hold a doctest, which nextest would not run; testing with cargo test/, name);
  }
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

const PER_TEST_LIMIT = '[profile.default]\nslow-timeout = { period = "30s", terminate-after = 4 }\n';

// Runs the gate on `files` with a stand-in cargo; returns its arguments and the ordering it wrote.
const orderOf = (files) => {
  const dir = repo();
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), text);
  }
  const bin = mkdtempSync(join(tmpdir(), 'order-cargo-'));
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\necho "$@" > "${bin}/args"\n`, { mode: 0o755 });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}` });
  assert.equal(r.status, 0, r.stderr);
  const config = join(dir, 'target/mutants-nextest.toml');
  return { args: readFileSync(join(bin, 'args'), 'utf8'), config: existsSync(config) ? readFileSync(config, 'utf8') : null };
};

test('nextest runs the tests of the changed modules first, then those of their top modules', () => {
  const { args, config } = orderOf({
    'crates/a/src/world/snow/wind.rs': 'fn f() {}\n',
    'crates/a/src/world/mod.rs': 'fn f() {}\n',
    'crates/b/src/ui.rs': 'fn f() {}\n',
    'crates/a/src/main.rs': 'fn f() {}\n',
    'crates/a/tests/it.rs': 'fn f() {}\n',
    'crates/a/tests/data/anim/drifting-snow.txt': '1\n',
    'crates/a/tests/data/other.txt': '1\n',
  });
  assert.equal(
    config,
    PER_TEST_LIMIT +
      "[[profile.default.overrides]]\nfilter = 'test(/^(gallery::pins::drifting_snow)$/)'\npriority = 100\n" +
      "[[profile.default.overrides]]\nfilter = 'test(/^(ui|world|world::snow::wind)::/)'\npriority = 90\n" +
      "[[profile.default.overrides]]\nfilter = 'test(/^(ui|world)::/)'\npriority = 50\n",
  );
  assert.match(args, /--cargo-test-arg=--tool-config-file=ccworld-gate:\/\S*target\/mutants-nextest\.toml .*-- --locked/);
});

test('a change outside any module keeps the order and still limits each test', () => {
  const { args, config } = orderOf({ 'crates/a/src/lib.rs': 'fn f() {}\n', 'crates/a/tests/it.rs': 'fn f() {}\n' });
  assert.equal(config, PER_TEST_LIMIT);
  assert.match(args, /--test-tool nextest .*--cargo-test-arg=--tool-config-file=ccworld-gate:\/\S*target\/mutants-nextest\.toml .*-- --locked/);
});

test('tests under cargo test get no nextest config', () => {
  const { args, config } = orderOf({ 'crates/a/src/world.rs': '/// ```\n/// 1;\n/// ```\nfn f() {}\n' });
  assert.equal(config, null);
  assert.match(args, /--test-tool cargo /);
  assert.doesNotMatch(args, /tool-config-file/);
});

// With MUTATION_BASELINE=skip no unmutated run has shown that the tree builds, so a tree that
// does not compile (every mutant unviable) must not read as a change with nothing to judge.
const BROKEN_TREE = /3 mutants were listed, but none could be judged: all 3 are unviable.*baseline was skipped.*does not compile/s;

// Each such shard proved its own tree, so these mutants are ones that cannot compile.
test('summed shards with every listed mutant unviable pass, though the baseline was skipped', () => {
  const dir = repo();
  const shards = fourShards(dir, [{ unviable: 2 }, { unviable: 1 }, {}, {}]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards, MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.doesNotMatch(r.stderr, BROKEN_TREE);
  assert.match(r.stdout, /no viable mutants/);
});

test('summed shards with no mutant listed pass when the baseline was skipped', () => {
  const dir = repo();
  const r = run(dir, { MUTATION_SHARDS_FROM: fourShards(dir, [{}, {}, {}, {}]), MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /no viable mutants/);
});

test('summed shards with some caught mutants pass when the baseline was skipped, unviable ones left out', () => {
  const dir = repo();
  const shards = fourShards(dir, [{ unviable: 5 }, { caught: 4, unviable: 1 }, { caught: 1 }, {}]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards, MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /^mutation-gate: 5 of 5 mutants caught \(100\.0%\), minimum 80%$/m);
});

test('summed shards with every mutant unviable still pass as before when the baseline ran', () => {
  for (const env of [{}, { MUTATION_BASELINE: 'run' }]) {
    const dir = repo();
    const r = run(dir, { MUTATION_SHARDS_FROM: fourShards(dir, [{ unviable: 2 }, { unviable: 1 }, {}, {}]), ...env });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /no viable mutants/);
  }
});

test('a baseline mode other than run or skip cannot run', () => {
  const dir = repo();
  const r = run(dir, { MUTATION_SHARDS_FROM: fourShards(dir, [{}, {}, {}, {}]), MUTATION_BASELINE: 'maybe' });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /MUTATION_BASELINE must be run or skip/);
});

test('a shard whose mutants are all unviable still records and passes when the baseline was skipped', () => {
  const bin = fakeCargo({ 1: { outcomes: { caught: 0, missed: 0, timeout: 0, unviable: 3 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  const env = { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: '1/4' };

  for (const baseline of [{ MUTATION_BASELINE: 'skip' }, {}]) {
    rmSync(join(dir, 'target/mutants-shards'), { recursive: true, force: true });
    const r = run(dir, { ...env, ...baseline });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /shard 1\/4 recorded 0 caught, 0 missed, 0 timeout, 3 unviable/);
    assert.doesNotMatch(r.stderr, /none could be judged/);
    const record = JSON.parse(readFileSync(join(dir, 'target/mutants-shards/shard-1.json'), 'utf8'));
    assert.equal(record.unviable, 3);
  }
});

test('a shard with no mutant, or with caught ones, passes when the baseline was skipped', () => {
  const none = { caught: 0, missed: 0, timeout: 0, unviable: 0 };
  const bin = fakeCargo({ 0: { outcomes: none }, 1: { outcomes: { ...none, caught: 2, unviable: 3 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  for (const k of [0, 1]) {
    const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: `${k}/4`, MUTATION_BASELINE: 'skip' });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, new RegExp(`shard ${k}/4 recorded`));
  }
  assert.equal(JSON.parse(readFileSync(join(dir, 'target/mutants-shards/shard-1.json'), 'utf8')).unviable, 3);
});

test('an unsharded run whose mutants are all unviable fails when the baseline was skipped', () => {
  const bin = fakeCargo({ all: { outcomes: { caught: 0, missed: 0, timeout: 0, unviable: 3 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  const env = { PATH: `${bin}:${process.env.PATH}` };
  const skipped = run(dir, { ...env, MUTATION_BASELINE: 'skip' });
  assert.equal(skipped.status, 1, skipped.stdout);
  assert.match(skipped.stderr, BROKEN_TREE);
  const ran = run(dir, env);
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /no viable mutants/);
});

test('an unsharded report without an unviable count cannot be judged when the baseline was skipped', () => {
  const bin = fakeCargo({ all: { outcomes: { caught: 4, missed: 0, timeout: 0 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  const env = { PATH: `${bin}:${process.env.PATH}` };
  const skipped = run(dir, { ...env, MUTATION_BASELINE: 'skip' });
  assert.equal(skipped.status, 2);
  assert.match(skipped.stderr, /unexpected report format/);
  assert.equal(run(dir, env).status, 0);
});

// A stand-in cargo for a run that proves the unmutated tree. `--list` prints `mutants`, a
// mutants run writes `outcomes`, and every build or test logs its arguments and environment and
// the files of the tree it was started in; `then` is shell run at the end of it.
const provingCargo = ({ mutants = [{ package: 'b' }, { package: 'a' }, { package: 'b' }], outcomes, then = '' } = {}) => {
  const bin = mkdtempSync(join(tmpdir(), 'proof-cargo-'));
  writeFileSync(join(bin, 'list.json'), JSON.stringify(mutants));
  writeFileSync(join(bin, 'outcomes.json'), JSON.stringify(outcomes ?? {}));
  const script = `#!/bin/sh
case "$*" in
  "mutants --list"*) cat "${bin}/list.json"; exit 0 ;;
  mutants*) echo "$*" >> "${bin}/runs.log"; mkdir -p target/mutants.out; cp "${bin}/outcomes.json" target/mutants.out/; exit 0 ;;
esac
echo "$*" >> "${bin}/calls.log"
pwd -P > "${bin}/cwd"
find . \\( -type f -o -type l \\) | sort > "${bin}/files"
env > "${bin}/env.log"
if [ -f target/mutants-nextest.toml ]; then touch "${bin}/config-in-copy"; fi
${then}
`;
  writeFileSync(join(bin, 'cargo'), script, { mode: 0o755 });
  return bin;
};
const logOf = (bin, name) => (existsSync(join(bin, name)) ? readFileSync(join(bin, name), 'utf8').trim().split('\n') : []);

const prove = (dir, bin, env = {}) =>
  spawnSync('node', [GATE, '--baseline-only', '--base', 'HEAD'], {
    cwd: dir,
    encoding: 'utf8',
    env: { PATH: `${bin}:${process.env.PATH}`, ...env },
  });

const changedRepo = () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  return dir;
};

test('the unmutated tree is built and tested one package at a time with the commands of a mutant', () => {
  const dir = changedRepo();
  const bin = provingCargo();
  const r = prove(dir, bin, { CARGO_INCREMENTAL: '0', CARGO_PROFILE_DEV_DEBUG: '2' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /the unmutated tree passes/);
  const calls = logOf(bin, 'calls.log').map((c) => c.replace(/ccworld-gate:\S+\/target\/mutants-nextest\.toml/, 'CONFIG'));
  assert.deepEqual(
    calls,
    ['a', 'b'].flatMap((p) => [
      `nextest run --no-run --cargo-profile=ci --verbose --package=${p} --all-features`,
      `nextest run --cargo-profile=ci --verbose --package=${p} --all-features --tool-config-file=CONFIG --locked`,
    ]),
  );
  assert.equal(readFileSync(join(dir, 'target/mutants-nextest.toml'), 'utf8'), PER_TEST_LIMIT);
  const env = logOf(bin, 'env.log');
  for (const line of ['INSTA_UPDATE=no', 'INSTA_FORCE_PASS=0', 'CARGO_INCREMENTAL=1']) assert.ok(env.includes(line), line);
  assert.deepEqual(env.filter((l) => l.startsWith('CARGO_PROFILE_')), []);
});

test('the unmutated tree is a copy without version control, ignored files, the top target or reports, removed after', () => {
  const dir = repo();
  const put = (name, text) => {
    mkdirSync(dirname(join(dir, name)), { recursive: true });
    writeFileSync(join(dir, name), text);
  };
  const git = (...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd: dir, stdio: 'ignore' });
  put('.gitignore', 'ignored.txt\n/target/\n*.log\n');
  put('tracked.txt', 'as committed\n');
  put('gone.txt', 'deleted later\n');
  put('forced.log', 'tracked, yet ignored\n');
  symlinkSync('tracked.txt', join(dir, 'link'));
  git('add', '-A');
  git('add', '-f', 'forced.log');
  git('commit', '-qm', 'files');
  rmSync(join(dir, 'gone.txt'));
  put('tracked.txt', 'edited\n');
  put('new.rs', 'fn f() -> bool { true }\n');
  put('ignored.txt', 'x\n');
  put('target/built', 'x\n');
  put('mutants.out/outcomes.json', '{}');
  put('deep/target/kept', 'only the top target is left out\n');

  const bin = provingCargo({ then: 'cat tracked.txt > "${0%/*}/tracked"; test -L link && touch "${0%/*}/linked"' });
  const r = prove(dir, bin);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(logOf(bin, 'files'), ['./.gitignore', './deep/target/kept', './link', './new.rs', './tracked.txt']);
  assert.deepEqual(logOf(bin, 'tracked'), ['edited']);
  assert.ok(existsSync(join(bin, 'linked')), 'the symlink was not copied as a link');
  const [copy] = logOf(bin, 'cwd');
  assert.notEqual(copy, realpathSync(dir));
  assert.match(basename(copy), /^cargo-mutants-/);
  assert.equal(existsSync(copy), false);
  assert.equal(existsSync(join(bin, 'config-in-copy')), false);
});

test('an unmutated tree that does not build or test fails, and stops at the first failure', () => {
  for (const [then, message, count] of [
    ['case "$*" in *--no-run*) exit 101 ;; esac', /the build of a failed in an unmutated copy/, 1],
    ['case "$*" in *--locked*) exit 100 ;; esac', /the tests of a failed in an unmutated copy/, 2],
  ]) {
    const bin = provingCargo({ then });
    const r = prove(changedRepo(), bin);
    assert.equal(r.status, 1, r.stdout);
    assert.match(r.stderr, message);
    assert.equal(logOf(bin, 'calls.log').length, count);
    assert.equal(existsSync(logOf(bin, 'cwd')[0]), false);
  }
});

test('unmutated tests that run too close to the timeout of a mutant fail', () => {
  const bin = provingCargo({ then: 'case "$*" in *--locked*) exec sleep 20 ;; esac' });
  const r = prove(changedRepo(), bin, { MUTATION_BASELINE_LIMIT_S: '1' });
  assert.equal(r.status, 1, r.stdout);
  assert.match(r.stderr, /the tests of a ran past 1 s .* 900 s timeout/);
});

test('a tree that may hold a doctest is proven with cargo test, with no nextest config', () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), '/// ```\n/// 1;\n/// ```\nfn f() {}\n');
  const bin = provingCargo({ mutants: [{ package: 'a' }] });
  const r = prove(dir, bin);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(logOf(bin, 'calls.log'), [
    'test --no-run --profile=ci --verbose --package=a --all-features',
    'test --profile=ci --verbose --package=a --all-features --locked',
  ]);
});

test('with no Rust change, or no mutant in it, there is nothing to prove and nothing is built', () => {
  for (const dir of [repo(), changedRepo()]) {
    const bin = provingCargo({ mutants: [] });
    const r = prove(dir, bin);
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /nothing to prove/);
    assert.deepEqual(logOf(bin, 'calls.log'), []);
  }
});

test('a list of mutants that names no package cannot prove the tree', () => {
  const r = prove(changedRepo(), provingCargo({ mutants: [{ name: 'm' }] }));
  assert.equal(r.status, 2);
  assert.match(r.stderr, /named no package/);
});

test('a skipped baseline runs mutants with the fixed timeout, which only a CI run does', () => {
  const flags = (env) => {
    const bin = provingCargo({ outcomes: { caught: 1, missed: 0, timeout: 0, unviable: 0 } });
    const r = run(changedRepo(), { PATH: `${bin}:${process.env.PATH}`, ...env });
    assert.equal(r.status, 0, r.stderr);
    return logOf(bin, 'runs.log')[0];
  };
  for (const env of [{ MUTATION_SHARD: '0/1', MUTATION_BASELINE: 'skip' }, { MUTATION_BASELINE: 'skip' }]) {
    assert.match(flags(env), / --baseline=skip --timeout 900 .*-- --locked$/);
  }
  for (const env of [{ MUTATION_SHARD: '0/1' }, {}, { MUTATION_BASELINE: 'run' }, { MUTATION_BASELINE: 'skip', MUTATION_JOBS: '2' }]) {
    assert.doesNotMatch(flags(env), /--baseline|--timeout/, JSON.stringify(env));
  }
});

test('the cargo test fallback for doctests gets the fixed timeout and no per-test limit', () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), '/// ```\n/// 1;\n/// ```\nfn f() {}\n');
  const bin = provingCargo({ outcomes: { caught: 1, missed: 0, timeout: 0, unviable: 0 } });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(logOf(bin, 'runs.log')[0], /--test-tool cargo .*--baseline=skip --timeout 900 -- --locked$/);
});

test('a shard that skipped the baseline and could judge nothing proves the tree before it records', () => {
  const unviable = { caught: 0, missed: 0, timeout: 0, unviable: 2 };
  const shardRun = (outcomes, env, then = '') => {
    const dir = changedRepo();
    const bin = provingCargo({ mutants: [{ package: 'a' }], outcomes, then });
    const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: '0/1', ...env });
    return { r, calls: logOf(bin, 'calls.log').length, recorded: existsSync(join(dir, 'target/mutants-shards/shard-0.json')) };
  };
  const skip = { MUTATION_BASELINE: 'skip' };

  const broken = shardRun(unviable, skip, 'exit 101');
  assert.equal(broken.r.status, 1, broken.r.stdout);
  assert.match(broken.r.stderr, /the build of a failed in an unmutated copy/);
  assert.equal(broken.recorded, false);

  const sound = shardRun(unviable, skip);
  assert.equal(sound.r.status, 0, sound.r.stderr);
  assert.deepEqual([sound.calls, sound.recorded], [2, true]);

  for (const [outcomes, env] of [[{ ...unviable, missed: 1 }, skip], [unviable, {}]]) {
    const judged = shardRun(outcomes, env, 'exit 101');
    assert.equal(judged.r.status, 0, judged.r.stderr);
    assert.deepEqual([judged.calls, judged.recorded], [0, true]);
  }

  // A catch is confirmed on the same tree, so it cannot be recorded where that tree does not build.
  const caught = shardRun({ ...unviable, caught: 1 }, skip, 'exit 101');
  assert.equal(caught.r.status, 1, caught.r.stdout);
  assert.match(caught.r.stderr, /the build of a failed in an unmutated copy/);
  assert.deepEqual([caught.calls, caught.recorded], [1, false]);
});

const RUNNER = 'CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER';
const failLine = (binary, name, status = 'FAIL') => `        ${status} [   0.012s] (1/9) ${binary} ${name}`;

// A shard that skipped the baseline, with a stand-in cargo. `caught` maps each caught mutant to
// the lines its tests printed (null: no log), `timedOut` likewise. The stand-in leaves a scratch
// directory as --leak-dirs does, a copy of the tree with `scratch` written over it (null: none).
// A run of named tests passes each of them unless `named` says what it prints and how it exits;
// `whole` says the same of a run of the whole suite.
const confirmShard = ({ caught = {}, timedOut = {}, listed = [{ package: 'a' }, { package: 'b' }], scratch = {}, named, whole, env = {}, report = {}, files = {} } = {}) => {
  const bin = realpathSync(mkdtempSync(join(tmpdir(), 'confirm-cargo-')));
  const temp = realpathSync(mkdtempSync(join(tmpdir(), 'confirm-tmp-')));
  const entries = [...Object.entries(caught).map((e) => [...e, 'CaughtMutant']), ...Object.entries(timedOut).map((e) => [...e, 'Timeout'])];
  const spec = {
    listed,
    scratch,
    named,
    whole,
    report: {
      caught: Object.keys(caught).length,
      timeout: Object.keys(timedOut).length,
      missed: 0,
      unviable: 0,
      outcomes: entries.map(([mutant, , summary]) => outcome(mutant, `${mutant}.log`, summary)),
      ...report,
    },
    logs: Object.fromEntries(entries.filter(([, tests]) => tests !== null).map(([mutant, tests]) => [`${mutant}.log`, mutantLog(tests)])),
  };
  writeFileSync(join(bin, 'spec.json'), JSON.stringify(spec));
  writeFileSync(
    join(bin, 'cargo'),
    `#!${process.execPath}
const fs = require('node:fs');
const path = require('node:path');
const bin = ${JSON.stringify(bin)};
const spec = JSON.parse(fs.readFileSync(bin + '/spec.json', 'utf8'));
const args = process.argv.slice(2);
if (args[0] === 'mutants' && args.includes('--list')) {
  console.log(JSON.stringify(spec.listed));
} else if (args[0] === 'mutants') {
  fs.writeFileSync(bin + '/run.json', JSON.stringify({ args: args.join(' '), tmpdir: process.env.TMPDIR }));
  fs.mkdirSync('target/mutants.out/log', { recursive: true });
  fs.writeFileSync('target/mutants.out/outcomes.json', JSON.stringify(spec.report));
  for (const [name, text] of Object.entries(spec.logs)) fs.writeFileSync('target/mutants.out/log/' + name, text);
  if (args.includes('--leak-dirs') && spec.scratch !== null) {
    const dir = path.join(process.env.TMPDIR, 'cargo-mutants-left.tmp');
    const top = process.cwd();
    fs.cpSync(top, dir, { recursive: true, filter: (from) => !['.git', 'target'].includes(path.relative(top, from)) });
    for (const [name, text] of Object.entries(spec.scratch)) fs.writeFileSync(path.join(dir, name), text);
    fs.mkdirSync(path.join(dir, 'target'));
    fs.writeFileSync(path.join(dir, 'target/built'), '');
  }
} else {
  const call = { args, cwd: process.cwd(), tmpdir: process.env.TMPDIR, insta: process.env.INSTA_UPDATE, runner: process.env.${RUNNER} };
  fs.appendFileSync(bin + '/calls.jsonl', JSON.stringify(call) + '\\n');
  if (args.includes('--no-run')) process.exit(0);
  const filter = args[args.indexOf('-E') + 1];
  const passes = () => [...filter.matchAll(/binary_id\\(=([^)]+)\\) & test\\(=([^)]+)\\)/g)]
    .map((m) => '        \\x1b[32;1mPASS\\x1b[0m [   0.001s] (1/1) ' + m[1] + ' ' + m[2]).join('\\n');
  const said = (args.includes('-E') ? spec.named : spec.whole) ?? { output: args.includes('-E') ? passes() : '', status: 0 };
  process.stderr.write(said.output + '\\n');
  if (said.sleep) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, said.sleep);
  process.exitCode = said.status;
}
`,
    { mode: 0o755 },
  );
  const dir = realpathSync(repo());
  for (const [name, text] of Object.entries({ 'new.rs': 'fn f() -> bool { true }\n', ...files })) writeFileSync(join(dir, name), text);
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, TMPDIR: temp, MUTATION_SHARD: '0/1', MUTATION_BASELINE: 'skip', [RUNNER]: 'prlimit --', ...env });
  const calls = logOf(bin, 'calls.jsonl').map((l) => JSON.parse(l));
  const tests = calls.filter((c) => !c.args.includes('--no-run'));
  return {
    r,
    dir,
    temp,
    calls,
    tests,
    mutants: JSON.parse(readFileSync(join(bin, 'run.json'), 'utf8')),
    filters: tests.map((c) => (c.args.includes('-E') ? c.args[c.args.indexOf('-E') + 1] : null)),
    recorded: existsSync(join(dir, 'target/mutants-shards/shard-0.json')),
    left: readdirSync(temp),
  };
};
const only = (binary, name) => `(binary_id(=${binary}) & test(=${name}))`;

test('the tests that caught run again, and only they, in the scratch directory the mutants were built in', () => {
  const s = confirmShard({
    caught: {
      m1: failLine('a', 'world::tests::sails'),
      m2: failLine('a', 'world::tests::sails'),
      m3: failLine('a::bin/a', 'tests::starts', 'SIGSEGV'),
      m4: failLine('b::hunt_keys', 'presses', 'TIMEOUT'),
    },
    timedOut: { m5: failLine('a', 'clock::tests::ticks') },
  });
  assert.equal(s.r.status, 0, s.r.stderr);
  assert.equal(s.recorded, true);
  assert.deepEqual(s.filters, [
    [only('a', 'clock::tests::ticks'), only('a', 'world::tests::sails'), only('a::bin/a', 'tests::starts')].join(' | '),
    only('b::hunt_keys', 'presses'),
  ]);
  assert.match(s.mutants.args, / --leak-dirs .*-- --locked$/);
  assert.equal(dirname(s.mutants.tmpdir), s.temp);
  const scratch = join(s.mutants.tmpdir, 'cargo-mutants-left.tmp');
  for (const call of s.calls) {
    assert.deepEqual([call.cwd, call.tmpdir, call.insta, call.runner], [scratch, s.mutants.tmpdir, 'no', 'prlimit --']);
  }
  // Built and tested as cargo-mutants does a mutant, the named tests aside.
  const flags = ['--cargo-profile=ci', '--verbose', '--package=a', '--all-features'];
  assert.deepEqual(s.calls[0].args, ['nextest', 'run', '--no-run', ...flags]);
  const config = `--tool-config-file=ccworld-gate:${join(s.dir, 'target/mutants-nextest.toml')}`;
  assert.deepEqual(s.calls[1].args, ['nextest', 'run', ...flags, '-E', s.filters[0], config, '--locked']);
  assert.ok(s.mutants.args.includes(`--cargo-test-arg=${config} `));
  assert.deepEqual(s.left, []);
});

test('a test that caught and also fails on the unmutated tree fails the shard, which names it', () => {
  for (const status of ['FAIL', 'TIMEOUT', 'SIGABRT']) {
    const s = confirmShard({ caught: { m1: failLine('a', 'world::tests::sails') }, named: { output: failLine('a', 'world::tests::sails', status), status: 100 } });
    assert.equal(s.r.status, 1, s.r.stdout);
    assert.match(s.r.stderr, /^mutation-gate: a world::tests::sails fails on an unmutated tree on this runner\./m, status);
    assert.equal(s.recorded, false);
    assert.equal(s.tests.length, 1);
    assert.deepEqual(s.left, []);
  }
});

test('a confirming run that runs out of time fails the shard, which names its tests', () => {
  const s = confirmShard({ caught: { m1: failLine('a', 'world::tests::sails') }, named: { output: '', status: 0, sleep: 20_000 }, env: { MUTATION_BASELINE_LIMIT_S: '1' } });
  assert.equal(s.r.status, 1, s.r.stdout);
  assert.match(s.r.stderr, /a world::tests::sails ran past 1 s on an unmutated tree/);
  assert.equal(s.recorded, false);
});

test('a catch whose test cannot be named runs the whole unmutated suite of every package', () => {
  const sails = failLine('a', 'world::tests::sails');
  const cases = {
    'no failing line': { caught: { m1: sails, m2: 'memory allocation failed' } },
    'no log': { caught: { m1: sails, m2: null } },
    'a cargo test line, which names no binary': { caught: { m1: 'test world::tests::sails ... FAILED' } },
    'a name a filter cannot hold': { caught: { m1: failLine('a', 'world::tests::sails)') } },
    'a timeout that names none': { caught: { m1: sails }, timedOut: { m2: '        SLOW [> 30.000s] (───) a slow::one' } },
    'fewer outcomes than counted': { caught: { m1: sails }, report: { caught: 2 } },
    'no outcomes': { caught: { m1: sails }, report: { outcomes: undefined } },
  };
  for (const [why, options] of Object.entries(cases)) {
    const s = confirmShard(options);
    assert.equal(s.r.status, 0, `${why}: ${s.r.stderr}`);
    assert.match(s.r.stdout, /so the whole unmutated suite runs$/m, why);
    assert.deepEqual(s.filters, [null, null], why);
    assert.deepEqual(s.tests.map((c) => c.args.find((a) => a.startsWith('--package='))), ['--package=a', '--package=b'], why);
    assert.equal(s.recorded, true, why);
  }
  const failing = confirmShard({ caught: { m1: null }, whole: { output: failLine('a', 'world::tests::sails'), status: 100 } });
  assert.equal(failing.r.status, 1, failing.r.stdout);
  assert.match(failing.r.stderr, /the tests of a failed in an unmutated copy of the tree: a world::tests::sails fails/);
  assert.equal(failing.recorded, false);
});

test('a confirming run that does not show each named test passing runs the whole suite', () => {
  const passed = '        PASS [   0.001s] (1/1) a world::tests::sails';
  const cases = {
    'no test matched': { output: 'error: no tests to run', status: 4 },
    'one of two passed': { output: passed, status: 0 },
    'an error that names no test': { output: `${passed}\nerror: cargo failed`, status: 101 },
  };
  for (const [why, named] of Object.entries(cases)) {
    const s = confirmShard({ caught: { m1: failLine('a', 'world::tests::sails'), m2: failLine('a', 'world::tests::turns') }, named });
    assert.equal(s.r.status, 0, `${why}: ${s.r.stderr}`);
    assert.deepEqual(s.filters.map((f) => f !== null), [true, false, false], why);
  }
});

test('a scratch directory whose sources are not the checkout’s is not built in', () => {
  const caught = { m1: failLine('a', 'world::tests::sails') };
  const cases = {
    'a mutant left in place': [{ 'new.rs': 'fn f() -> bool { false }\n' }, /cargo-mutants-left\.tmp differs from the checkout in new\.rs$/m],
    'a file the checkout lacks': [{ 'extra.rs': '' }, /differs from the checkout in extra\.rs$/m],
    'no scratch directory': [null, /no scratch directory holds the sources of the checkout/],
  };
  for (const [why, [scratch, message]] of Object.entries(cases)) {
    const s = confirmShard({ caught, scratch });
    assert.equal(s.r.status, 0, `${why}: ${s.r.stderr}`);
    assert.match(s.r.stdout, message, why);
    for (const call of s.calls) assert.match(basename(call.cwd), new RegExp(`^cargo-mutants-${basename(s.dir)}-`), why);
    assert.equal(s.calls.length, 2, why);
    assert.deepEqual(s.left, [], why);
  }
});

test('only a shard that skipped the baseline, and caught something, runs tests of its own', () => {
  const nothing = confirmShard({ report: { missed: 1 } });
  assert.equal(nothing.r.status, 0, nothing.r.stderr);
  assert.deepEqual(nothing.calls, []);
  assert.deepEqual(nothing.left, []);
  const baselined = confirmShard({ caught: { m1: null }, env: { MUTATION_BASELINE: 'run' } });
  assert.equal(baselined.r.status, 0, baselined.r.stderr);
  assert.deepEqual(baselined.calls, []);
  assert.doesNotMatch(baselined.mutants.args, /--leak-dirs/);
  assert.equal(baselined.mutants.tmpdir, baselined.temp);
  const unlisted = confirmShard({ caught: { m1: null }, listed: [] });
  assert.equal(unlisted.r.status, 1, unlisted.r.stdout);
  assert.match(unlisted.r.stderr, /--list named none/);
  assert.equal(unlisted.recorded, false);
});

// The workflow is what makes a skipped baseline safe, so its wiring is pinned here.
test('CI skips the baseline only where mutants-baseline proves the tree, and check-full requires it', () => {
  const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');
  const parts = read('.github/workflows/ci.yml').split(/^ {2}([a-z-]+):\n/m);
  const job = (name) => parts[parts.indexOf(name) + 1];
  const cap = 'CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER: prlimit --as=6442450944 --core=0 --';
  for (const name of ['mutants', 'mutants-baseline', 'full-checks']) assert.ok(job(name).includes(cap), name);
  assert.match(job('mutants'), /^ {10}MUTATION_BASELINE: skip$/m);
  assert.match(job('mutants-baseline'), /run: make mutants-baseline BASE=/);
  assert.match(job('mutants-baseline'), /^ {4}if: \$\{\{ github\.event_name != 'push' \}\}$/m);
  assert.doesNotMatch(job('mutants-baseline'), /^ {4}needs:/m);
  assert.match(job('check-full'), /^ {4}needs: \[mutants-plan, mutants, mutants-baseline, full-checks\]$/m);
  assert.match(job('check-full'), /needs\.mutants-baseline\.result != 'success'/);
  assert.match(job('check-full'), /MUTATION_SHARDS_FROM: /);
  assert.doesNotMatch(job('check-full'), /MUTATION_BASELINE/);
  assert.match(read('Makefile'), /^mutants-baseline:\n\t\$\(HERMETIC\) node scripts\/mutation-gate\.mjs --base \$\(BASE\) --baseline-only$/m);
});
