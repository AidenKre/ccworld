// Tests for the `pre-push` target of the Makefile: where it puts the mutation gate's temporary
// folder, that the folder goes however the run ends, and whose exit status it gives. Each runs the
// real recipe in a throwaway git repository, with a stub `make` for check-task and a stub `node`
// for the gate, so no check runs and nothing here reads the home directory.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const MAKEFILE = fileURLToPath(new URL('../Makefile', import.meta.url));

// The gate's stand-in: it records its TMPDIR and whether git finds a repository there, leaves a
// file in it as cargo-mutants leaves its copies, then waits if $HANG is set, or exits $GATE_STATUS.
const GATE = `#!/bin/sh
printf '%s\\n' "$TMPDIR" > "$STUB_DIR/tmpdir"
if git -C "$TMPDIR" rev-parse >/dev/null 2>&1; then : > "$STUB_DIR/in-repository"; fi
mkdir "$TMPDIR/copy" && : > "$TMPDIR/copy/file"
if [ -n "$HANG" ]; then
  : > "$STUB_DIR/started"
  exec sleep 30
fi
exit "\${GATE_STATUS:-0}"
`;

const sandbox = () => {
  const dir = mkdtempSync(join(tmpdir(), 'pre-push-test-'));
  const [bin, repo, scratch] = ['bin', 'repo', 'tmp'].map((n) => join(dir, n));
  for (const d of [bin, repo, scratch]) mkdirSync(d);
  spawnSync('git', ['init', '-q', repo]);
  writeFileSync(join(bin, 'node'), GATE, { mode: 0o755 });
  writeFileSync(join(bin, 'check-task'), '#!/bin/sh\n', { mode: 0o755 });
  const env = { PATH: `${bin}:${process.env.PATH}`, HOME: dir, TMPDIR: scratch, STUB_DIR: dir };
  const args = ['-f', MAKEFILE, 'pre-push', `MAKE=${join(bin, 'check-task')}`];
  const given = () => readFileSync(join(dir, 'tmpdir'), 'utf8').trimEnd();
  return { dir, bin, repo, env, args, given, cleanup: () => rmSync(dir, { recursive: true, force: true }) };
};

const assertOutsideAndRemoved = (box) => {
  assert.ok(box.given().startsWith('/'), box.given());
  assert.ok(!existsSync(join(box.dir, 'in-repository')), `TMPDIR is inside a repository: ${box.given()}`);
  assert.ok(!existsSync(box.given()), `left behind: ${box.given()}`);
};

for (const status of [0, 1, 3]) {
  test(`the gate's folder is outside the repository and removed when it exits ${status}`, () => {
    const box = sandbox();
    try {
      const r = spawnSync('make', box.args, { cwd: box.repo, encoding: 'utf8', env: { ...box.env, GATE_STATUS: String(status) } });
      // make exits 2 for any failed recipe, and names the recipe's own status.
      assert.equal(r.status, status === 0 ? 0 : 2, r.stderr);
      if (status !== 0) assert.match(r.stderr, new RegExp(`Error ${status}\\b`));
      assertOutsideAndRemoved(box);
    } finally {
      box.cleanup();
    }
  });
}

for (const signal of ['SIGINT', 'SIGTERM']) {
  test(`the gate's folder is removed when ${signal} interrupts it`, async () => {
    const box = sandbox();
    // Own process group, so the signal reaches make, the shell and the gate as Ctrl-C does.
    const child = spawn('make', box.args, { cwd: box.repo, env: { ...box.env, HANG: '1' }, detached: true });
    child.stdout.resume();
    child.stderr.resume();
    const closed = new Promise((resolve) => child.on('close', (code, sig) => resolve({ code, sig })));
    try {
      const deadline = Date.now() + 20000;
      while (!existsSync(join(box.dir, 'started'))) {
        assert.ok(Date.now() < deadline, 'the gate never started');
        await new Promise((r) => setTimeout(r, 20));
      }
      assert.ok(existsSync(box.given()), 'the folder exists while the gate runs');
      process.kill(-child.pid, signal);
      const { code } = await closed;
      assert.notEqual(code, 0);
      assertOutsideAndRemoved(box);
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

test('when no folder can be made the target fails and the gate does not run', () => {
  const box = sandbox();
  try {
    writeFileSync(join(box.bin, 'mktemp'), '#!/bin/sh\nexit 1\n', { mode: 0o755 });
    const r = spawnSync('make', box.args, { cwd: box.repo, encoding: 'utf8', env: box.env });
    assert.equal(r.status, 2, r.stdout);
    assert.ok(!existsSync(join(box.dir, 'tmpdir')), 'the gate ran');
  } finally {
    box.cleanup();
  }
});
