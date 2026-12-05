// Tests for needs-macos.mjs: which changed paths call for the macOS test job.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { needsMacos, touchesTests } from './needs-macos.mjs';

const SCRIPT = fileURLToPath(new URL('./needs-macos.mjs', import.meta.url));

test('code, build and workflow paths need the job', () => {
  for (const p of [
    'crates/ccworld/src/lib.rs',
    'crates/term/tests/fixtures/a.txt',
    'tools/x.rs',
    'Cargo.toml',
    'Cargo.lock',
    'Makefile',
    'rust-toolchain.toml',
    'clippy.toml',
    'deny.toml',
    'scripts/e2e-pty.py',
    '.github/workflows/ci.yml',
  ]) {
    assert.equal(touchesTests(p), true, p);
  }
});

test('documents and notes do not need the job', () => {
  for (const p of ['README.md', 'CONSTRAINTS.md', 'docs/decisions/0001.md', 'LICENSE', 'AGENTS.md']) {
    assert.equal(touchesTests(p), false, p);
  }
});

test('one needed path among documents is enough, and an empty list is needed', () => {
  assert.equal(needsMacos(['README.md', 'crates/term/src/diff.rs']), true);
  assert.equal(needsMacos(['README.md', 'docs/a.md']), false);
  assert.equal(needsMacos([]), true);
});

test('the command reads paths from stdin and exits 0 or 10', () => {
  const run = (input) => spawnSync('node', [SCRIPT], { input, encoding: 'utf8' }).status;
  assert.equal(run('README.md\nMakefile\n'), 0);
  assert.equal(run('README.md\ndocs/a.md\n'), 10);
  assert.equal(run(''), 0);
});
