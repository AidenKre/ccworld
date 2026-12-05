// Tests for test-changed.mjs: which `cargo test` runs a change gets. Each test builds a
// throwaway git repository with hand-written crates and puts a fake `cargo` first on the PATH
// that records its arguments and lists the test names it is given, so nothing here reads this
// repository or builds anything. Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync, execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./test-changed.mjs', import.meta.url));
const INTEGRATION = 'test --all-features --locked --workspace --test *';

// Records one line per call; answers `--list` with $LIST; exits $FAIL_ON_CALL's status on that call.
const FAKE_CARGO = `#!/bin/sh
echo "$*" >> "$LOG"
n=$(wc -l < "$LOG" | tr -d ' ')
case "$*" in *--list*) printf '%b' "$LIST" ;; esac
if [ "$n" = "\${FAIL_ON_CALL:-0}" ]; then exit 101; fi
exit 0
`;

const write = (dir, file, text) => {
  mkdirSync(dirname(join(dir, file)), { recursive: true });
  writeFileSync(join(dir, file), text);
};

// Two crates, alpha (with a diff module) and beta, committed as the base; beta's manifest may
// carry extra lines such as a dependency on alpha.
const repo = ({ betaDeps = '' } = {}) => {
  const dir = mkdtempSync(join(tmpdir(), 'changed-'));
  const git = (...args) => execFileSync('git', args, { cwd: dir, stdio: 'ignore' });
  write(dir, 'crates/alpha/Cargo.toml', '[package]\nname = "ccw-alpha"\n');
  write(dir, 'crates/beta/Cargo.toml', `[package]\nname = "ccw-beta"\n${betaDeps}`);
  for (const f of ['alpha/src/lib.rs', 'alpha/src/diff/mod.rs', 'alpha/src/diff/rows.rs', 'alpha/src/table.rs', 'beta/src/lib.rs']) {
    write(dir, `crates/${f}`, '// base\n');
  }
  write(dir, 'Makefile', 'all:\n');
  git('init', '-q');
  git('add', '.');
  git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'base');
  git('branch', 'base');
  const bin = join(dir, '.fake-bin');
  write(dir, '.fake-bin/cargo', FAKE_CARGO);
  chmodSync(join(bin, 'cargo'), 0o755);
  write(dir, '.git/info/exclude', '.fake-bin\ncalls.log\n');
  return dir;
};

const run = (dir, { list = [], failOnCall } = {}) => {
  const r = spawnSync('node', [SCRIPT, '--base', 'base'], {
    cwd: dir,
    encoding: 'utf8',
    env: {
      PATH: `${join(dir, '.fake-bin')}:${process.env.PATH}`,
      LOG: join(dir, 'calls.log'),
      LIST: list.map((name) => `${name}: test\\n`).join(''),
      ...(failOnCall ? { FAIL_ON_CALL: String(failOnCall) } : {}),
    },
  });
  const log = join(dir, 'calls.log');
  const calls = existsSync(log) ? readFileSync(log, 'utf8').split('\n').filter(Boolean) : [];
  return { status: r.status, calls, out: r.stdout + r.stderr };
};

const listCall = (pkg) => `test --all-features --locked -p ${pkg} --lib --bins -- --list --format terse`;
const unitCall = (pkg, ...filters) =>
  `test --all-features --locked -p ${pkg} --lib --bins${filters.length > 0 ? ` -- ${filters.join(' ')}` : ''}`;

test('a changed module runs its own unit tests, then every integration test', () => {
  const dir = repo();
  write(dir, 'crates/alpha/src/diff/rows.rs', '// changed\n');
  const r = run(dir, { list: ['diff::rows::tests::keeps_order', 'table::tests::sorts'] });
  assert.equal(r.status, 0, r.out);
  assert.deepEqual(r.calls, [listCall('ccw-alpha'), unitCall('ccw-alpha', 'diff::rows::'), INTEGRATION]);
});

test('a module without tests of its own runs its parent module tests', () => {
  const dir = repo();
  write(dir, 'crates/alpha/src/diff/colors.rs', '// new and untracked\n');
  const r = run(dir, { list: ['diff::rows::tests::keeps_order', 'table::tests::sorts'] });
  assert.equal(r.status, 0, r.out);
  assert.deepEqual(r.calls, [listCall('ccw-alpha'), unitCall('ccw-alpha', 'diff::'), INTEGRATION]);
});

test('a mod.rs file stands for its directory module', () => {
  const dir = repo();
  write(dir, 'crates/alpha/src/diff/mod.rs', '// changed\n');
  const r = run(dir, { list: ['diff::rows::tests::keeps_order'] });
  assert.deepEqual(r.calls, [listCall('ccw-alpha'), unitCall('ccw-alpha', 'diff::'), INTEGRATION]);
});

test('a module with no test anywhere above it runs the whole crate', () => {
  const dir = repo();
  write(dir, 'crates/alpha/src/table.rs', '// changed\n');
  const r = run(dir, { list: ['diff::rows::tests::keeps_order'] });
  assert.deepEqual(r.calls, [listCall('ccw-alpha'), unitCall('ccw-alpha'), INTEGRATION]);
});

test('a crate root runs the whole crate without listing its tests', () => {
  const dir = repo();
  write(dir, 'crates/beta/src/lib.rs', '// changed\n');
  const r = run(dir);
  assert.deepEqual(r.calls, [unitCall('ccw-beta'), INTEGRATION]);
});

test('committed changes since the base count, and each changed crate gets its own run', () => {
  const dir = repo();
  write(dir, 'crates/alpha/src/table.rs', '// changed\n');
  write(dir, 'crates/alpha/src/diff/rows.rs', '// changed\n');
  write(dir, 'crates/beta/src/lib.rs', '// changed\n');
  execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-qam', 'change'], { cwd: dir });
  const r = run(dir, { list: ['diff::rows::tests::keeps_order', 'table::tests::sorts'] });
  assert.equal(r.status, 0, r.out);
  assert.deepEqual(r.calls, [
    listCall('ccw-alpha'),
    unitCall('ccw-alpha', 'diff::rows::', 'table::'),
    unitCall('ccw-beta'),
    INTEGRATION,
  ]);
});

test('a change outside any crate source runs only the integration tests', () => {
  const dir = repo();
  write(dir, 'Makefile', 'all: changed\n');
  write(dir, 'crates/alpha/tests/cli.rs', '// new\n');
  const r = run(dir);
  assert.equal(r.status, 0, r.out);
  assert.deepEqual(r.calls, [INTEGRATION]);
});

test('no change still runs the integration tests', () => {
  const r = run(repo());
  assert.deepEqual(r.calls, [INTEGRATION]);
});

test('a failing run fails the check with cargo status and runs nothing after it', () => {
  const dir = repo();
  write(dir, 'crates/beta/src/lib.rs', '// changed\n');
  const r = run(dir, { failOnCall: 1 });
  assert.equal(r.status, 101);
  assert.deepEqual(r.calls, [unitCall('ccw-beta')]);
});

test('a failed test listing fails the check before any test runs', () => {
  const dir = repo();
  write(dir, 'crates/alpha/src/table.rs', '// changed\n');
  const r = run(dir, { list: ['table::tests::sorts'], failOnCall: 1 });
  assert.equal(r.status, 101);
  assert.deepEqual(r.calls, [listCall('ccw-alpha')]);
});

test('failing integration tests fail the check', () => {
  const r = run(repo(), { failOnCall: 1 });
  assert.equal(r.status, 101);
});

test("a crate's Cargo.toml runs the whole crate", () => {
  const dir = repo();
  write(dir, 'crates/alpha/Cargo.toml', '[package]\nname = "ccw-alpha"\n# changed\n');
  assert.deepEqual(run(dir).calls, [unitCall('ccw-alpha'), INTEGRATION]);
});

test('a non-Rust file under src runs the whole crate', () => {
  const dir = repo();
  write(dir, 'crates/alpha/src/diff/palette.txt', 'changed\n');
  assert.deepEqual(run(dir).calls, [unitCall('ccw-alpha'), INTEGRATION]);
});

test('a non-Rust file outside src does not widen the run', () => {
  const dir = repo();
  write(dir, 'crates/alpha/README.md', 'changed\n');
  assert.deepEqual(run(dir).calls, [INTEGRATION]);
});

for (const file of ['Cargo.toml', 'Cargo.lock']) test(`a changed root ${file} runs every crate`, () => {
  const dir = repo();
  write(dir, file, '# changed\n');
  assert.deepEqual(run(dir).calls, [unitCall('ccw-alpha'), unitCall('ccw-beta'), INTEGRATION]);
});

test('a crate that depends on a changed crate runs whole', () => {
  const dir = repo({ betaDeps: '\n[dependencies]\nccw-alpha.workspace = true\n' });
  write(dir, 'crates/alpha/src/diff/rows.rs', '// changed\n');
  const r = run(dir, { list: ['diff::rows::tests::keeps_order'] });
  assert.deepEqual(r.calls, [listCall('ccw-alpha'), unitCall('ccw-alpha', 'diff::rows::'), unitCall('ccw-beta'), INTEGRATION]);
});

test('a dependency in a table form also counts, but a longer crate name does not', () => {
  const dir = repo({ betaDeps: '\n[dependencies]\nccw-alpha = { path = "../alpha" }\nccw-alphabet = "1"\n' });
  write(dir, 'crates/alpha/src/lib.rs', '// changed\n');
  assert.deepEqual(run(dir).calls, [unitCall('ccw-alpha'), unitCall('ccw-beta'), INTEGRATION]);
  const other = repo({ betaDeps: '\n[dependencies]\nccw-alphabet = "1"\n' });
  write(other, 'crates/alpha/src/lib.rs', '// changed\n');
  assert.deepEqual(run(other).calls, [unitCall('ccw-alpha'), INTEGRATION]);
});

test('a crate that is depended on is not rerun when only its dependent changes', () => {
  const dir = repo({ betaDeps: '\n[dependencies]\nccw-alpha.workspace = true\n' });
  write(dir, 'crates/beta/src/lib.rs', '// changed\n');
  assert.deepEqual(run(dir).calls, [unitCall('ccw-beta'), INTEGRATION]);
});
