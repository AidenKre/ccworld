// Tests for how a shard of mutation-gate.mjs confirms, on the unmutated tree of its own runner,
// the tests that caught mutants (docs/decisions/0129). Each runs the script in a throwaway git
// repository with a stand-in cargo, so nothing here reads this repository or cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, readdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { logOf, mutantLog, outcome, repo, run } from './mutation-gate-test-support.mjs';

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
  });
  assert.equal(s.r.status, 0, s.r.stderr);
  assert.equal(s.recorded, true);
  assert.deepEqual(s.filters, [
    [only('a', 'world::tests::sails'), only('a::bin/a', 'tests::starts')].join(' | '),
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

test('a mutant whose whole run timed out has no catching test, so the whole suite runs', () => {
  const s = confirmShard({
    caught: { m1: failLine('a', 'world::tests::sails') },
    timedOut: { m2: failLine('a', 'slow::but_innocent', 'SIGTERM') },
  });
  assert.equal(s.r.status, 0, s.r.stderr);
  assert.match(s.r.stdout, /^mutation-gate: the whole run of m2 timed out, so the whole unmutated suite runs$/m);
  assert.deepEqual(s.filters, [null, null]);
  assert.equal(s.recorded, true);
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
