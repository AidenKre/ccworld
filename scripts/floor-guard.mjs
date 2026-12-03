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
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { posix } from 'node:path';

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
  /^scripts\/mutation-gate\.mjs$/,
  /^scripts\/agent-hook\.sh$/,
  /^scripts\/ci-base\.sh$/,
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

// Every crate named in a manifest's dependency tables, whichever way it is written:
// `name = ...` under `[dependencies]`, or a `[dependencies.name]` table of its own. Each name
// maps to the text that specifies it, which tells a path or workspace crate from the rest.
const dependencies = (toml) => {
  const deps = new Map();
  let inTable = false;
  let own = null;
  for (const raw of toml.split('\n')) {
    // A comment could otherwise make a crates.io crate read as a path: cut at the first `#`
    // outside a quoted string.
    const line = /^(?:[^#"']|"(?:[^"\\]|\\.)*"|'[^']*')*/.exec(raw)[0].trim();
    const section = /^\[+([^\]]+)\]+/.exec(line);
    if (section) {
      const name = section[1].trim();
      own = /(^|\.)(dev-|build-)?dependencies\.([^.]+)$/.exec(name)?.[3].replace(/["']/g, '') ?? null;
      if (own) deps.set(own, '');
      inTable = /(^|\.)(dev-|build-)?dependencies$/.test(name);
      continue;
    }
    const key = inTable ? /^([A-Za-z0-9_-]+|"[^"]+")\s*[=.]/.exec(line) : null;
    const name = own ?? key?.[1].replace(/"/g, '');
    if (name) deps.set(name, (deps.get(name) ?? '') + ' ' + (own ? line : line.slice(key[0].length - 1)));
  }
  return deps;
};
// The workspace's own crates are code in this repository, held to the same checks as any
// other change: a path that stays inside the repository, or `workspace = true` naming one.
const pathInRepo = (manifest, spec) => {
  const m = /(?:^|[\s{,.])path\s*=\s*(?:"([^"]+)"|'([^']+)')/.exec(spec);
  const p = m?.[1] ?? m?.[2];
  if (p === undefined || p.startsWith('/')) return false;
  const resolved = posix.normalize(posix.join(posix.dirname(manifest), p));
  return resolved !== '..' && !resolved.startsWith('../');
};
const readNow = (f) => {
  try {
    return readFileSync(f, 'utf8');
  } catch {
    return null;
  }
};
const workspaceDeps = dependencies(readNow('Cargo.toml') ?? '');
const isOwnCrate = (manifest, name, spec) =>
  pathInRepo(manifest, spec) ||
  (/(?:^|[\s{,.])workspace\s*=\s*true/.test(spec) && workspaceDeps.has(name) && pathInRepo('Cargo.toml', workspaceDeps.get(name)));
const changedFiles = new Set([...added, ...removed].map((l) => l.file));
for (const f of changedFiles) {
  if (!isManifest(f) || created.has(f) || deleted.includes(f)) continue;
  const before = git(['show', `${mergeBase}:${f}`]);
  const now = readNow(f);
  if (before === null || now === null) bail('could not read ' + f + ' to compare its dependencies');
  const had = dependencies(before);
  for (const [name, spec] of dependencies(now)) {
    if (!had.has(name) && !isOwnCrate(f, name, spec)) flag('dependency-added', `${f}: ${name}`);
  }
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
for (const f of touched) if (isBarFile(f) && !created.has(f)) flag('check-config-changed', f);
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
