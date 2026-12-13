// Tests for mutation-gate.mjs --build-only, the build a push to main saves for the mutation shards
// of pull requests (docs/decisions/0137): what it builds and as what. Each runs the script in a
// throwaway git repository with a stand-in cargo, so nothing here reads this repository or cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync, realpathSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { changedRepo, expandAliases, GATE, logOf, provingCargo, repo } from './mutation-gate-test-support.mjs';

const gate = (dir, bin, args, env = {}) =>
  spawnSync('node', [GATE, ...args], { cwd: dir, encoding: 'utf8', env: { PATH: `${bin}:${process.env.PATH}`, ...env } });

test('every package is built as a mutant of it is, and nothing is tested or compared', () => {
  const dir = realpathSync(repo());
  const bin = provingCargo();
  // No --min, no origin, no change: a push to main has none to give.
  const r = gate(dir, bin, ['--build-only'], { CARGO_PROFILE_CI_OPT_LEVEL: '0', CARGO_INCREMENTAL: '0' });
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(logOf(bin, 'calls.log'), [
    'nextest run --no-run --cargo-profile=ci --verbose --package=a --all-features',
    'nextest run --no-run --cargo-profile=ci --verbose --package=b --all-features',
  ]);
  const env = logOf(bin, 'env.log');
  assert.ok(env.includes('CARGO_INCREMENTAL=1'));
  assert.ok(env.includes(`GIT_CEILING_DIRECTORIES=${dir}`));
  assert.ok(!env.some((line) => line.startsWith('CARGO_PROFILE_')));
});

test('the builds are the ones the unmutated proof starts', () => {
  const builds = (args) => {
    const bin = provingCargo();
    const r = gate(changedRepo(), bin, args);
    assert.equal(r.status, 0, r.stderr);
    return logOf(bin, 'calls.log').filter((call) => call.includes('--no-run'));
  };
  assert.deepEqual(builds(['--build-only']), builds(['--baseline-only', '--base', 'HEAD']));
});

test('a tree that may hold a doctest is built for cargo test, as its mutants are', () => {
  const dir = repo();
  writeFileSync(join(dir, 'doc.rs'), '/// ```\n/// ```\nfn f() {}\n');
  const bin = provingCargo({ metadata: { packages: [{ name: 'a' }] } });
  const r = gate(dir, bin, ['--build-only']);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(logOf(bin, 'calls.log'), ['test --no-run --profile=ci --verbose --package=a --all-features']);
});

test('a build that fails fails the run, and a workspace that cannot be listed stops it', () => {
  const failing = provingCargo({ then: 'exit 101' });
  const r = gate(repo(), failing, ['--build-only']);
  assert.equal(r.status, 1, r.stderr);
  assert.match(r.stderr, /the build of a failed/);
  assert.equal(logOf(failing, 'calls.log').length, 1);

  const unlisted = provingCargo({ metadata: { nothing: true } });
  const u = gate(repo(), unlisted, ['--build-only']);
  assert.equal(u.status, 2, u.stderr);
  assert.deepEqual(logOf(unlisted, 'calls.log'), []);
});

// A build that is saved under one name and looked for under another is never used, and nothing
// else would fail, so the workflow's wiring is pinned here.
test('CI saves on main what the mutation jobs look for, and only a pull request restores', () => {
  const text = readFileSync(new URL('../.github/workflows/ci.yml', import.meta.url), 'utf8');
  const parts = text.split(/^ {2}([a-z-]+):\n/m);
  const job = (name) => parts[parts.indexOf(name) + 1];
  for (const name of ['mutants', 'mutants-baseline', 'warm-mutants']) {
    assert.match(job(name), /^ {4}env:\n {6}CARGO_INCREMENTAL: "1"$/m, name);
    // rust-cache turns incremental builds off and cleans target/ when its job ends.
    assert.doesNotMatch(job(name), /rust-cache/, name);
  }
  assert.match(job('mutants'), /- &name-build\n {8}name: .*\n {8}id: cache\n {8}run: node scripts\/warm-target\.mjs name mutants >> /);
  assert.match(job('warm-mutants'), /- \*name-build$/m);
  assert.match(job('mutants'), /- &restore-build\n.*\n {8}id: restore\n {8}if: \$\{\{ github\.event_name == 'pull_request' \}\}$/m);
  assert.match(job('mutants'), /- &settle-build\n(.*\n){4} {8}run: node scripts\/warm-target\.mjs settle$/m);
  for (const step of ['name', 'restore', 'settle']) assert.match(job('mutants-baseline'), new RegExp(`- \\*${step}-build$`, 'm'), step);
  assert.match(job('warm-mutants'), /^ {4}if: \$\{\{ github\.event_name == 'push' && github\.ref == 'refs\/heads\/main' \}\}$/m);
  assert.match(job('warm-mutants'), /run: make warm-mutants$/m);
  // The mutation jobs save their cargo-mutants (docs/decisions/0130) and never a build.
  const saved = (body) => [...body.matchAll(/uses: actions\/cache\/save@.*\n(?: {8}.*\n)*? {10}path: (.+)$/gm)].map((m) => m[1]);
  const written = expandAliases(text);
  const run = written.split(/^ {2}([a-z-]+):\n/m);
  const steps = (name) => run[run.indexOf(name) + 1];
  assert.equal(saved(written).length, written.match(/uses: actions\/cache\/save@/g).length);
  assert.deepEqual(saved(written).filter((path) => path === 'target'), ['target', 'target']);
  assert.deepEqual(saved(steps('warm-mutants')), ['target']);
  for (const name of ['mutants', 'mutants-baseline']) assert.deepEqual(saved(steps(name)), ['~/.cargo-mutants'], name);
});

// A saved build is found only by a job of the same architecture and image, and reused only if it
// was linked as that job links.
test('the build is saved where pull requests look for it, and linked as they link it', () => {
  const text = readFileSync(new URL('../.github/workflows/ci.yml', import.meta.url), 'utf8');
  const parts = text.split(/^ {2}([a-z-]+):\n/m);
  const job = (name) => parts[parts.indexOf(name) + 1];
  const runsOn = (name) => job(name).match(/^ {4}runs-on: (.+)$/m)[1];
  const label = runsOn('mutants').match(/github\.event_name == 'pull_request' && '([^']+)'/)[1];
  assert.equal(runsOn('mutants-baseline'), runsOn('mutants'));
  assert.equal(runsOn('warm-mutants'), label);
  assert.match(job('mutants'), /- &link-lld\n {8}name: .*\n {8}if: \$\{\{ runner\.arch == 'ARM64' \}\}\n {8}run: scripts\/ci-lld\.sh$/m);
  // The name holds the linker's variable, so the linker is set before the build is named.
  for (const [name, link, naming] of [
    ['mutants', '&link-lld', '&name-build'],
    ['mutants-baseline', '*link-lld', '*name-build'],
    ['warm-mutants', '*link-lld', '*name-build'],
  ]) {
    const at = job(name).indexOf(link);
    assert.ok(at >= 0 && at < job(name).indexOf(naming), name);
  }
});
