// Tests for --baseline-only (docs/decisions/0129): the copy of the tree mutation-gate.mjs proves
// unmutated, and the commands it proves it with. Each runs the script in a throwaway git repository
// with a stand-in cargo, so nothing here reads this repository or cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync, execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import { changedRepo, GATE, logOf, PER_TEST_LIMIT, provingCargo, repo } from './mutation-gate-test-support.mjs';

const prove = (dir, bin, env = {}) =>
  spawnSync('node', [GATE, '--baseline-only', '--base', 'HEAD'], {
    cwd: dir,
    encoding: 'utf8',
    env: { PATH: `${bin}:${process.env.PATH}`, ...env },
  });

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
