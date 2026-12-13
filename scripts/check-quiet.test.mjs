// Tests for check-quiet.sh, which runs the steps of `make check-task` and prints only a failure.
// Each test puts a stub `make` first on PATH in a throwaway directory, so no real check runs and
// nothing here reads this repository's tools or the home directory. Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./check-quiet.sh', import.meta.url));
const STEPS = ['guard', 'fmt', 'lint', 'docs', 'test-changed', 'secrets'];

// The stub appends each step it is asked for to $STUB_LOG and prints a line that must never reach
// the script's output. The step named by $FAIL_STEP prints $FAIL_LINES numbered lines, the last on
// standard error, and fails; the step named by $HANG_STEP signals $STUB_STARTED and waits.
const STUB = `#!/bin/sh
echo "$1" >> "$STUB_LOG"
if [ "$1" = "$HANG_STEP" ]; then
  : > "$STUB_STARTED"
  exec sleep 30
fi
if [ "$1" = "$FAIL_STEP" ]; then
  i=1
  while [ "$i" -lt "$FAIL_LINES" ]; do echo "line $i"; i=$((i + 1)); done
  echo "line $FAIL_LINES" >&2
  exit 2
fi
echo "chatter from $1"
`;

const sandbox = () => {
  const dir = mkdtempSync(join(tmpdir(), 'check-quiet-test-'));
  const bin = join(dir, 'bin');
  const scratch = join(dir, 'tmp');
  mkdirSync(bin);
  mkdirSync(scratch);
  writeFileSync(join(bin, 'make'), STUB, { mode: 0o755 });
  const log = join(dir, 'steps.log');
  const started = join(dir, 'started');
  const env = {
    PATH: `${bin}:${process.env.PATH}`,
    TMPDIR: scratch,
    STUB_LOG: log,
    STUB_STARTED: started,
  };
  const ran = () => (existsSync(log) ? readFileSync(log, 'utf8').split('\n').filter(Boolean) : []);
  return { dir, scratch, started, env, ran, cleanup: () => rmSync(dir, { recursive: true, force: true }) };
};

const run = (box, extra = {}) => {
  const r = spawnSync('sh', [SCRIPT], { cwd: box.dir, encoding: 'utf8', env: { ...box.env, ...extra } });
  return { status: r.status, out: r.stdout.split('\n').filter(Boolean), err: r.stderr };
};

test('when every step passes it prints one line ending in ok and runs the steps in order', () => {
  const box = sandbox();
  try {
    const r = run(box);
    assert.equal(r.status, 0);
    assert.equal(r.out.length, 1);
    assert.match(r.out[0], /6 steps ok$/);
    assert.equal(r.err, '');
    assert.deepEqual(box.ran(), STEPS);
    assert.deepEqual(readdirSync(box.scratch), []);
  } finally {
    box.cleanup();
  }
});

test('a failing middle step is named, its last 40 lines follow, and no later step runs', () => {
  const box = sandbox();
  try {
    const r = run(box, { FAIL_STEP: 'lint', FAIL_LINES: '100' });
    assert.equal(r.status, 1);
    assert.equal(r.out[0], 'FAILED: lint');
    assert.equal(r.out.length, 41);
    assert.equal(r.out[1], 'line 61');
    assert.equal(r.out[40], 'line 100');
    assert.ok(!r.out.some((l) => l.startsWith('chatter')));
    assert.deepEqual(box.ran(), ['guard', 'fmt', 'lint']);
    assert.deepEqual(readdirSync(box.scratch), []);
  } finally {
    box.cleanup();
  }
});

test('a failing step with fewer than 40 lines of output prints all of them', () => {
  const box = sandbox();
  try {
    const r = run(box, { FAIL_STEP: 'guard', FAIL_LINES: '3' });
    assert.equal(r.status, 1);
    assert.deepEqual(r.out, ['FAILED: guard', 'line 1', 'line 2', 'line 3']);
    assert.deepEqual(box.ran(), ['guard']);
  } finally {
    box.cleanup();
  }
});

test('the last step failing still stops with status 1 and no ok line', () => {
  const box = sandbox();
  try {
    const r = run(box, { FAIL_STEP: 'secrets', FAIL_LINES: '2' });
    assert.equal(r.status, 1);
    assert.deepEqual(r.out, ['FAILED: secrets', 'line 1', 'line 2']);
    assert.deepEqual(box.ran(), STEPS);
  } finally {
    box.cleanup();
  }
});

// bash, which is sh on macOS, runs its EXIT trap when a signal kills it; dash does not, so the
// signal traps are only proved where dash is installed.
const hasDash = spawnSync('dash', ['-c', 'exit 0']).status === 0;
const shells = hasDash ? ['sh', 'dash'] : ['sh'];

for (const [shell, signal] of shells.flatMap((s) => ['SIGINT', 'SIGTERM'].map((g) => [s, g]))) {
  test(`its temporary directory is removed when ${signal} interrupts a step under ${shell}`, async () => {
    const box = sandbox();
    // Own process group, so the signal reaches the stub and its children as Ctrl-C does.
    const child = spawn(shell, [SCRIPT], {
      cwd: box.dir,
      env: { ...box.env, HANG_STEP: 'docs' },
      detached: true,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let out = '';
    child.stdout.on('data', (d) => (out += d));
    const closed = new Promise((resolve) => child.on('close', (code, sig) => resolve({ code, sig })));
    try {
      const deadline = Date.now() + 20000;
      while (!existsSync(box.started)) {
        assert.ok(Date.now() < deadline, 'the stub step never started');
        await new Promise((r) => setTimeout(r, 20));
      }
      assert.equal(readdirSync(box.scratch).length, 1, 'the step output directory exists while it runs');
      process.kill(-child.pid, signal);
      const { code } = await closed;
      assert.notEqual(code, 0);
      assert.equal(out, '');
      assert.deepEqual(readdirSync(box.scratch), []);
    } finally {
      try {
        process.kill(-child.pid, 'SIGKILL');
      } catch {
        // The group is already gone.
      }
      box.cleanup();
    }
  });
}
