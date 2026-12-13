// Tests for MUTATION_BASELINE (docs/decisions/0129): what a skipped baseline still has to show
// before a run can pass, and the workflow wiring that makes skipping it safe. Each but the wiring
// test runs the script in a throwaway git repository with a stand-in cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { changedRepo, fakeCargo, fourShards, logOf, provingCargo, repo, run, expandAliases } from './mutation-gate-test-support.mjs';

// With MUTATION_BASELINE=skip no unmutated run has shown that the tree builds, so a tree that
// does not compile (every mutant unviable) must not read as a change with nothing to judge.
const BROKEN_TREE = /3 mutants were listed, but none could be judged: all 3 are unviable.*baseline was skipped.*does not compile/s;

// Each such shard proved its own tree, so these mutants are ones that cannot compile.
test('summed shards with every listed mutant unviable pass, though the baseline was skipped', () => {
  const dir = repo();
  const shards = fourShards(dir, [{ unviable: 2 }, { unviable: 1 }, {}, {}]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards, MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.doesNotMatch(r.stderr, BROKEN_TREE);
  assert.match(r.stdout, /no viable mutants/);
});

test('summed shards with no mutant listed pass when the baseline was skipped', () => {
  const dir = repo();
  const r = run(dir, { MUTATION_SHARDS_FROM: fourShards(dir, [{}, {}, {}, {}]), MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /no viable mutants/);
});

test('summed shards with some caught mutants pass when the baseline was skipped, unviable ones left out', () => {
  const dir = repo();
  const shards = fourShards(dir, [{ unviable: 5 }, { caught: 4, unviable: 1 }, { caught: 1 }, {}]);
  const r = run(dir, { MUTATION_SHARDS_FROM: shards, MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /^mutation-gate: 5 of 5 mutants caught \(100\.0%\), minimum 80%$/m);
});

test('summed shards with every mutant unviable still pass as before when the baseline ran', () => {
  for (const env of [{}, { MUTATION_BASELINE: 'run' }]) {
    const dir = repo();
    const r = run(dir, { MUTATION_SHARDS_FROM: fourShards(dir, [{ unviable: 2 }, { unviable: 1 }, {}, {}]), ...env });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /no viable mutants/);
  }
});

test('a baseline mode other than run or skip cannot run', () => {
  const dir = repo();
  const r = run(dir, { MUTATION_SHARDS_FROM: fourShards(dir, [{}, {}, {}, {}]), MUTATION_BASELINE: 'maybe' });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /MUTATION_BASELINE must be run or skip/);
});

test('a shard whose mutants are all unviable still records and passes when the baseline was skipped', () => {
  const bin = fakeCargo({ 1: { outcomes: { caught: 0, missed: 0, timeout: 0, unviable: 3 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  const env = { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: '1/4' };

  for (const baseline of [{ MUTATION_BASELINE: 'skip' }, {}]) {
    rmSync(join(dir, 'target/mutants-shards'), { recursive: true, force: true });
    const r = run(dir, { ...env, ...baseline });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /shard 1\/4 recorded 0 caught, 0 missed, 0 timeout, 3 unviable/);
    assert.doesNotMatch(r.stderr, /none could be judged/);
    const record = JSON.parse(readFileSync(join(dir, 'target/mutants-shards/shard-1.json'), 'utf8'));
    assert.equal(record.unviable, 3);
  }
});

test('a shard with no mutant, or with caught ones, passes when the baseline was skipped', () => {
  const none = { caught: 0, missed: 0, timeout: 0, unviable: 0 };
  const bin = fakeCargo({ 0: { outcomes: none }, 1: { outcomes: { ...none, caught: 2, unviable: 3 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  for (const k of [0, 1]) {
    const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: `${k}/4`, MUTATION_BASELINE: 'skip' });
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, new RegExp(`shard ${k}/4 recorded`));
  }
  assert.equal(JSON.parse(readFileSync(join(dir, 'target/mutants-shards/shard-1.json'), 'utf8')).unviable, 3);
});

test('an unsharded run whose mutants are all unviable fails when the baseline was skipped', () => {
  const bin = fakeCargo({ all: { outcomes: { caught: 0, missed: 0, timeout: 0, unviable: 3 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  const env = { PATH: `${bin}:${process.env.PATH}` };
  const skipped = run(dir, { ...env, MUTATION_BASELINE: 'skip' });
  assert.equal(skipped.status, 1, skipped.stdout);
  assert.match(skipped.stderr, BROKEN_TREE);
  const ran = run(dir, env);
  assert.equal(ran.status, 0, ran.stderr);
  assert.match(ran.stdout, /no viable mutants/);
});

test('an unsharded report without an unviable count cannot be judged when the baseline was skipped', () => {
  const bin = fakeCargo({ all: { outcomes: { caught: 4, missed: 0, timeout: 0 } } });
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  const env = { PATH: `${bin}:${process.env.PATH}` };
  const skipped = run(dir, { ...env, MUTATION_BASELINE: 'skip' });
  assert.equal(skipped.status, 2);
  assert.match(skipped.stderr, /unexpected report format/);
  assert.equal(run(dir, env).status, 0);
});

test('a skipped baseline runs mutants with the fixed timeout, which only a CI run does', () => {
  const flags = (env) => {
    const bin = provingCargo({ outcomes: { caught: 1, missed: 0, timeout: 0, unviable: 0 } });
    const r = run(changedRepo(), { PATH: `${bin}:${process.env.PATH}`, ...env });
    assert.equal(r.status, 0, r.stderr);
    return logOf(bin, 'runs.log')[0];
  };
  for (const env of [{ MUTATION_SHARD: '0/1', MUTATION_BASELINE: 'skip' }, { MUTATION_BASELINE: 'skip' }]) {
    assert.match(flags(env), / --baseline=skip --timeout 900 .*-- --locked$/);
  }
  for (const env of [{ MUTATION_SHARD: '0/1' }, {}, { MUTATION_BASELINE: 'run' }, { MUTATION_BASELINE: 'skip', MUTATION_JOBS: '2' }]) {
    assert.doesNotMatch(flags(env), /--baseline|--timeout/, JSON.stringify(env));
  }
});

test('the cargo test fallback for doctests gets the fixed timeout and no per-test limit', () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), '/// ```\n/// 1;\n/// ```\nfn f() {}\n');
  const bin = provingCargo({ outcomes: { caught: 1, missed: 0, timeout: 0, unviable: 0 } });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_BASELINE: 'skip' });
  assert.equal(r.status, 0, r.stderr);
  assert.match(logOf(bin, 'runs.log')[0], /--test-tool cargo .*--baseline=skip --timeout 900 -- --locked$/);
});

test('a shard that skipped the baseline and could judge nothing proves the tree before it records', () => {
  const unviable = { caught: 0, missed: 0, timeout: 0, unviable: 2 };
  const shardRun = (outcomes, env, then = '') => {
    const dir = changedRepo();
    const bin = provingCargo({ mutants: [{ package: 'a' }], outcomes, then });
    const r = run(dir, { PATH: `${bin}:${process.env.PATH}`, MUTATION_SHARD: '0/1', ...env });
    return { r, calls: logOf(bin, 'calls.log').length, recorded: existsSync(join(dir, 'target/mutants-shards/shard-0.json')) };
  };
  const skip = { MUTATION_BASELINE: 'skip' };

  const broken = shardRun(unviable, skip, 'exit 101');
  assert.equal(broken.r.status, 1, broken.r.stdout);
  assert.match(broken.r.stderr, /the build of a failed in an unmutated copy/);
  assert.equal(broken.recorded, false);

  const sound = shardRun(unviable, skip);
  assert.equal(sound.r.status, 0, sound.r.stderr);
  assert.deepEqual([sound.calls, sound.recorded], [2, true]);

  for (const [outcomes, env] of [[{ ...unviable, missed: 1 }, skip], [unviable, {}]]) {
    const judged = shardRun(outcomes, env, 'exit 101');
    assert.equal(judged.r.status, 0, judged.r.stderr);
    assert.deepEqual([judged.calls, judged.recorded], [0, true]);
  }

  // A catch is confirmed on the same tree, so it cannot be recorded where that tree does not build.
  const caught = shardRun({ ...unviable, caught: 1 }, skip, 'exit 101');
  assert.equal(caught.r.status, 1, caught.r.stdout);
  assert.match(caught.r.stderr, /the build of a failed in an unmutated copy/);
  assert.deepEqual([caught.calls, caught.recorded], [1, false]);
});

// The workflow is what makes a skipped baseline safe, so its wiring is pinned here.
test('CI skips the baseline only where mutants-baseline proves the tree, and check-full requires it', () => {
  const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');
  const parts = expandAliases(read('.github/workflows/ci.yml')).split(/^ {2}([a-z-]+):\n/m);
  const job = (name) => parts[parts.indexOf(name) + 1];
  // Pull requests run on arm64 and the other events on x64, so that both builds are tested. Cargo
  // reads the runner variable of its own target triple only, so each job sets the cap for both.
  const runsOn = "    runs-on: ${{ github.event_name == 'pull_request' && 'ubuntu-26.04-arm' || 'ubuntu-latest' }}\n";
  const lld = "        if: ${{ runner.arch == 'ARM64' }}\n        run: scripts/ci-lld.sh\n";
  const caps = ['X86_64', 'AARCH64'].map((arch) => `          CARGO_TARGET_${arch}_UNKNOWN_LINUX_GNU_RUNNER: prlimit --as=6442450944 --core=0 --\n`);
  for (const name of ['mutants', 'mutants-baseline', 'full-checks']) {
    for (const wiring of [runsOn, lld, ...caps]) assert.ok(job(name).includes(wiring), `${name} lacks ${wiring}`);
  }
  // Each architecture's archive goes with its own checksum.
  assert.ok(job('full-checks').includes("        if: ${{ matrix.part == 1 }}\n        run: scripts/ci-gitleaks.sh\n"));
  assert.match(read('scripts/ci-gitleaks.sh'), /X64\) arch=x64 sum="\$GITLEAKS_SHA256_X64"/);
  assert.match(read('scripts/ci-gitleaks.sh'), /ARM64\) arch=arm64 sum="\$GITLEAKS_SHA256_ARM64"/);
  assert.match(job('full-checks'), /GITLEAKS_SHA256_X64: 551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb\n/);
  assert.match(job('full-checks'), /GITLEAKS_SHA256_ARM64: e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080\n/);
  assert.match(job('mutants'), /^ {10}MUTATION_BASELINE: skip$/m);
  assert.match(job('mutants-baseline'), /run: make mutants-baseline BASE=/);
  assert.match(job('mutants-baseline'), /^ {4}if: \$\{\{ github\.event_name != 'push' \}\}$/m);
  assert.doesNotMatch(job('mutants-baseline'), /^ {4}needs:/m);
  assert.match(job('check-full'), /^ {4}needs: \[mutants-plan, mutants, mutants-baseline, full-checks\]$/m);
  assert.match(job('check-full'), /needs\.mutants-baseline\.result != 'success'/);
  assert.match(job('check-full'), /MUTATION_SHARDS_FROM: /);
  assert.doesNotMatch(job('check-full'), /MUTATION_BASELINE/);
  assert.match(read('Makefile'), /^mutants-baseline:\n\t\$\(HERMETIC\) node scripts\/mutation-gate\.mjs --base \$\(BASE\) --baseline-only$/m);
});

// A pull request reads only its own caches and main's, so main has to save the one they restore.
test('a push or weekly run seeds the cargo-mutants cache that arm64 pull requests restore', () => {
  const read = (name) => expandAliases(readFileSync(new URL(`../${name}`, import.meta.url), 'utf8'));
  const workflow = read('.github/workflows/ci.yml');
  const parts = workflow.split(/^ {2}([a-z-]+):\n/m);
  const job = (name) => parts[parts.indexOf(name) + 1] ?? '';
  const seed = job('cargo-mutants-cache');
  assert.match(seed, /^ {4}if: \$\{\{ github\.event_name != 'pull_request' \}\}$/m);
  assert.match(seed, /^ {4}runs-on: ubuntu-26\.04-arm$/m);
  // The path and the key decide whether a cache is found, and the command what it holds.
  const cached = (name) => [/^ {10}path: .+\n {10}key: cargo-mutants-.+$/m, /run: cargo install cargo-mutants .+$/m].map((re) => job(name).match(re)?.[0]);
  assert.ok(cached('cargo-mutants-cache').every(Boolean), 'the seeding job caches no cargo-mutants');
  for (const name of ['mutants', 'mutants-baseline']) assert.deepEqual(cached(name), cached('cargo-mutants-cache'), name);
  const [entry, install] = cached('cargo-mutants-cache');
  assert.equal(entry.match(/key: cargo-mutants-([\d.]+)-/)?.[1], install.match(/--version ([\d.]+) /)?.[1]);
  // The jobs that run the change's tests save the binary before any of them runs, under the key
  // they restore, so that no test can put another in the cache.
  for (const name of ['mutants', 'mutants-baseline']) {
    const steps = job(name).split(/^(?= {6}- )/m);
    const at = steps.findIndex((step) => step.includes('uses: actions/cache/restore@'));
    const [restore, build, save, ...later] = steps.slice(at);
    assert.ok(at >= 0 && build.includes(install), `${name} does not build after its restore`);
    assert.match(save, /uses: actions\/cache\/save@/, `${name} does not save right after the build`);
    assert.ok(restore.includes(entry) && save.includes(entry), `${name} saves another entry than it restores`);
    assert.ok(later.some((step) => step.includes(`run: make ${name} `)), `${name} tests before it saves`);
    assert.doesNotMatch(job(name), /uses: actions\/cache@/);
  }
});
