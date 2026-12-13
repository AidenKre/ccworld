// mutation-gate-order.mjs: how a mutant's tests are run: under nextest or cargo test, and under
// nextest in which order and with what limit on each. It must not know about shard records, scores
// or what a run of the tests found, and it changes when a test runs, never which tests do.

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { git } from './mutation-gate-common.mjs';

// Whether any of `files` may give rustdoc a doctest: a code block in a doc comment (fenced, or
// indented after a blank doc line), a block doc comment or a doc attribute (which can include
// a Markdown file). A condition such as `#[cfg(doc)]` adds no doc text and does not count.
// It errs towards yes, which only costs speed; a doctest it missed would silently go untested.
const mayHoldDoctests = (files) => {
  if (files === null) return true;
  for (const file of files.split('\n').filter(Boolean)) {
    let text;
    try {
      text = readFileSync(file, 'utf8');
    } catch {
      return true;
    }
    let afterBlank = true;
    for (const line of text.split('\n')) {
      if (/#!?\[.*\bdoc\s*[=(]|^\s*doc\s*=|\/\*\*[^*/]|\/\*\*$|\/\*!/.test(line)) return true;
      const doc = /^\s*\/\/[/!](?!\/)(.*)$/.exec(line);
      if (!doc) {
        afterBlank = true;
        continue;
      }
      const content = doc[1].replace(/^ /, '');
      if (/```|~~~/.test(content) || (afterBlank && /^( {4}|\t)/.test(content))) return true;
      afterBlank = content.trim() === '';
    }
  }
  return false;
};

// The tests run under nextest (docs/decisions/0087): a caught mutant stops at its first failing
// test instead of finishing that test binary, and every binary's tests share one pool of threads.
// nextest runs no doctests, so a tree that may hold one is tested with cargo test, as before.
export const chooseTestTool = () => {
  const tool = mayHoldDoctests(git(['ls-files', '-co', '--exclude-standard', '--', '*.rs'])) ? 'cargo' : 'nextest';
  if (tool === 'cargo') console.log('mutation-gate: a doc comment may hold a doctest, which nextest would not run; testing with cargo test');
  return tool;
};
// The module a file is, as segments from its crate's src/; null for a crate root.
const moduleOf = (path) => {
  const parts = path.replace(/\.rs$/, '').replace(/\/mod$/, '').split('/');
  return ['lib', 'main'].includes(parts[0]) || !parts.every((p) => /^\w+$/.test(p)) ? null : parts;
};
// A file's text without line comments; empty for one that is gone.
const code = (file) => {
  try {
    return readFileSync(file, 'utf8').replace(/\/\/.*$/gm, '');
  } catch {
    return '';
  }
};
// Every path the `use` statements of `text` name, braces opened: `super::{a::B, c}` names
// super::a::B and super::c.
const usedPaths = (text) => {
  const paths = [];
  for (const [, tree] of text.matchAll(/^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?use\s+([^;]+);/gm)) {
    const outer = [''];
    let path = '';
    for (const token of tree.replace(/\s+as\s+\w+/g, '').replace(/\s+/g, '').match(/[{},]|[^{},]+/g) ?? []) {
      if (token === '{') outer.push(outer.at(-1) + path);
      else if (token !== ',' && token !== '}') {
        path = token;
        continue;
      } else if (path) paths.push(outer.at(-1) + path);
      if (token === '}') outer.pop();
      path = '';
    }
    if (path) paths.push(path);
  }
  return paths;
};
// A used path as segments from the crate root, read in the module `from`.
const fromRoot = (path, from) => {
  const parts = path.split('::');
  if (parts[0] === 'crate') return parts.slice(1);
  let up = 0;
  while (parts[up] === 'super') up++;
  return [...from.slice(0, from.length - up), ...parts.slice(parts[0] === 'self' ? 1 : up)];
};
const OWN_TESTS = /#\[\s*(?:\w+::)*test\b|^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w*tests\b/m;
// The test filters of the modules that import a changed file without tests of its own: only
// another module's tests can notice a break in it (gallery/sheet_sources.rs is tested by
// gallery::sheets alone). A module that holds the file gives only its `tests`, because all of it
// would run ahead of the other changed modules. A path named outside a `use` is not seen, and
// `super` in an inline module is read one level too high; either costs only speed.
const importerTests = (changed) =>
  changed
    .filter(({ file }) => !OWN_TESTS.test(code(file)))
    .flatMap(({ src, parts }) =>
      (git(['ls-files', '-co', '--exclude-standard', '--', `${src}*.rs`]) ?? '').split('\n').flatMap((file) => {
        const from = file === '' ? null : moduleOf(file.slice(src.length));
        if (!from || from.join('::') === parts.join('::')) return [];
        const imports = usedPaths(code(file)).some((path) => {
          const used = fromRoot(path, from);
          return parts.every((p, i) => used[i] === p);
        });
        if (!imports) return [];
        const holds = from.every((p, i) => parts[i] === p);
        return [(holds ? [...from, 'tests'] : from).join('::')];
      }),
    );
// Under nextest the tests likeliest to notice run first: the picture test of each gallery entry whose
// pins the change moved, then the tests of the modules that import a changed file with none of its
// own, then the tests of each changed file's module, then those of its top module, then the rest.
// A caught mutant stops at its first failing test, and in name order the tests of a late module such
// as `world` ran only after nearly all the others. The order is all that changes: a mutant that
// survives still runs every test (docs/decisions/0113 and 0131).
// The config also ends a test still running after 4 periods of 30 s, and nextest counts that as a
// failure: a mutant that makes one test loop or wait forever is caught in two minutes instead of
// holding its shard until the whole run times out. The limit is about ten times the longest test.
// A tool config file ranks below a .config/nextest.toml in the tree, so it overrides nothing there.
const PER_TEST_LIMIT = '[profile.default]\nslow-timeout = { period = "30s", terminate-after = 4 }\n';
// The flags that hand nextest that order and limit for the change `diff` from `mergeBase`; writes
// the config they name to target/mutants-nextest.toml.
export const toolConfig = ({ diff, mergeBase }) => {
  const files = [...diff.matchAll(/^\+\+\+ b\/((?:\S*?\/)?src\/)(\S+\.rs)$/gm)]
    .map(([, src, path]) => ({ src, file: src + path, parts: moduleOf(path) }))
    .filter(({ parts }) => parts);
  const changed = files.map(({ parts }) => parts);
  const pins = ['diff', '--name-only', mergeBase, '--', '*/tests/data/anim/*.txt'];
  const moved = [pins, ['ls-files', '--others', '--exclude-standard', '--', '*/tests/data/anim/*.txt']]
    .flatMap((args) => (git(args) ?? '').split('\n'))
    .map((f) => /([a-z0-9-]+)\.txt$/.exec(f)?.[1].replaceAll('-', '_'))
    .filter(Boolean);
  const tier = (names, end, priority) =>
    names.length === 0
      ? ''
      : `[[profile.default.overrides]]\nfilter = 'test(/^(${[...new Set(names)].sort().join('|')})${end}/)'\npriority = ${priority}\n`;
  const config =
    PER_TEST_LIMIT +
    tier(moved.map((n) => `gallery::pins::${n}`), '$', 100) +
    tier(importerTests(files), '::', 95) +
    tier(changed.map((p) => p.join('::')), '::', 90) +
    tier(changed.map((p) => p[0]), '::', 50);
  mkdirSync('target', { recursive: true });
  const file = resolve('target/mutants-nextest.toml');
  writeFileSync(file, config);
  return [`--tool-config-file=ccworld-gate:${file}`];
};
