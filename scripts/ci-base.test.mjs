// Tests for ci-base.sh, the commit every CI job compares against. Each test builds a throwaway
// git repository shaped like a CI checkout and runs the script there, so nothing here reads
// this repository or the network. Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const BASE_SH = fileURLToPath(new URL('./ci-base.sh', import.meta.url));

const repo = () => {
  const dir = mkdtempSync(join(tmpdir(), 'ci-base-'));
  const git = (...args) =>
    execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd: dir, encoding: 'utf8' }).trim();
  const commit = (file, message) => {
    writeFileSync(join(dir, file), message + '\n');
    git('add', file);
    git('commit', '-q', '-m', message);
    return git('rev-parse', 'HEAD');
  };
  git('init', '-q', '-b', 'main');
  return { dir, git, commit };
};

const base = (dir, env) =>
  execFileSync('sh', [BASE_SH], { cwd: dir, encoding: 'utf8', env: { PATH: process.env.PATH, ...env } }).trim();

// A pull request stacked on another: `child` holds commits p1 and p2, and its parent pull request
// holds p1. The run checks out GitHub's merge commit of p2 into the target commit `a`.
const stacked = () => {
  const r = repo();
  const a = r.commit('a.txt', 'a');
  r.git('checkout', '-q', '-b', 'child');
  const p1 = r.commit('p1.txt', 'p1');
  const p2 = r.commit('p2.txt', 'p2');
  r.git('checkout', '-q', '--detach', a);
  r.git('merge', '-q', '--no-ff', '-m', `Merge ${p2} into ${a}`, p2);
  const merge = r.git('rev-parse', 'HEAD');
  r.git('update-ref', 'refs/remotes/origin/main', a);
  return { ...r, a, p1, p2, merge };
};

const changed = (r, ref) => {
  const mb = r.git('merge-base', ref, 'HEAD');
  return r.git('diff', '--name-only', mb).split('\n').filter(Boolean);
};

test('a pull request run compares with the target commit it was merged with, however far the branch moves', () => {
  const r = stacked();
  const env = { BASE_REF: 'main', PR_HEAD: r.p2 };
  const first = base(r.dir, env);
  assert.deepEqual(changed(r, first), ['p1.txt', 'p2.txt']);

  // The parent pull request merges while the run is under way, and a later job fetches it.
  r.git('checkout', '-q', '--detach', r.a);
  r.git('merge', '-q', '--no-ff', '-m', 'Merge parent', r.p1);
  r.git('update-ref', 'refs/remotes/origin/main', r.git('rev-parse', 'HEAD'));
  r.git('checkout', '-q', '--detach', r.merge);

  const second = base(r.dir, env);
  assert.deepEqual(changed(r, second), ['p1.txt', 'p2.txt']);
  assert.equal(second, first);
  assert.equal(second, r.a);
});

test('a pull request run whose HEAD is not the merge commit of its head falls back to the target branch', () => {
  const r = stacked();
  assert.equal(base(r.dir, { BASE_REF: 'main', PR_HEAD: r.p1 }), 'origin/main');
  assert.equal(base(r.dir, { BASE_REF: 'main' }), 'origin/main');
  r.git('checkout', '-q', '--detach', r.p2);
  assert.equal(base(r.dir, { BASE_REF: 'main', PR_HEAD: r.p2 }), 'origin/main');
});

test('a push compares with the commit before it, and a run with neither with origin/main', () => {
  const r = stacked();
  assert.equal(base(r.dir, { BEFORE: r.p1 }), r.p1);
  assert.equal(base(r.dir, { BEFORE: '0000000000000000000000000000000000000000' }), 'origin/main');
  assert.equal(base(r.dir, {}), 'origin/main');
  assert.equal(base(r.dir, { PR_HEAD: r.p2 }), 'origin/main');
});
