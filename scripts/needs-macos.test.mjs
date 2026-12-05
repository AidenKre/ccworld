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

test('a rename from a non-Rust path to a .rs path needs the job', () => {
  // git diff --no-renames lists both the old and the new path of a rename.
  assert.equal(needsMacos(['docs/old.md', 'notes/new.rs']), true);
});

test('a rename from a .rs path to a non-Rust path needs the job', () => {
  assert.equal(needsMacos(['notes/old.rs', 'docs/new.md']), true);
});

test('a non-ASCII path under crates/ needs the job', () => {
  assert.equal(touchesTests('crates/ccworld/src/caf\u00e9.md'), true);
});

test('the command reads NUL-separated paths from stdin and exits 0 or 10', () => {
  const run = (input) => spawnSync('node', [SCRIPT], { input, encoding: 'utf8' }).status;
  assert.equal(run('README.md\0Makefile\0'), 0);
  assert.equal(run('README.md\0docs/a.md\0'), 10);
  assert.equal(run(''), 0);
});

test('the command reads both sides of a rename and non-ASCII names whole', () => {
  const run = (input) => spawnSync('node', [SCRIPT], { input, encoding: 'utf8' }).status;
  assert.equal(run('docs/old.md\0notes/new.rs\0'), 0);
  assert.equal(run('notes/old.rs\0docs/new.md\0'), 0);
  assert.equal(run('README.md\0crates/ccworld/src/caf\u00e9.md\0'), 0);
});
