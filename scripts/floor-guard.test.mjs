// Tests for floor-guard.mjs's dependency report: a crate from outside the repository is
// reported for the owner to approve, and the workspace's own crates are not. Each test
// builds a throwaway git repository and runs the guard there. Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const GUARD = fileURLToPath(new URL('./floor-guard.mjs', import.meta.url));

const ROOT = `[workspace]
members = ["crates/app", "crates/lib"]

[workspace.dependencies]
`;
const MEMBER = `[package]
name = "app"

[dependencies]
`;

// A repository whose base commit holds `files`, then `changes` written over it uncommitted.
const guard = (files, changes) => {
  const dir = mkdtempSync(join(tmpdir(), 'guard-'));
  const write = (all) => {
    for (const [f, text] of Object.entries(all)) {
      mkdirSync(dirname(join(dir, f)), { recursive: true });
      writeFileSync(join(dir, f), text);
    }
  };
  const git = (...args) => execFileSync('git', args, { cwd: dir, stdio: 'ignore' });
  git('init', '-q');
  write(files);
  git('add', '.');
  git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'base');
  write(changes);
  return spawnSync('node', [GUARD, '--base', 'HEAD'], { cwd: dir, encoding: 'utf8' });
};
const reported = (r) => [...r.stderr.matchAll(/\[dependency-added\] (.*)/g)].map((m) => m[1]);

test('a crate from crates.io added to a member is reported', () => {
  const r = guard({ 'Cargo.toml': ROOT, 'crates/app/Cargo.toml': MEMBER }, { 'crates/app/Cargo.toml': MEMBER + 'serde = "1"\n' });
  assert.deepEqual(reported(r), ['crates/app/Cargo.toml: serde']);
  assert.equal(r.status, 1);
});

test('a crate from crates.io added to the workspace table and inherited is reported twice', () => {
  const r = guard(
    { 'Cargo.toml': ROOT, 'crates/app/Cargo.toml': MEMBER },
    { 'Cargo.toml': ROOT + 'serde = { version = "1" }\n', 'crates/app/Cargo.toml': MEMBER + 'serde.workspace = true\n' },
  );
  assert.deepEqual(reported(r).sort(), ['Cargo.toml: serde', 'crates/app/Cargo.toml: serde']);
});

test("the workspace's own crates are not reported, however they are written", () => {
  const r = guard(
    { 'Cargo.toml': ROOT, 'crates/app/Cargo.toml': MEMBER, 'crates/lib/Cargo.toml': MEMBER },
    {
      'Cargo.toml': ROOT + 'lib = { path = "crates/lib", version = "0.0.0" }\n',
      'crates/app/Cargo.toml': MEMBER + 'lib.workspace = true\nsib = { path = "../sib" }\n\n[dependencies.other]\npath = "../other"\n',
      'crates/lib/Cargo.toml': MEMBER + 'lib = { workspace = true }\n',
    },
  );
  assert.deepEqual(reported(r), []);
});

test('a path outside the repository is still reported', () => {
  const r = guard(
    { 'Cargo.toml': ROOT, 'crates/app/Cargo.toml': MEMBER },
    { 'crates/app/Cargo.toml': MEMBER + 'far = { path = "../../../far" }\nabs = { path = "/opt/abs" }\n' },
  );
  assert.deepEqual(reported(r).sort(), ['crates/app/Cargo.toml: abs', 'crates/app/Cargo.toml: far']);
});

test('a path written in a comment does not hide a crate from crates.io', () => {
  const r = guard(
    { 'Cargo.toml': ROOT, 'crates/app/Cargo.toml': MEMBER },
    {
      'crates/app/Cargo.toml':
        MEMBER + 'serde = "1" # path = "crates/lib"\n\n[dependencies.rand]\nversion = "1"\n# path = "../lib"\n',
    },
  );
  assert.deepEqual(reported(r).sort(), ['crates/app/Cargo.toml: rand', 'crates/app/Cargo.toml: serde']);
});

test('a # inside a quoted string is not a comment', () => {
  const r = guard(
    { 'Cargo.toml': ROOT, 'crates/app/Cargo.toml': MEMBER },
    {
      'crates/app/Cargo.toml':
        MEMBER + "lib = { path = \"../lib#1\" } # a comment\nlib2 = { path = '../lib#2' }\nfar = { path = '../../../x#y' }\n",
    },
  );
  assert.deepEqual(reported(r), ['crates/app/Cargo.toml: far']);
});

test("an edit to the check scripts' own tests is reported to the owner", () => {
  const r = guard({ 'scripts/gate.test.mjs': "test('a', () => {});\n" }, { 'scripts/gate.test.mjs': '\n' });
  assert.match(r.stderr, /\[check-config-changed\] scripts\/gate\.test\.mjs/);
  assert.equal(r.status, 1);
});

test('a dependency table of its own from crates.io is reported', () => {
  const r = guard(
    { 'Cargo.toml': ROOT, 'crates/app/Cargo.toml': MEMBER },
    { 'crates/app/Cargo.toml': MEMBER + '\n[dependencies.serde]\nversion = "1"\n' },
  );
  assert.deepEqual(reported(r), ['crates/app/Cargo.toml: serde']);
});
