// Tests for how mutation-gate.mjs has a mutant's tests run: nextest or cargo test, and the order
// it gives nextest. Each runs the script in a throwaway git repository with a stand-in cargo, so
// nothing here reads this repository or cargo.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { PER_TEST_LIMIT, repo, run } from './mutation-gate-test-support.mjs';

// A stand-in cargo that records its arguments and finds no mutants; returns how the tests ran.
const testToolOf = (files) => {
  const dir = repo();
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
  const bin = join(dir, 'bin');
  mkdirSync(bin);
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\necho "$@" > "${dir}/args"\n`, { mode: 0o755 });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}` });
  assert.equal(r.status, 0, r.stderr);
  return { tool: /--test-tool (\S+)/.exec(readFileSync(join(dir, 'args'), 'utf8'))?.[1], stdout: r.stdout };
};

test('the tests run under nextest when no doc comment can hold a doctest', () => {
  const plain = [
    '//! A module.',
    '/// A function; ```code``` would be a fence, and so are the lines below if they were doc.',
    '// ```',
    '//// ```',
    '/// a paragraph',
    '///     with a deeper line that continues it',
    'fn f() { let _ = "src/**/x"; }',
  ].join('\n');
  const { tool, stdout } = testToolOf({ 'new.rs': '/// One.\nfn f() {}\n', 'other.rs': plain.replace('```code```', 'code') });
  assert.equal(tool, 'nextest');
  assert.doesNotMatch(stdout, /doctest/);
});

test('an attribute that only asks whether rustdoc is building adds no doctest', () => {
  const conditions = {
    cfg: '#[cfg(doc)]\nuse crate::Thing;\n',
    negated: '#![cfg(not(doc))]\n',
    'cfg_attr that adds no doc text': '#[cfg_attr(doc, allow(dead_code))]\nfn f() {}\n',
  };
  for (const [name, text] of Object.entries(conditions)) {
    assert.equal(testToolOf({ 'lib.rs': text }).tool, 'nextest', name);
  }
});

test('a doc comment that may hold a doctest keeps the tests under cargo test', () => {
  const doctests = {
    fenced: '/// x\n/// ```\n/// assert!(true);\n/// ```\nfn f() {}\n',
    tilde: '//! ~~~\n//! 1;\n//! ~~~\n',
    indented: '/// x\n///\n///     assert!(true);\nfn f() {}\n',
    'indented first': '///     assert!(true);\nfn f() {}\n',
    attribute: '#![doc = include_str!("README.md")]\n',
    'conditional attribute': '#[cfg_attr(doc, doc = include_str!("README.md"))]\nfn f() {}\n',
    'conditional attribute over several lines': '#[cfg_attr(\n    doc,\n    doc = include_str!("README.md")\n)]\nfn f() {}\n',
    'attribute list': '#[doc(alias = "g")]\nfn f() {}\n',
    'block comment': '/** x */\nfn f() {}\n',
    'block comment, opened alone': '/**\n x\n */\nfn f() {}\n',
    'inner block comment': '/*! x */\n',
  };
  for (const [name, text] of Object.entries(doctests)) {
    const { tool, stdout } = testToolOf({ 'new.rs': 'fn g() {}\n', 'lib.rs': text });
    assert.equal(tool, 'cargo', name);
    assert.match(stdout, /may hold a doctest, which nextest would not run; testing with cargo test/, name);
  }
});

// Runs the gate on a change that writes `files` over the `committed` ones, with a stand-in cargo;
// returns its arguments and the ordering it wrote.
const orderOf = (files, committed = {}) => {
  const dir = repo();
  const write = (tree) => {
    for (const [name, text] of Object.entries(tree)) {
      mkdirSync(dirname(join(dir, name)), { recursive: true });
      writeFileSync(join(dir, name), text);
    }
  };
  write(committed);
  execFileSync('git', ['add', '-A'], { cwd: dir });
  execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '--allow-empty', '-m', 'tree'], { cwd: dir });
  write(files);
  const bin = mkdtempSync(join(tmpdir(), 'order-cargo-'));
  writeFileSync(join(bin, 'cargo'), `#!/bin/sh\necho "$@" > "${bin}/args"\n`, { mode: 0o755 });
  const r = run(dir, { PATH: `${bin}:${process.env.PATH}` });
  assert.equal(r.status, 0, r.stderr);
  const config = join(dir, 'target/mutants-nextest.toml');
  return { args: readFileSync(join(bin, 'args'), 'utf8'), config: existsSync(config) ? readFileSync(config, 'utf8') : null };
};

test('nextest runs the tests of the changed modules first, then those of their top modules', () => {
  const { args, config } = orderOf({
    'crates/a/src/world/snow/wind.rs': 'fn f() {}\n',
    'crates/a/src/world/mod.rs': 'fn f() {}\n',
    'crates/b/src/ui.rs': 'fn f() {}\n',
    'crates/a/src/main.rs': 'fn f() {}\n',
    'crates/a/tests/it.rs': 'fn f() {}\n',
    'crates/a/tests/data/anim/drifting-snow.txt': '1\n',
    'crates/a/tests/data/other.txt': '1\n',
  });
  assert.equal(
    config,
    PER_TEST_LIMIT +
      "[[profile.default.overrides]]\nfilter = 'test(/^(gallery::pins::drifting_snow)$/)'\npriority = 100\n" +
      "[[profile.default.overrides]]\nfilter = 'test(/^(ui|world|world::snow::wind)::/)'\npriority = 90\n" +
      "[[profile.default.overrides]]\nfilter = 'test(/^(ui|world)::/)'\npriority = 50\n",
  );
  assert.match(args, /--cargo-test-arg=--tool-config-file=ccworld-gate:\/\S*target\/mutants-nextest\.toml .*-- --locked/);
});

test('a change outside any module keeps the order and still limits each test', () => {
  const { args, config } = orderOf({ 'crates/a/src/lib.rs': 'fn f() {}\n', 'crates/a/tests/it.rs': 'fn f() {}\n' });
  assert.equal(config, PER_TEST_LIMIT);
  assert.match(args, /--test-tool nextest .*--cargo-test-arg=--tool-config-file=ccworld-gate:\/\S*target\/mutants-nextest\.toml .*-- --locked/);
});

const override = (filter, priority) => `[[profile.default.overrides]]\nfilter = '${filter}'\npriority = ${priority}\n`;
const UNTESTED = { 'crates/a/src/gallery/sheet_sources.rs': 'pub fn sources() {}\n' };
const SHEETS = { 'crates/a/src/gallery/sheets.rs': 'use super::sheet_sources::sources;\n' };

test('the modules that import a changed file with no tests of its own run before the changed modules', () => {
  const { config } = orderOf(
    { ...UNTESTED, 'crates/a/tests/data/anim/snow.txt': '1\n' },
    {
      ...SHEETS,
      'crates/a/src/ui/index.rs': 'pub(crate) use crate::gallery::{\n    Entry, // kept\n    sheet_sources::{self, sources as of},\n};\n',
      'crates/a/src/gallery/sheets/page.rs': 'use super::super::sheet_sources::*;\n',
      'crates/a/src/gallery.rs': 'mod sheet_sources;\nuse self::sheet_sources::sources;\n',
      'crates/a/src/gallery/only_declares.rs': 'mod sheet_sources;\n// use super::sheet_sources::sources;\n',
      'crates/a/src/gallery/namesake.rs': 'use crate::sheet_sources::sources;\nuse super::sheet_sources_more::x;\n',
      'crates/a/src/lib.rs': 'use gallery::sheet_sources::sources;\n',
      'crates/b/src/gallery/other.rs': 'use super::sheet_sources::sources;\n',
    },
  );
  assert.equal(
    config,
    PER_TEST_LIMIT +
      override('test(/^(gallery::pins::snow)$/)', 100) +
      override('test(/^(gallery::sheets|gallery::sheets::page|gallery::tests|ui::index)::/)', 95) +
      override('test(/^(gallery::sheet_sources)::/)', 90) +
      override('test(/^(gallery)::/)', 50),
  );
});

test('a changed file with tests of its own lifts no importer', () => {
  const own = {
    inline: '#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n',
    'in another file': '#[cfg(test)]\nmod tests;\n',
    'of another name': 'mod snow_tests;\n',
  };
  for (const [name, text] of Object.entries(own)) {
    const { config } = orderOf({ 'crates/a/src/gallery/sheet_sources.rs': text }, SHEETS);
    assert.doesNotMatch(config, /priority = 95/, name);
  }
  // A helper for tests is not a test.
  const helper = orderOf({ 'crates/a/src/gallery/sheet_sources.rs': '#[cfg(test)]\nfn fixture() {}\n' }, SHEETS);
  assert.match(helper.config, /priority = 95/);
});

// A nextest override changes how the tests its filter names are run, here when, and never which
// tests run: that is `default-filter` or the filters on the command line.
test('lifting the importers reorders the tests and leaves the same set to run', () => {
  const without = orderOf(UNTESTED, { 'crates/a/src/gallery/sheets.rs': 'fn f() {}\n' });
  const lifted = orderOf(UNTESTED, SHEETS);
  const command = ({ args }) => args.replace(/ccworld-gate:\S+/, 'ccworld-gate:config');
  assert.equal(command(lifted), command(without));
  assert.doesNotMatch(lifted.args, / -E | --filterset| --run-ignored| --skip/);
  const added = override('test(/^(gallery::sheets)::/)', 95);
  assert.ok(lifted.config.includes(added));
  assert.equal(lifted.config.replace(added, ''), without.config);
  const [limit, ...overrides] = lifted.config.split('[[profile.default.overrides]]\n');
  assert.equal(limit, PER_TEST_LIMIT);
  for (const block of overrides) assert.match(block, /^filter = '[^'\n]+'\npriority = \d+\n$/);
});

test('tests under cargo test get no nextest config', () => {
  const { args, config } = orderOf({ 'crates/a/src/world.rs': '/// ```\n/// 1;\n/// ```\nfn f() {}\n' });
  assert.equal(config, null);
  assert.match(args, /--test-tool cargo /);
  assert.doesNotMatch(args, /tool-config-file/);
});
