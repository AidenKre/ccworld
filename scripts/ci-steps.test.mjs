// Tests for the scripts that are steps of the CI workflow: ci-bar-report.sh, ci-gitleaks.sh,
// ci-macos-paths.sh and ci-plan.sh. Each runs one in a throwaway directory, with stand-ins for the commands that
// would reach GitHub or the network.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const script = (name) => fileURLToPath(new URL(name, import.meta.url));

const put = (dir, path, text) => {
  mkdirSync(dirname(join(dir, path)), { recursive: true });
  writeFileSync(join(dir, path), text);
  chmodSync(join(dir, path), 0o755);
};
const read = (dir, path) => (existsSync(join(dir, path)) ? readFileSync(join(dir, path), 'utf8') : '');
const sandbox = () => mkdtempSync(join(tmpdir(), 'ci-step-'));
const run = (dir, name, env) =>
  spawnSync(script(name), [], { cwd: dir, encoding: 'utf8', env: { PATH: `${join(dir, 'bin')}:${process.env.PATH}`, RUNNER_TEMP: join(dir, 'temp'), ...env } });

// A guard that prints `report` and exits `status`, beside the real reader of its report.
const barRun = (report, status, { gh = 0 } = {}) => {
  const dir = sandbox();
  put(dir, 'scripts/ci-base.sh', '#!/bin/sh\necho base-ref\n');
  put(dir, 'scripts/floor-guard.mjs', `console.log(process.argv.slice(2).join(' ') === '--base base-ref --report-bar-changes' ? ${JSON.stringify(report)} : 'wrong arguments'); process.exit(${status});\n`);
  copyFileSync(script('./bar-notice.mjs'), join(dir, 'scripts/bar-notice.mjs'));
  put(dir, 'bin/gh', `#!/bin/sh\necho "$@" >>"${dir}/gh.log"\nexit ${gh}\n`);
  mkdirSync(join(dir, 'temp'));
  const r = run(dir, './ci-bar-report.sh', { PR: '7', GITHUB_REPOSITORY: 'o/r', GITHUB_STEP_SUMMARY: join(dir, 'summary') });
  return { status: r.status, summary: read(dir, 'summary'), gh: read(dir, 'gh.log').trim().split('\n') };
};
const ADDED = [/^label create bar-change .*--repo o\/r$/, /^pr edit 7 --add-label bar-change --repo o\/r$/];
const labelled = (gh) => gh.length === ADDED.length && ADDED.every((line, i) => line.test(gh[i]));

test('a changed bar is written to the summary and labels the pull request', () => {
  const r = barRun('floor-guard: BAR CHANGED. 1 change(s)\n  [check-config-changed] Makefile', 1);
  assert.equal(r.status, 0);
  assert.match(r.summary, /^## Bar change\n[^]*\[check-config-changed\] Makefile/);
  assert.ok(labelled(r.gh), r.gh.join('\n'));
});

test('a clean report, or code violations only, removes the label', () => {
  for (const [report, status] of [['floor-guard: clean', 0], ['floor-guard: 2 floor violation(s). Fix the code:', 1]]) {
    const r = barRun(report, status);
    assert.equal(r.status, 0);
    assert.equal(r.summary, 'The bar did not change.\n');
    assert.deepEqual(r.gh, ['pr edit 7 --remove-label bar-change --repo o/r']);
  }
});

test('a guard that could not run is reported as unknown and labels, whatever it printed', () => {
  for (const [report, status, exits] of [
    ['floor-guard: clean', 2, 'guard exit 2, report check exit 3'],
    ['TypeError: boom', 1, 'guard exit 1, report check exit 3'],
  ]) {
    const r = barRun(report, status);
    assert.equal(r.status, 0);
    assert.match(r.summary, /^## Bar change unknown\n/);
    assert.ok(r.summary.includes(exits), r.summary);
    assert.ok(labelled(r.gh), r.gh.join('\n'));
  }
});

test('a token that cannot label leaves the bar report passing', () => {
  for (const [report, status] of [['floor-guard: clean', 0], ['floor-guard: BAR CHANGED. 1\n  x', 1]]) {
    assert.equal(barRun(report, status, { gh: 1 }).status, 0);
  }
});

const gitleaks = (arch, { download = 0, checksum = 0 } = {}) => {
  const dir = sandbox();
  put(dir, 'bin/curl', `#!/bin/sh\necho "$@" >"${dir}/curl.log"\nexit ${download}\n`);
  put(dir, 'bin/sha256sum', `#!/bin/sh\ncat >"${dir}/sum.log"\nexit ${checksum}\n`);
  put(dir, 'bin/tar', `#!/bin/sh\necho "$@" >"${dir}/tar.log"\n`);
  mkdirSync(join(dir, 'temp'));
  const env = { RUNNER_ARCH: arch, GITHUB_PATH: join(dir, 'path'), GITLEAKS_VERSION: '1.2.3', GITLEAKS_SHA256_X64: 'sum-x', GITLEAKS_SHA256_ARM64: 'sum-a' };
  const r = run(dir, './ci-gitleaks.sh', env);
  return { dir, status: r.status, curl: read(dir, 'curl.log'), sum: read(dir, 'sum.log'), tar: read(dir, 'tar.log'), path: read(dir, 'path') };
};

test("gitleaks is the runner architecture's archive, checked against its own sum", () => {
  for (const [arch, name, sum] of [['X64', 'x64', 'sum-x'], ['ARM64', 'arm64', 'sum-a']]) {
    const r = gitleaks(arch);
    const archive = join(r.dir, 'temp/gitleaks.tar.gz');
    assert.equal(r.status, 0);
    assert.equal(r.curl, `-sSfL -o ${archive} https://github.com/gitleaks/gitleaks/releases/download/v1.2.3/gitleaks_1.2.3_linux_${name}.tar.gz\n`);
    assert.equal(r.sum, `${sum}  ${archive}\n`);
    assert.equal(r.tar, `-xzf ${archive} -C ${join(r.dir, 'temp/bin')} gitleaks\n`);
    assert.equal(r.path, `${join(r.dir, 'temp/bin')}\n`);
  }
});

test('a failed download or a wrong checksum fails the step with nothing unpacked', () => {
  for (const failure of [{ download: 22 }, { checksum: 1 }]) {
    const r = gitleaks('X64', failure);
    assert.notEqual(r.status, 0);
    assert.equal(r.tar, '');
    assert.equal(r.path, '');
  }
});

// A repository whose last commit changes `file`, with the base script printing `base`.
const macos = (event, file, base = 'HEAD~1') => {
  const dir = sandbox();
  const git = (...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.invalid', ...args], { cwd: dir });
  git('init', '-q');
  put(dir, 'scripts/ci-base.sh', `#!/bin/sh\necho ${base}\n`);
  copyFileSync(script('./needs-macos.mjs'), join(dir, 'scripts/needs-macos.mjs'));
  git('add', '.');
  git('commit', '-qm', 'base');
  put(dir, file, 'x');
  git('add', '.');
  git('commit', '-qm', 'change');
  mkdirSync(join(dir, 'temp'));
  const r = run(dir, './ci-macos-paths.sh', { GITHUB_EVENT_NAME: event, GITHUB_OUTPUT: join(dir, 'out') });
  assert.equal(r.status, 0, r.stderr);
  return read(dir, 'out');
};

test('only a pull request that does not reach the macOS tests does without them', () => {
  assert.equal(macos('pull_request', 'docs/a.md'), 'macos=false\n');
  assert.equal(macos('pull_request', 'crates/a/src/lib.rs'), 'macos=true\n');
  for (const event of ['push', 'schedule']) assert.equal(macos(event, 'docs/a.md'), 'macos=true\n', event);
});

test('a diff that cannot be listed runs the macOS tests', () => {
  assert.equal(macos('pull_request', 'docs/a.md', 'no-such-commit'), 'macos=true\n');
});

test('the plan is written for the shards, and a plan that cannot be made fails the step', () => {
  for (const [exit, out] of [[0, 'shards=[1,2]\n'], [1, '']]) {
    const dir = sandbox();
    put(dir, 'scripts/ci-base.sh', '#!/bin/sh\necho base-ref\n');
    put(dir, 'scripts/mutation-gate.mjs', `if (process.argv.slice(2).join(' ') === '--plan --base base-ref') console.log('[1,2]'); process.exit(${exit});\n`);
    const r = run(dir, './ci-plan.sh', { GITHUB_OUTPUT: join(dir, 'out') });
    assert.equal(r.status, exit);
    assert.equal(read(dir, 'out'), out);
  }
});

// A script nothing calls, or one that a runner cannot start, would pass every test above.
test('the workflow runs each script in its step', () => {
  const workflow = readFileSync(script('../.github/workflows/ci.yml'), 'utf8');
  for (const [step, name] of [
    ['Plan the shards', 'ci-plan.sh'],
    ['Report the bar change', 'ci-bar-report.sh'],
    ['Install gitleaks', 'ci-gitleaks.sh'],
    ['Does the change reach the macOS tests', 'ci-macos-paths.sh'],
  ]) {
    assert.match(workflow, new RegExp(`- name: ${step}\\n(?: {8}.*\\n)*? {8}run: scripts/${name.replace('.', '\\.')}\\n`), step);
    const mode = execFileSync('git', ['ls-files', '-s', `scripts/${name}`], { cwd: script('..'), encoding: 'utf8' });
    assert.match(mode, /^100755 /, name);
  }
});
