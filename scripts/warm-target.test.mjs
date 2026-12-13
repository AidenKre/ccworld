// Tests for warm-target.mjs: what the name of a saved build holds, and what is done to a restored
// one before cargo sees it. Each runs the script in a throwaway directory.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./warm-target.mjs', import.meta.url));
const RUNNER = { RUNNER_OS: 'Linux', RUNNER_ARCH: 'X64', ImageOS: 'ubuntu26', CARGO_INCREMENTAL: '1' };

const put = (dir, path, text = 'x') => {
  mkdirSync(dirname(join(dir, path)), { recursive: true });
  writeFileSync(join(dir, path), text);
};
const run = (dir, args, env) => spawnSync('node', [SCRIPT, ...args], { cwd: dir, encoding: 'utf8', env: { PATH: process.env.PATH, ...env } });

const pinned = () => {
  const dir = mkdtempSync(join(tmpdir(), 'warm-'));
  put(dir, 'rust-toolchain.toml', 'channel = "1"\n');
  put(dir, 'Cargo.lock', 'version = 4\n');
  return dir;
};
const prefix = (dir, flavour = 'mutants', env = RUNNER) => {
  const r = run(dir, ['name', flavour], env);
  assert.equal(r.status, 0, r.stderr);
  return /^prefix=(target-\S+-)\n$/.exec(r.stdout)[1];
};

test('a name holds the runner and the kind of build, and no kind begins another', () => {
  const dir = pinned();
  assert.match(prefix(dir), /^target-Linux-X64-ubuntu26-mutants-[0-9a-f]{16}-[0-9a-f]{16}-$/);
  assert.match(prefix(dir, 'test', { ...RUNNER, RUNNER_OS: 'macOS', RUNNER_ARCH: 'ARM64', ImageOS: 'macos15' }), /^target-macOS-ARM64-macos15-test-/);
  assert.ok(!prefix(dir, 'test').startsWith(prefix(dir)) && !prefix(dir).startsWith(prefix(dir, 'test')));
});

test('a name holds the runner image, and says so where the runner names none', () => {
  const dir = pinned();
  assert.notEqual(prefix(dir, 'mutants', { ...RUNNER, ImageOS: 'ubuntu24' }), prefix(dir));
  for (const ImageOS of [undefined, '']) {
    const env = { ...RUNNER, ImageOS };
    if (ImageOS === undefined) delete env.ImageOS;
    const r = run(dir, ['name', 'mutants'], env);
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /^prefix=target-Linux-X64-noimage-mutants-/);
    assert.match(r.stderr, /ImageOS is not set/);
  }
  assert.equal(run(dir, ['name', 'mutants'], RUNNER).stderr, '');
});

test('a name changes with the toolchain, the lock file and the build variables, and nothing else', () => {
  const dir = pinned();
  const first = prefix(dir);
  put(dir, 'unrelated', 'y');
  // The memory cap is a runner of test binaries, which only the jobs that run them set.
  const irrelevant = { CARGO_TERM_COLOR: 'always', CARGO_TARGET_DIR: 'x', CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUNNER: 'prlimit --', MUTATION_SHARD: '0/2' };
  assert.equal(prefix(dir, 'mutants', { ...RUNNER, ...irrelevant }), first);
  for (const [variable, value] of Object.entries({ CARGO_INCREMENTAL: '0', CARGO_PROFILE_DEV_OPT_LEVEL: '1', CARGO_BUILD_JOBS: '2', CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER: 'lld-cc', RUSTFLAGS: '-g' })) {
    assert.notEqual(prefix(dir, 'mutants', { ...RUNNER, [variable]: value }), first, variable);
  }
  put(dir, 'Cargo.lock', 'version = 5\n');
  const second = prefix(dir);
  assert.notEqual(second, first);
  put(dir, 'rust-toolchain.toml', 'channel = "2"\n');
  assert.notEqual(prefix(dir), second);
});

test('a name is refused for an unknown kind, away from a runner or without the pinned files', () => {
  const dir = pinned();
  for (const [args, env] of [
    [['name', 'mutant'], RUNNER],
    [['name'], RUNNER],
    [['name', 'mutants'], { RUNNER_OS: 'Linux' }],
    [['name', 'mutants'], { RUNNER_ARCH: 'X64' }],
    [['rename', 'mutants'], RUNNER],
  ]) {
    const r = run(dir, args, env);
    assert.equal(r.status, 2, args.join(' '));
    assert.equal(r.stdout, '');
  }
  assert.equal(run(mkdtempSync(join(tmpdir(), 'warm-bare-')), ['name', 'mutants'], RUNNER).status, 2);
});

const LONG_AGO = new Date('2020-01-01T00:00:00Z');
const SAVED = new Date('2030-01-01T00:00:00Z');

// A checkout with a restored target/: sources older than the outputs built from them, as they are
// when the build was saved after the checkout was made.
const restored = () => {
  const dir = mkdtempSync(join(tmpdir(), 'warm-'));
  execFileSync('git', ['init', '-q'], { cwd: dir });
  for (const file of ['.gitignore', 'crates/a/src/lib.rs', 'with space.rs']) {
    put(dir, file, file === '.gitignore' ? '/target/\n' : 'x');
    utimesSync(join(dir, file), LONG_AGO, LONG_AGO);
  }
  execFileSync('git', ['add', '.'], { cwd: dir });
  put(dir, 'untracked.rs');
  utimesSync(join(dir, 'untracked.rs'), LONG_AGO, LONG_AGO);
  for (const file of ['ci/deps/liba.rlib', 'ci/incremental/a-1/cache', 'tmp/x', 'test-home/x', 'nextest/x', 'mutants.out/outcomes.json', 'mutants.out.old/x', 'mutants-shards/shard-0.json']) {
    put(dir, `target/${file}`);
    utimesSync(join(dir, 'target', file), SAVED, SAVED);
  }
  return dir;
};
const mtime = (dir, file) => statSync(join(dir, file)).mtimeMs;

test('a restored build has every source dated now, never earlier, and keeps its outputs', () => {
  const dir = restored();
  // A second's room for file systems that round times down.
  const before = Date.now() - 1000;
  const r = run(dir, ['settle'], { RESTORED: 'target-Linux-X64-mutants-abc' });
  assert.equal(r.status, 0, r.stderr);
  for (const source of ['.gitignore', 'crates/a/src/lib.rs', 'with space.rs']) assert.ok(mtime(dir, source) >= before, source);
  assert.equal(mtime(dir, 'untracked.rs'), LONG_AGO.getTime());
  for (const output of ['target/ci/deps/liba.rlib', 'target/ci/incremental/a-1/cache']) assert.equal(mtime(dir, output), SAVED.getTime(), output);
  for (const gone of ['tmp', 'test-home', 'nextest', 'mutants.out', 'mutants.out.old', 'mutants-shards']) assert.ok(!existsSync(join(dir, 'target', gone)), gone);
});

test('with nothing restored, whatever is in target/ is removed and no source is dated', () => {
  for (const env of [{}, { RESTORED: '' }]) {
    const dir = restored();
    const r = run(dir, ['settle'], env);
    assert.equal(r.status, 0, r.stderr);
    assert.ok(!existsSync(join(dir, 'target')));
    assert.equal(mtime(dir, 'crates/a/src/lib.rs'), LONG_AGO.getTime());
  }
  assert.equal(run(mkdtempSync(join(tmpdir(), 'warm-bare-')), ['settle'], {}).status, 0);
});

test('a source that cannot be dated fails the step', () => {
  const dir = restored();
  execFileSync('rm', [join(dir, 'crates/a/src/lib.rs')]);
  const r = run(dir, ['settle'], { RESTORED: 'k' });
  assert.equal(r.status, 2, r.stdout);
  assert.match(r.stderr, /lib\.rs/);
});
