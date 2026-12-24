// Tests for the release workflow and release-archive.sh: what may start a release, what it may
// write, and what is in an archive. Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const path = (rel) => fileURLToPath(new URL(rel, import.meta.url));
const workflow = readFileSync(path('../.github/workflows/release.yml'), 'utf8');
const ci = readFileSync(path('../.github/workflows/ci.yml'), 'utf8');
const code = workflow.replace(/^\s*#.*$/gm, '');

test('only a pushed version tag starts it', () => {
  const on = /^on:\n((?: .*\n|\n)+)/m.exec(code)[1].trim();
  assert.equal(on, "push:\n    tags:\n      - 'v[0-9]+.[0-9]+.[0-9]+'");
});

test('the release is a draft, and only the job that makes it may write', () => {
  assert.match(code, /gh release create [^\n]*(\\\n[^\n]*)*--draft/);
  assert.match(code, /--verify-tag/);
  assert.equal(code.match(/contents: write/g).length, 1);
  assert.match(code, /^permissions:\n  contents: read$/m);
  const draft = code.split(/^  draft:$/m)[1];
  assert.match(draft, /contents: write/);
});

test('every action is pinned to a commit that ci.yml pins too', () => {
  const uses = [...code.matchAll(/uses: (\S+)/g)].map((m) => m[1]);
  assert.ok(uses.length > 0);
  for (const action of uses) {
    assert.match(action, /@[0-9a-f]{40}$/);
    assert.ok(ci.includes(action), action);
  }
});

test('every build is locked and uses the pinned toolchain', () => {
  const builds = code.match(/cargo build[^\n]*/g);
  assert.ok(builds.length > 0);
  for (const build of builds) assert.match(build, /--locked/);
  assert.match(code, /rustup toolchain install/);
  assert.doesNotMatch(code, /rustup (default|update)|toolchain install \S|cargo \+/);
});

test('an archive holds the binary, the licences and has a checksum that verifies', () => {
  const dir = mkdtempSync(join(tmpdir(), 'release-'));
  try {
    const binary = join(dir, 'built');
    writeFileSync(binary, 'not really a program\n', { mode: 0o755 });
    const out = join(dir, 'dist');
    execFileSync(path('./release-archive.sh'), ['v9.8.7', 'x86_64-unknown-linux-musl', binary, out], {
      cwd: path('..'),
    });
    const name = 'ccworld-v9.8.7-x86_64-unknown-linux-musl';
    assert.deepEqual(readdirSync(out).sort(), [`${name}.tar.gz`, `${name}.tar.gz.sha256`]);
    execFileSync('shasum', ['-a', '256', '-c', `${name}.tar.gz.sha256`], { cwd: out });
    const listed = execFileSync('tar', ['-tzf', join(out, `${name}.tar.gz`)], { encoding: 'utf8' });
    const files = listed.split('\n');
    for (const want of ['ccworld', 'LICENSE', 'README.md']) {
      assert.ok(files.includes(`${name}/${want}`), `${want} missing from ${listed}`);
    }
    // ccworld's one dependency and what it brings: their licences ask to travel with a binary.
    for (const crate of ['signal-hook-', 'signal-hook-registry-', 'libc-']) {
      assert.ok(
        files.some((f) => f.startsWith(`${name}/third-party/${crate}`) && /LICENSE/.test(f)),
        `${crate} licence missing from ${listed}`,
      );
    }
    assert.ok(!files.some((f) => f.includes('third-party/ccworld')), listed);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
