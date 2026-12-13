// Tests for floor-guard.mjs's dependency report: a crate from outside the repository is
// reported for the owner to approve, and the workspace's own crates are not. Each test
// builds a throwaway workspace in a git repository and runs the guard there. The guard asks
// `cargo metadata`; where cargo is missing the same tests expect every changed manifest to be
// reported as unreadable, and a fake cargo tests the comparison on its own.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const GUARD = fileURLToPath(new URL('./floor-guard.mjs', import.meta.url));
const HAVE_CARGO = spawnSync('cargo', ['--version']).status === 0;
const CRATES_IO = 'registry+https://github.com/rust-lang/crates.io-index';

const ROOT = `[workspace]
members = ["crates/app", "crates/base"]
resolver = "2"

[workspace.dependencies]
base = { path = "crates/base" }
`;
const pkg = (name) => `[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2021"\n`;
const APP = pkg('app') + '\n[dependencies]\n';
const WORKSPACE = {
  'repo/Cargo.toml': ROOT,
  'repo/crates/app/Cargo.toml': APP,
  'repo/crates/app/src/lib.rs': '',
  'repo/crates/base/Cargo.toml': pkg('base'),
  'repo/crates/base/src/lib.rs': '',
};

// A temp directory holding `repo/`, a git repository whose base commit has the `repo/` files of
// `files`, then `changes` written over it uncommitted. Files outside `repo/` sit beside it.
const guard = (files, changes, env = process.env, after = () => {}) => {
  const dir = mkdtempSync(join(tmpdir(), 'guard-'));
  const write = (all) => {
    for (const [f, text] of Object.entries(all)) {
      mkdirSync(dirname(join(dir, f)), { recursive: true });
      writeFileSync(join(dir, f), text);
    }
  };
  const repo = join(dir, 'repo');
  mkdirSync(repo);
  const git = (...args) => execFileSync('git', args, { cwd: repo, stdio: 'ignore' });
  git('init', '-q');
  write(files);
  git('add', '.');
  git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'base');
  write(changes);
  after(dir);
  return spawnSync('node', [GUARD, '--base', 'HEAD'], { cwd: repo, encoding: 'utf8', env });
};
const reported = (r) => [...r.stderr.matchAll(/\[dependency-added\] (.*)/g)].map((m) => m[1]).sort();
const unknown = (f) => `${f}: dependencies unknown, cargo metadata failed`;
const expectReported = (r, expected, changed = ['crates/app/Cargo.toml']) =>
  assert.deepEqual(reported(r), HAVE_CARGO ? [...expected].sort() : changed.map(unknown).sort(), r.stderr);
const app = (deps) => ({ 'repo/crates/app/Cargo.toml': APP + deps });

test('a crate from crates.io added to a member is reported', () => {
  const r = guard(WORKSPACE, app('serde = "1"\n'));
  expectReported(r, ['crates/app/Cargo.toml: serde']);
  assert.equal(r.status, 1);
});

test('a crate from crates.io added to the workspace table is reported where a member uses it', () => {
  const r = guard(WORKSPACE, { 'repo/Cargo.toml': ROOT + 'serde = "1"\n', ...app('serde.workspace = true\n') });
  expectReported(r, ['crates/app/Cargo.toml: serde'], ['Cargo.toml', 'crates/app/Cargo.toml']);
});

test("the workspace's own crates are not reported, however they are written", () => {
  const r = guard(WORKSPACE, app('base.workspace = true\n\n[dev-dependencies.base]\npath = "../base"\n'));
  expectReported(r, []);
});

test('a new member crate with a crate from crates.io is reported', () => {
  const r = guard(WORKSPACE, {
    'repo/Cargo.toml': ROOT.replace('"crates/base"]', '"crates/base", "crates/new"]'),
    'repo/crates/new/Cargo.toml': pkg('new') + '\n[dependencies]\nbase.workspace = true\nserde = "1"\n',
    'repo/crates/new/src/lib.rs': '',
  });
  expectReported(r, ['crates/new/Cargo.toml: serde'], ['Cargo.toml', 'crates/new/Cargo.toml']);
});

test('a path outside the repository, a git source and a renamed crate are reported', () => {
  const r = guard(WORKSPACE, {
    ...app('far = { path = "../../../far" }\ng = { git = "https://example.invalid/g" }\nr = { package = "rand", version = "0.8" }\n'),
    'far/Cargo.toml': pkg('far'),
    'far/src/lib.rs': '',
  });
  expectReported(r, ['crates/app/Cargo.toml: far', 'crates/app/Cargo.toml: g', 'crates/app/Cargo.toml: rand (as r)']);
});

test('a path written in a comment does not hide a crate from crates.io', () => {
  const r = guard(WORKSPACE, app('serde = "1" # path = "../base"\n\n[dependencies.rand]\nversion = "1"\n# path = "../base"\n'));
  expectReported(r, ['crates/app/Cargo.toml: rand', 'crates/app/Cargo.toml: serde']);
});

test('a # inside a quoted string is not a comment', () => {
  const r = guard(WORKSPACE, {
    ...app('base = { path = "../base" } # a comment\nfar = { path = \'../../../far#1\' }\n'),
    'far#1/Cargo.toml': pkg('far'),
    'far#1/src/lib.rs': '',
  });
  expectReported(r, ['crates/app/Cargo.toml: far']);
});

test('path text inside another string does not hide a crate from crates.io', () => {
  const r = guard(
    WORKSPACE,
    app(
      'serde = { version = "1", note = \'x path = "../base"\' }\n\n[dependencies.rand]\nversion = "1"\nnote = """\npath = "../base"\n"""\n',
    ),
  );
  expectReported(r, ['crates/app/Cargo.toml: rand', 'crates/app/Cargo.toml: serde']);
});

test('a manifest cargo cannot read is reported, never passed over', () => {
  const r = guard(WORKSPACE, app('gone = { path = "../gone" }\n'));
  assert.deepEqual(reported(r), [unknown('crates/app/Cargo.toml')]);
  assert.equal(r.status, 1);
});

// A stand-in for cargo that prints the `meta.json` kept beside the manifest it is given, with
// @ROOT@ replaced by that directory, and fails when there is none.
const fakeCargo = () => {
  const bin = mkdtempSync(join(tmpdir(), 'fake-cargo-'));
  const script = `#!/bin/sh
while [ $# -gt 0 ]; do [ "$1" = --manifest-path ] && m=$2; shift; done
root=$(dirname "$m")
[ -f "$root/meta.json" ] || exit 101
sed "s|@ROOT@|$root|g" "$root/meta.json"
`;
  writeFileSync(join(bin, 'cargo'), script, { mode: 0o755 });
  return { ...process.env, PATH: `${bin}:${process.env.PATH}` };
};
const dep = (name, more = {}) => ({ name, rename: null, kind: null, target: null, source: null, ...more });
const meta = (appDeps) =>
  JSON.stringify({
    packages: [
      { name: 'app', manifest_path: '@ROOT@/crates/app/Cargo.toml', dependencies: appDeps },
      { name: 'base', manifest_path: '@ROOT@/crates/base/Cargo.toml', dependencies: [] },
    ],
  });

test('every kind of added dependency but an in-repository path is reported', () => {
  const had = [dep('base', { path: '@ROOT@/crates/base' })];
  const r = guard(
    { ...WORKSPACE, 'repo/meta.json': meta(had) },
    {
      ...app('# changed\n'),
      'repo/meta.json': meta([
        ...had,
        dep('base', { kind: 'dev', path: '@ROOT@/crates/base' }),
        dep('serde', { source: CRATES_IO }),
        dep('rand', { rename: 'r', source: CRATES_IO }),
        dep('libc', { kind: 'dev', target: 'cfg(unix)', source: CRATES_IO }),
        dep('g', { source: 'git+https://example.invalid/g' }),
        dep('far', { path: '@ROOT@/../far' }),
      ]),
    },
    fakeCargo(),
  );
  assert.deepEqual(reported(r), [
    'crates/app/Cargo.toml: far',
    'crates/app/Cargo.toml: g',
    'crates/app/Cargo.toml: libc',
    'crates/app/Cargo.toml: rand (as r)',
    'crates/app/Cargo.toml: serde',
  ]);
});

test('a dependency already there is not reported again, and one moved out of the repository is', () => {
  const had = [dep('serde', { source: CRATES_IO }), dep('base', { path: '@ROOT@/crates/base' })];
  const r = guard(
    { ...WORKSPACE, 'repo/meta.json': meta(had) },
    { ...app('# changed\n'), 'repo/meta.json': meta([had[0], dep('base', { path: '@ROOT@/../base' })]) },
    fakeCargo(),
  );
  assert.deepEqual(reported(r), ['crates/app/Cargo.toml: base']);
});

test('a base tree cargo cannot read is reported too', () => {
  const r = guard(WORKSPACE, { ...app('# changed\n'), 'repo/meta.json': meta([]) }, fakeCargo());
  assert.deepEqual(reported(r), [unknown('crates/app/Cargo.toml')]);
});

test('a link inside the repository to a crate outside it is reported', () => {
  const r = guard(
    WORKSPACE,
    { ...app('far = { path = "../link" }\n'), 'far/Cargo.toml': pkg('far'), 'far/src/lib.rs': '' },
    process.env,
    (dir) => symlinkSync(join(dir, 'far'), join(dir, 'repo/crates/link')),
  );
  expectReported(r, ['crates/app/Cargo.toml: far']);
});

test('cargo configuration at any depth is reported, a new file included', () => {
  const r = guard(
    { ...WORKSPACE, 'repo/.cargo/config': '[net]\noffline = true\n' },
    { 'repo/.cargo/config': '[net]\n', 'repo/crates/app/.cargo/config.toml': '[patch.crates-io]\n' },
  );
  const changed = [...r.stderr.matchAll(/\[check-config-changed\] (.*)/g)].map((m) => m[1]).sort();
  assert.deepEqual(changed, ['.cargo/config', 'crates/app/.cargo/config.toml']);
  assert.equal(r.status, 1);
});

const LOCK_HEAD = 'version = 4\n\n[[package]]\nname = "app"\nversion = "0.1.0"\n\n[[package]]\nname = "base"\nversion = "0.1.0"\n';
const lockPkg = (name, version, source) =>
  `\n[[package]]\nname = "${name}"\nversion = "${version}"\n${source ? `source = "${source}"\nchecksum = "00"\n` : ''}`;

test('a package added to Cargo.lock that is not a member is reported, wherever it comes from', () => {
  const had = LOCK_HEAD + lockPkg('libc', '0.2.0', CRATES_IO);
  const r = guard(
    { ...WORKSPACE, 'repo/Cargo.lock': had },
    {
      'repo/Cargo.lock':
        had + lockPkg('serde', '1.0.0', CRATES_IO) + lockPkg('libc', '0.2.1', CRATES_IO) + lockPkg('patched', '1.0.0'),
    },
  );
  expectReported(
    r,
    ['Cargo.lock: libc 0.2.1 from ' + CRATES_IO, 'Cargo.lock: patched 1.0.0 (path)', 'Cargo.lock: serde 1.0.0 from ' + CRATES_IO],
    ['Cargo.lock'],
  );
});

test('a Cargo.lock that is deleted or unreadable is reported', () => {
  const gone = guard({ ...WORKSPACE, 'repo/Cargo.lock': LOCK_HEAD }, {}, process.env, (dir) => rmSync(join(dir, 'repo/Cargo.lock')));
  assert.deepEqual(reported(gone), ['Cargo.lock: deleted']);
  const bad = guard({ ...WORKSPACE, 'repo/Cargo.lock': LOCK_HEAD }, { 'repo/Cargo.lock': '[[package]]\nname = \n' });
  assert.deepEqual(reported(bad), ['Cargo.lock: unreadable']);
});

test("an edit to the check scripts' own tests is reported to the owner", () => {
  const r = guard({ 'repo/scripts/gate.test.mjs': "test('a', () => {});\n" }, { 'repo/scripts/gate.test.mjs': '\n' });
  assert.match(r.stderr, /\[check-config-changed\] scripts\/gate\.test\.mjs/);
  assert.equal(r.status, 1);
});

test('an edit to a script that is a step of the CI workflow is reported to the owner', () => {
  const names = [...['bar-report', 'gitleaks', 'macos-paths', 'plan'].map((part) => `scripts/ci-${part}.sh`), 'scripts/warm-target.mjs'];
  const files = (text) => Object.fromEntries(names.map((name) => [`repo/${name}`, text]));
  const r = guard(files('set -e\n'), files('\n'));
  const changed = [...r.stderr.matchAll(/\[check-config-changed\] (.*)/g)].map((m) => m[1]);
  assert.deepEqual(changed.sort(), names);
  assert.equal(r.status, 1);
});

test('an edit to any module of the mutation gate, or to what its tests share, is reported', () => {
  const names = ['', '-common', '-log', '-order', '-unmutated', '-test-support'].map((part) => `scripts/mutation-gate${part}.mjs`);
  const files = (text) => Object.fromEntries(names.map((name) => [`repo/${name}`, text]));
  const r = guard(files('const a = 1;\n'), files('\n'));
  const changed = [...r.stderr.matchAll(/\[check-config-changed\] (.*)/g)].map((m) => m[1]);
  assert.deepEqual(changed.sort(), names.sort());
  assert.equal(r.status, 1);
});
