// Tests for the names mutation-gate.mjs gives the tests that caught mutants, read from stand-in
// logs of cargo-mutants. Each runs the script in a throwaway git repository, so nothing here reads
// this repository or cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fakeCargo, mutantLog, outcome, repo, run } from './mutation-gate-test-support.mjs';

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
