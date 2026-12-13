#!/usr/bin/env node
// floor-guard.mjs: diff-scoped enforcement of the floor in CONSTRAINTS.md.
//
// It reads the difference between a base commit and the working tree (committed, staged,
// unstaged and untracked) and reports the moves that lower the quality bar. It only reports
// loosening; tightening is silent.
//
// Usage: node scripts/floor-guard.mjs [--base <ref>] [--report-bar-changes]
//        (default base: origin/main)
// Exit:  0 clean, 1 at least one floor violation, 2 the guard could not run.
//
// Findings are of two kinds. A code finding (a suppression, a stub, a weakened test) is fixed
// in the code. A bar finding (an exception added, a number lowered, a checker's configuration
// edited, a dependency added) changes the bar itself and is the owner's to approve. Both fail
// the guard. With --report-bar-changes, bar findings are printed but do not fail it. The agent
// hook and CI's required job use that, so a change only the owner can approve neither blocks
// every later edit nor makes a pull request impossible to merge; CI's separate bar-review job
// runs the guard strictly, and its failure is the notice.
//
// Findings name the rule and the location, never the text of the line: a flagged line is
// often the one holding a secret-like value, and this output lands in terminals and logs.
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, realpathSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, join, relative } from 'node:path';

const base = (() => {
  const i = process.argv.indexOf('--base');
  return i > -1 ? process.argv[i + 1] : 'origin/main';
})();
const reportBarOnly = process.argv.includes('--report-bar-changes');

// `git diff --no-index` exits 1 whenever the two sides differ, which is the normal case for a
// new file, so that output is kept. Any other failure is null, and null never reads as clean.
const git = (args, { diffExit = false } = {}) => {
  try {
    return execFileSync('git', args, {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
      maxBuffer: 256 * 1024 * 1024,
    });
  } catch (e) {
    return diffExit && e.status === 1 && typeof e.stdout === 'string' ? e.stdout : null;
  }
};
const bail = (msg) => {
  console.error('floor-guard: ' + msg);
  process.exit(2);
};

// Run from the top of the work tree, so untracked files are listed for the whole repository
// and named the same way `git diff` names them.
const top = git(['rev-parse', '--show-toplevel'])?.trim();
if (!top) bail('not inside a git work tree');
process.chdir(top);

const mergeBase = git(['merge-base', base, 'HEAD'])?.trim();
if (!mergeBase) bail('no merge base against ' + base);

const tracked = git(['diff', '--unified=0', mergeBase, '--']);
if (tracked === null) bail('could not diff against ' + mergeBase);
const untrackedFiles = git(['ls-files', '--others', '--exclude-standard']);
if (untrackedFiles === null) bail('could not list untracked files');
const untracked = untrackedFiles
  .split('\n')
  .filter(Boolean)
  .map((f) => {
    const d = git(['diff', '--no-index', '--unified=0', '/dev/null', f], { diffExit: true });
    if (d === null) bail('could not diff untracked file ' + f);
    return d;
  })
  .join('\n');
const diff = tracked + '\n' + untracked;

// Walk the diff. `---` and `+++` are file headers only between a file's `diff` line and its
// first `@@` hunk; inside a hunk every line is content. Both headers name the file, so a
// deletion (`+++ /dev/null`) keeps its name and a new file (`--- /dev/null`) is recorded as new.
const added = [];
const removed = [];
const deleted = [];
const created = new Set();
const pathOf = (s) => s.replace(/^[ab]\//, '').replace(/\t$/, '');
let file = '';
let oldFile = '';
let inHeader = false;
let oldLine = 0;
let newLine = 0;
for (const line of diff.split('\n')) {
  if (line.startsWith('diff ')) inHeader = true;
  else if (line.startsWith('@@')) {
    inHeader = false;
    const m = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(line);
    if (m) {
      oldLine = Number(m[1]);
      newLine = Number(m[2]);
    }
  } else if (inHeader) {
    if (line.startsWith('--- ')) oldFile = pathOf(line.slice(4));
    else if (line.startsWith('+++ ')) {
      const newFile = pathOf(line.slice(4));
      file = newFile === '/dev/null' ? oldFile : newFile;
      if (newFile === '/dev/null') deleted.push(file);
      if (oldFile === '/dev/null') created.add(file);
    }
  } else if (line.startsWith('+')) added.push({ file, line: newLine++, text: line.slice(1) });
  else if (line.startsWith('-')) removed.push({ file, oldPath: oldFile, line: oldLine++, text: line.slice(1) });
  else if (line.startsWith(' ')) {
    oldLine++;
    newLine++;
  }
}

const findings = [];
const flag = (rule, where) => findings.push({ rule, where });
const at = (l) => `${l.file}:${l.line}`;
const atBase = (l) => `${l.oldPath}:${l.line} (removed)`;

// ---- Which files each rule reads ---------------------------------------------------------

const SELF = 'scripts/floor-guard.mjs'; // holds every pattern below as text, so it is not scanned
const isConstraints = (f) => /(^|\/)CONSTRAINTS\.md$/.test(f);
const isRust = (f) => f.endsWith('.rs');
const isCode = (f) => f !== SELF && (/\.(rs|toml|sh|mjs|js|py|ya?ml|json)$/.test(f) || /(^|\/)Makefile$/.test(f));
const isManifest = (f) => /(^|\/)Cargo\.toml$/.test(f);
// The checkers' own configuration. The guard cannot tell whether an edit to one of these
// tightens or loosens, so any edit to one that already exists at the base is reported.
const BAR_FILES = [
  /^Makefile$/,
  /^clippy\.toml$/,
  /^deny\.toml$/,
  /^rustfmt\.toml$/,
  /^\.gitleaks\.toml$/,
  /^rust-toolchain\.toml$/,
  /^\.github\/workflows\//,
  /^\.claude\/settings\.json$/,
  /^scripts\/floor-guard\.mjs$/,
  /^scripts\/mutation-gate(-[^/]+)?\.mjs$/, // the gate, the modules it is split into and what its tests share
  /^scripts\/agent-hook\.sh$/,
  /^scripts\/ci-base\.sh$/,
  /^scripts\/ci-(bar-report|gitleaks|macos-paths|plan)\.sh$/, // steps of the CI workflow
  /^scripts\/warm-target\.mjs$/, // steps of the CI workflow too
  /^scripts\/test-changed\.mjs$/,
  /^scripts\/[^/]+\.test\.mjs$/,
];
const isBarFile = (f) => BAR_FILES.some((re) => re.test(f));

// ---- Patterns (the only stack-specific part) ---------------------------------------------

// A silenced checker: lint suppressions, formatter opt-outs, coverage exclusions.
const RUST_SUPPRESSIONS =
  /#!?\[\s*(allow|expect)\s*\(|cfg_attr\s*\([^\]]*\b(allow|expect)\s*\(|rustfmt\s*::\s*skip|coverage\s*\(\s*off\s*\)|cfg\s*\(\s*(not\s*\(\s*)?coverage/;
// A silenced secret scan.
const SECRET_SUPPRESSIONS = /gitleaks:allow/;
// Unfinished work standing where the implementation should be.
const STUBS = /\btodo!\s*\(|\bunimplemented!\s*\(|\bTODO\b|\bFIXME\b/;
// A test switched off.
const SKIPS = /#\[\s*ignore\b|\/\/\s*#\[\s*(\w+::)?test\b/;
// An absolute path into one person's home directory. It ties the code to one machine, and it
// is the mark of a file copied from a real session rather than written as a fixture.
const MACHINE_PATH = /\/Users\/[\w.-]+|\/home\/[\w.-]+|[A-Za-z]:\\+Users\\+[\w.-]+/;

// Code switched off by commenting it out: a line comment that reads as a statement or an item.
const DEAD_CODE = /^\s*\/\/\s*(let|fn|if|for|while|match|use|pub|impl|struct|enum|return|mod|const|static)\b.*[;{}]\s*$/;
// Past this a file holds several jobs, and anyone changing one of them has to read all of it.
const MAX_FILE_LINES = 500;

const TEST_ATTR = /#\[\s*(\w+::)*(test|rstest|test_case)\b/;
const ASSERTION = /\b(debug_)?assert\w*!/;
const FN_NAME = /\bfn\s+([A-Za-z_]\w*)/;
const LINT_ON = /"(warn|deny|forbid)"/;
const LINT_OFF = /"allow"/;

// ---- Added lines --------------------------------------------------------------------------

for (const l of added) {
  const { file: f, text } = l;
  if (isRust(f) && RUST_SUPPRESSIONS.test(text)) flag('silenced-checker', at(l));
  if (f !== SELF && !f.endsWith('.md') && SECRET_SUPPRESSIONS.test(text)) flag('silenced-checker', at(l));
  if (/(^|\/)\.gitleaksignore$/.test(f) && text.trim() !== '') flag('silenced-checker', at(l));
  if (isCode(f) && STUBS.test(text)) flag('unfinished-work', at(l));
  if (isRust(f) && SKIPS.test(text)) flag('test-made-easier', at(l));
  else if (isRust(f) && DEAD_CODE.test(text)) flag('commented-out-code', at(l));
  if (f !== SELF && MACHINE_PATH.test(text)) flag('machine-path', at(l));
  if (isConstraints(f) && /^\| *(W|E)\d+ *\|/.test(text)) flag('new-exception', at(l));
  if (isManifest(f) && !created.has(f) && LINT_OFF.test(text)) flag('lint-switched-off', at(l));
}

// ---- Lint levels removed from Cargo.toml ---------------------------------------------------

const lintKey = (t) => t.split('=')[0].trim();
for (const r of removed) {
  if (!isManifest(r.file) || !LINT_ON.test(r.text)) continue;
  const still = added.some((a) => a.file === r.file && lintKey(a.text) === lintKey(r.text) && LINT_ON.test(a.text));
  if (!still) flag('lint-switched-off', atBase(r));
}

// ---- New dependencies ----------------------------------------------------------------------

// Cargo reads the manifests, because only cargo knows what they declare: a hand-written
// TOML reader was fooled by comments and strings that looked like `path = ...`
// (docs/decisions/0010). Each package, keyed by its manifest's path in the repository, maps to
// its dependencies, keyed by everything that tells one from another. Null means cargo failed.
const metadata = (root) => {
  const run = spawnSync(
    'cargo',
    ['metadata', '--no-deps', '--format-version', '1', '--offline', '--manifest-path', join(root, 'Cargo.toml')],
    { cwd: root, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 },
  );
  try {
    const packages = run.status === 0 ? JSON.parse(run.stdout).packages : null;
    return Array.isArray(packages) ? packages : null;
  } catch {
    return null;
  }
};
const realOrNull = (p) => {
  try {
    return realpathSync(p);
  } catch {
    return null;
  }
};
const dependencies = (root) => {
  const packages = metadata(root);
  if (!packages) return null;
  const inRoot = (p) => (p == null ? null : relative(root, p));
  return new Map(
    packages.map((p) => [
      inRoot(p.manifest_path),
      new Map(
        p.dependencies.map((d) => {
          // A link inside the repository can lead out of it, so the real path decides; one that
          // does not resolve counts as outside.
          const real = d.path == null ? null : realOrNull(d.path);
          const path = inRoot(real ?? d.path);
          // Only a path inside the repository is the workspace's own code, checked like the rest.
          const own = d.source == null && real !== null && path !== '..' && !path.startsWith('../') && !isAbsolute(path);
          const key = JSON.stringify([d.name, d.rename, d.kind, d.target, d.source, path]);
          return [key, { name: d.rename ? `${d.name} (as ${d.rename})` : d.name, own }];
        }),
      ),
    ]),
  );
};
// The base tree is unpacked from git rather than checked out, so nothing is left in the
// repository's git state if the guard is stopped part way.
const baseDependencies = () => {
  const dir = mkdtempSync(join(tmpdir(), 'floor-guard-base-'));
  try {
    const tar = execFileSync('git', ['archive', '--format=tar', mergeBase], { maxBuffer: 1024 * 1024 * 1024 });
    execFileSync('tar', ['-x', '-C', dir], { input: tar, stdio: ['pipe', 'ignore', 'ignore'] });
    return dependencies(realpathSync(dir));
  } catch {
    return null;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
};
const readNow = (f) => {
  try {
    return readFileSync(f, 'utf8');
  } catch {
    return null;
  }
};
const changedFiles = new Set([...added, ...removed].map((l) => l.file));
const manifests = [...changedFiles].filter((f) => isManifest(f) && !deleted.includes(f));
if (manifests.length > 0) {
  const now = dependencies(realpathSync(top));
  const before = now && baseDependencies();
  // A manifest cargo cannot read could declare anything, so it is reported, never passed over.
  if (!now || !before) for (const f of manifests) flag('dependency-added', `${f}: dependencies unknown, cargo metadata failed`);
  else {
    for (const [manifest, deps] of now) {
      const had = before.get(manifest) ?? new Map();
      for (const [key, d] of deps) if (!d.own && !had.has(key)) flag('dependency-added', `${manifest}: ${d.name}`);
    }
  }
}

// `[patch]`, `[replace]` and cargo configuration do not show in the manifests' metadata. CI
// builds with --locked, so every crate that is built is in Cargo.lock: a package new there
// that is not a workspace member is reported, wherever it comes from.
const lockPackages = (text) => {
  const pkgs = [];
  for (const block of text.split(/^\[\[package\]\][ \t]*$/m).slice(1)) {
    const field = (k) => new RegExp(`^${k} = "([^"]*)"$`, 'm').exec(block)?.[1];
    if (!field('name') || !field('version')) return null;
    pkgs.push(`${field('name')} ${field('version')}${field('source') ? ' from ' + field('source') : ' (path)'}`);
  }
  return pkgs;
};
if (changedFiles.has('Cargo.lock')) {
  const text = readNow('Cargo.lock');
  const now = text === null ? null : lockPackages(text);
  const members = now && metadata(realpathSync(top))?.map((p) => `${p.name} ${p.version} (path)`);
  const had = new Set(lockPackages(git(['show', `${mergeBase}:Cargo.lock`]) ?? '') ?? []);
  if (text === null) flag('dependency-added', 'Cargo.lock: deleted');
  else if (!now) flag('dependency-added', 'Cargo.lock: unreadable');
  else if (!members) flag('dependency-added', 'Cargo.lock: dependencies unknown, cargo metadata failed');
  else for (const p of now) if (!had.has(p) && !members.includes(p)) flag('dependency-added', 'Cargo.lock: ' + p);
}

// ---- File size -----------------------------------------------------------------------------

for (const f of changedFiles) {
  if (!isRust(f) || deleted.includes(f)) continue;
  const text = readNow(f);
  if (text === null) continue;
  const lines = text.split('\n').length - (text.endsWith('\n') ? 1 : 0);
  if (lines > MAX_FILE_LINES) flag('file-too-long', `${f}: ${lines} lines, the limit is ${MAX_FILE_LINES}`);
}

// ---- The checkers' own configuration -------------------------------------------------------

const touched = new Set([...added, ...removed].map((l) => l.file));
// Cargo configuration can swap where crates come from, so a new one is reported as well.
const isCargoConfig = (f) => /(^|\/)\.cargo\/config(\.toml)?$/.test(f);
for (const f of touched) if ((isBarFile(f) && !created.has(f)) || isCargoConfig(f)) flag('check-config-changed', f);
for (const f of deleted) if (isBarFile(f) || isConstraints(f)) flag('check-config-deleted', `${f} (file deleted)`);

// ---- Tests made easier ---------------------------------------------------------------------

// Rust unit tests live beside the code, so every .rs file is read. A file loses a test when it
// has fewer test attributes after the change than before, unless functions of the same names
// were added in another file (a move). The same count is kept for assertions.
const count = (lines, f, re) => lines.filter((l) => l.file === f && re.test(l.text)).length;
const namesIn = (lines, pick) => lines.filter(pick).map((l) => FN_NAME.exec(l.text)?.[1]).filter(Boolean);
const rustFiles = [...touched].filter(isRust);
for (const f of rustFiles) {
  const lostTests = count(removed, f, TEST_ATTR) - count(added, f, TEST_ATTR);
  const lostAsserts = count(removed, f, ASSERTION) - count(added, f, ASSERTION);
  if (lostTests <= 0 && lostAsserts <= 0) continue;
  const gone = namesIn(removed, (l) => l.file === f);
  const elsewhere = new Set(namesIn(added, (l) => l.file !== f));
  const moved = gone.filter((n) => elsewhere.has(n)).length;
  if (lostTests > 0 && moved >= lostTests) continue; // the tests moved, and their assertions with them
  const where = deleted.includes(f) ? `${f} (file deleted)` : f;
  if (lostTests > 0) flag('test-removed', `${where}: ${lostTests} fewer test(s)`);
  else flag('assertion-removed', `${where}: ${lostAsserts} fewer assertion(s)`);
}

// ---- CONSTRAINTS.md weakened ---------------------------------------------------------------

// A rule is a floor bullet or a table row, identified by the bullet's text before its first
// colon or by the row's first cell. Each number carries a direction read from the words around
// it: a minimum (>=, at least, must not fall) is loosened by going down, a maximum (<=, at
// most, under, must not grow) by going up. A number whose direction cannot be read is reported
// whenever it changes, because staying quiet is the wrong default.
const ruleKey = (t) => {
  const s = t.trim();
  if (s.startsWith('|')) return s.split('|').map((c) => c.trim()).filter(Boolean)[0] ?? '';
  if (/^[-*] /.test(s)) return s.slice(2).split(':')[0].trim();
  return null; // prose, headings, dates: not a rule
};
const isException = (t) => /^\| *(W|E)\d+ *\|/.test(t.trim());
const MIN_BEFORE = /(>=|>|≥|at least|minimum|\bmin\b|no less than|not fall|not drop|fail-under)\s*$/;
const MAX_BEFORE = /(<=|<|≤|at most|maximum|\bmax\b|no more than|under|below|not grow|not exceed)\s*$/;
const MIN_AFTER = /^\s*\S*\s*(?:\|\s*)?(or more|or higher|must not fall|must not drop)/;
const MAX_AFTER = /^\s*\S*\s*(?:\|\s*)?(or less|or lower|must not grow|must not exceed)/;
const thresholds = (t) => {
  const out = [];
  const re = /\d+(?:\.\d+)?/g;
  let m;
  while ((m = re.exec(t))) {
    const before = t.slice(Math.max(0, m.index - 24), m.index).toLowerCase();
    const after = t.slice(m.index + m[0].length, m.index + m[0].length + 40).toLowerCase();
    const dir =
      MIN_BEFORE.test(before) || MIN_AFTER.test(after) ? 'min' : MAX_BEFORE.test(before) || MAX_AFTER.test(after) ? 'max' : null;
    out.push({ n: Number(m[0]), dir });
  }
  return out;
};
const removedRules = removed.filter((l) => isConstraints(l.file) && ruleKey(l.text) !== null);
const addedRules = added.filter((l) => isConstraints(l.file) && ruleKey(l.text) !== null);
for (const r of removedRules) {
  const a = addedRules.find((x) => ruleKey(x.text) === ruleKey(r.text));
  if (!a) {
    if (!isException(r.text)) flag('rule-removed', atBase(r)); // dropping an exception tightens: silent
    continue;
  }
  const before = thresholds(r.text);
  const after = thresholds(a.text);
  let verdict = null;
  for (const dir of ['min', 'max', null]) {
    const was = before.filter((x) => x.dir === dir);
    const now = after.filter((x) => x.dir === dir);
    was.forEach((b, i) => {
      const n = now[i];
      if (verdict) return;
      if (!n) verdict = 'threshold-removed';
      else if (n.n === b.n) return;
      else if (dir === 'min' ? n.n < b.n : dir === 'max' ? n.n > b.n : true) {
        verdict = dir ? 'threshold-loosened' : 'threshold-changed';
      }
    });
  }
  if (verdict) flag(verdict, `${atBase(r)} -> ${at(a)}`);
}

// ---- Report --------------------------------------------------------------------------------

const BAR_RULES = new Set([
  'new-exception',
  'dependency-added',
  'lint-switched-off',
  'check-config-changed',
  'check-config-deleted',
  'rule-removed',
  'threshold-removed',
  'threshold-loosened',
  'threshold-changed',
]);
const bar = findings.filter((f) => BAR_RULES.has(f.rule));
const code = findings.filter((f) => !BAR_RULES.has(f.rule));
const has = (rule) => findings.some((f) => f.rule === rule);

if (findings.length === 0) {
  console.log('floor-guard: clean');
  process.exit(0);
}
if (code.length > 0) {
  console.error('floor-guard: ' + code.length + ' floor violation(s). Fix the code:');
  for (const f of code) console.error(`  [${f.rule}] ${f.where}`);
}
if (bar.length > 0) {
  console.error('floor-guard: BAR CHANGED. ' + bar.length + ' change(s) to the bar itself, for the repository owner to approve:');
  for (const f of bar) console.error(`  [${f.rule}] ${f.where}`);
  if (has('rule-removed')) {
    console.error("  (rule-removed can also mean a rule's label changed: rename a rule in one change and alter its numbers in another.)");
  }
  if (has('threshold-removed')) {
    console.error('  (threshold-removed can also mean a number gained or lost its direction words, such as ">= 80%" becoming "80%".)');
  }
  if (has('dependency-added')) {
    console.error('  (A new dependency is permanent weight and one more party to trust. The owner approves each one.)');
  }
  if (has('check-config-changed')) {
    console.error('  (The guard cannot tell tightening from loosening in a configuration file, so every edit to one is reported.)');
  }
}
console.error('\nSee "Changing the bar" in CONSTRAINTS.md.');
process.exit(code.length > 0 || !reportBarOnly ? 1 : 0);
