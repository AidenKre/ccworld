// mutation-gate-unmutated.mjs: the proof that the unmutated tree builds and passes as a mutant of
// it would be tested: whole for a skipped baseline, or only the tests that caught, on the runner
// that caught with them. The tree is a copy, or the checkout where the mutants ran in place; only a
// copy is ever removed. The same build, of every package and with no test, is what a push to main
// saves. It must not know about shard records or the score; it is told the change as `top`,
// `mergeBase` and `diff`.

import { spawnSync } from 'node:child_process';
import { copyFileSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, readlinkSync, rmSync, symlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { bail, cargoEnv, git } from './mutation-gate-common.mjs';
import { ANSI, caughtBy, failedTest, PASSED_TEST, shown } from './mutation-gate-log.mjs';
import { chooseTestTool, toolConfig } from './mutation-gate-order.mjs';

// The test timeout of a run without a baseline, in place of cargo-mutants' five times the
// baseline's test time. Over 250 CI runs (1,118 shards) that came to at most 724 s. This stays at
// least 1.1 times the largest seen: a timeout counts as caught, so a shorter one raises the score.
export const UNBASELINED_TIMEOUT_S = 900;
// The unmutated tests of one package may take this long in --baseline-only, half the timeout above:
// a mutant's tests share their runner with another's, and a suite near the timeout would count
// mutants as caught that nothing noticed. The slowest seen took 145 s. The variable only shortens it.
const BASELINE_LIMIT_S = Math.min(Number(process.env.MUTATION_BASELINE_LIMIT_S) || Infinity, UNBASELINED_TIMEOUT_S / 2);

// What cargo-mutants 27.1.0 leaves out of the tree it copies (its src/copy_tree.rs): version
// control directories and its own reports anywhere, the target directory at the top, and, only
// because the run passes --gitignore=true, whatever git ignores.
const NOT_COPIED = new Set(['.git', '.hg', '.bzr', '.svn', '_darcs', '.jj', '.pijul', 'mutants.out', 'mutants.out.old']);
// The files of the checkout that such a copy holds.
const copiedFiles = () => {
  const list = (args) => {
    const out = git(['ls-files', '-z', '--exclude-standard', ...args]);
    if (out === null) bail('could not list the files to copy');
    return out.split('\0').filter(Boolean);
  };
  const ignored = new Set(list(['--cached', '--ignored']));
  return list(['--cached', '--others']).filter((file) => {
    const parts = file.split('/');
    if (ignored.has(file) || parts[0] === 'target' || parts.some((p) => NOT_COPIED.has(p))) return false;
    return lstatSync(file, { throwIfNoEntry: false }) !== undefined;
  });
};
const copyTree = (top) => {
  const to = mkdtempSync(join(tmpdir(), `cargo-mutants-${basename(top)}-`));
  for (const file of copiedFiles()) {
    const dest = join(to, file);
    mkdirSync(dirname(dest), { recursive: true });
    if (lstatSync(file).isSymbolicLink()) symlinkSync(readlinkSync(file), dest);
    else copyFileSync(file, dest);
  }
  return to;
};

// The cargo command cargo-mutants 27.1.0 (its src/cargo.rs) starts for a mutant of the package
// `name`, up to where its build and its tests differ.
const cargoArgs = (tool, name) => ({
  runner: tool === 'nextest' ? ['nextest', 'run'] : ['test'],
  flags: [tool === 'nextest' ? '--cargo-profile=ci' : '--profile=ci', '--verbose', `--package=${name}`, '--all-features'],
});
const buildArgs = ({ runner, flags }) => [...runner, '--no-run', ...flags];

// Builds every package of the workspace in `tree` as a mutant of it is built, one at a time, so
// that a later run there compiles only what differs. Runs no test. Returns what failed, or null.
export const buildWorkspace = ({ tree, env }) => {
  const listed = spawnSync('cargo', ['metadata', '--no-deps', '--format-version', '1', '--locked'], { cwd: tree, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 256 * 1024 * 1024 });
  if (listed.error || listed.status !== 0) bail('cargo metadata could not list the packages of the workspace');
  let names;
  try {
    names = JSON.parse(listed.stdout).packages.map((p) => p.name).sort();
  } catch (e) {
    bail('could not read the packages of the workspace: ' + e.message);
  }
  const tool = chooseTestTool();
  for (const name of names) {
    const r = spawnSync('cargo', buildArgs(cargoArgs(tool, name)), { cwd: tree, env, stdio: 'inherit' });
    if (r.error || r.status !== 0) return `the build of ${name} failed`;
  }
  return null;
};

// Builds and tests `tree`, which is unmutated, as cargo-mutants builds and tests a mutant of the
// package `name`: the same profile, features, nextest config and flags.
// `only` limits the run to those tests. With `capture` the output is returned as well as printed.
// `phase` is the one that failed, or null.
const testUnmutated = (name, { change, tool, tree, env, capture = false, only = null }) => {
  const command = cargoArgs(tool, name);
  const testFlags = [...(tool === 'nextest' ? toolConfig(change) : []), '--locked'];
  const filter = only === null ? [] : ['-E', only.map((t) => `(binary_id(=${t.binary}) & test(=${t.name}))`).join(' | ')];
  const phases = [
    ['build', buildArgs(command), undefined],
    ['tests', [...command.runner, ...command.flags, ...filter, ...testFlags], BASELINE_LIMIT_S * 1000],
  ];
  const piped = { encoding: 'utf8', stdio: ['inherit', 'pipe', 'pipe'], maxBuffer: 256 * 1024 * 1024 };
  let output = '';
  for (const [phase, args, timeout] of phases) {
    const r = spawnSync('cargo', args, { cwd: tree, env, timeout, ...(capture ? piped : { stdio: 'inherit' }) });
    if (capture) {
      process.stdout.write(r.stdout ?? '');
      process.stderr.write(r.stderr ?? '');
      output = `${r.stdout ?? ''}\n${r.stderr ?? ''}`.replace(ANSI, '');
    }
    const timedOut = r.error?.code === 'ETIMEDOUT';
    if (r.error || r.status !== 0) return { phase, timedOut, output };
  }
  return { phase: null, timedOut: false, output };
};

// Builds and tests an unmutated copy of the tree, or `tree`, whole, for each package in `mutants`,
// one at a time. cargo-mutants names a package as name@version; the name alone selects the same
// workspace package. Returns what failed, naming the test where the output was captured, or null.
export const proveUnmutated = (change, mutants, { tree = null, env = cargoEnv, capture = false } = {}) => {
  if (mutants.some((m) => typeof m?.package !== 'string')) bail('cargo mutants --list named no package for a mutant');
  const packages = [...new Set(mutants.map((m) => m.package))].sort();
  if (packages.length === 0) return null;
  const tool = chooseTestTool();
  const testEnv = { ...env, INSTA_UPDATE: 'no', INSTA_FORCE_PASS: '0' };
  const copy = tree ?? copyTree(change.top);
  const where = copy === change.top ? 'on the unmutated checkout' : 'in an unmutated copy of the tree';
  try {
    for (const name of packages) {
      const { phase, timedOut, output } = testUnmutated(name, { change, tool, tree: copy, env: testEnv, capture });
      const failed = phase === 'tests' ? failedTest(output) : null;
      const named = failed ? `: ${shown(failed)} fails on an unmutated tree` : '';
      if (timedOut) {
        return `the tests of ${name} ran past ${BASELINE_LIMIT_S} s ${where}, too close to the ${UNBASELINED_TIMEOUT_S} s timeout of a mutant${named}`;
      }
      if (phase) return `the ${phase} of ${name} failed ${where}${named}`;
    }
    return null;
  } finally {
    if (tree === null) rmSync(copy, { recursive: true, force: true });
  }
};
// Ends the run, failed, where one of the two proofs says what failed; null lets it go on.
export const failUnmutated = (failed) => {
  if (failed === null) return;
  console.error(`mutation-gate: ${failed}. No mutant's result means anything until this passes.`);
  process.exit(1);
};

const filesUnder = (dir, at = '') =>
  readdirSync(join(dir, at), { withFileTypes: true }).flatMap((entry) => {
    const path = at === '' ? entry.name : `${at}/${entry.name}`;
    if (path === 'target') return [];
    return entry.isDirectory() ? filesUnder(dir, path) : [path];
  });
const sameFile = (a, b) => {
  const links = [a, b].map((path) => (lstatSync(path).isSymbolicLink() ? readlinkSync(path) : null));
  if (links.some((link) => link !== null)) return links[0] === links[1];
  return readFileSync(a).equals(readFileSync(b));
};
// The first file in which `dir` is not the tree a copy of the checkout would be, or null.
const difference = (dir) => {
  const extra = new Set(filesUnder(dir));
  for (const file of copiedFiles()) {
    if (!extra.delete(file) || !sameFile(file, join(dir, file))) return file;
  }
  return extra.values().next().value ?? null;
};
// A scratch directory cargo-mutants left in `home`, which holds a build already, if its sources are
// the checkout's: a mutant it did not undo would otherwise pass for the unmutated tree.
const leakedTree = (home) => {
  for (const name of readdirSync(home).filter((n) => n.startsWith('cargo-mutants-')).sort()) {
    const differs = difference(join(home, name));
    if (differs === null) return join(home, name);
    console.log(`mutation-gate: ${name} differs from the checkout in ${differs}`);
  }
  console.log('mutation-gate: no scratch directory holds the sources of the checkout, so confirming in a fresh copy');
  return null;
};
// With the baseline skipped nothing has shown that this runner passes the tests that caught, and a
// test that fails only here makes every mutant look caught. So each of them runs again, on the
// unmutated tree, as the mutants ran it; where they cannot all be named and seen to pass, the whole
// suite runs. They run in `checkout`, the tree the mutants ran in place in, or, where that is null,
// in a copy under `home`, which is removed. Returns what failed, or null.
export const confirmCatches = (change, report, listed, { tree: checkout = null, home, env }) => {
  if (report.caught + report.timeout === 0) return null;
  if (listed.length === 0) return 'mutants were caught, but cargo mutants --list named none to take the packages from';
  let { tests, unknown } = caughtBy(report);
  const tree = checkout ?? leakedTree(home) ?? copyTree(change.top);
  try {
    const tool = chooseTestTool();
    const testEnv = { ...env, INSTA_UPDATE: 'no', INSTA_FORCE_PASS: '0' };
    for (const [name, byName] of tests ?? []) {
      const wanted = [...byName.keys()].sort();
      console.log(`mutation-gate: running the ${wanted.length} test(s) of ${name} that caught mutants on the unmutated tree`);
      const { phase, timedOut, output } = testUnmutated(name, { change, tool, tree, env: testEnv, capture: true, only: wanted.map((t) => byName.get(t)) });
      const failed = phase === 'tests' ? failedTest(output) : null;
      if (failed) return `${shown(failed)} fails on an unmutated tree on this runner`;
      if (timedOut) return `${wanted.join(', ')} ran past ${BASELINE_LIMIT_S} s on an unmutated tree on this runner`;
      const passed = new Set([...output.matchAll(PASSED_TEST)].map((m) => `${m[1]} ${m[2]}`));
      if (phase || !wanted.every((t) => passed.has(t))) {
        unknown = `the run of the tests of ${name} that caught mutants did not show each of them passing`;
        break;
      }
    }
    if (unknown === undefined) return null;
    console.log(`mutation-gate: ${unknown}, so the whole unmutated suite runs`);
    return proveUnmutated(change, listed, { tree, env, capture: true });
  } finally {
    // Never the checkout: only a tree this function made or took over from cargo-mutants.
    if (checkout === null) rmSync(tree, { recursive: true, force: true });
  }
};
