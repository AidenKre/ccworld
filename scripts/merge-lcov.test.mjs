import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const script = fileURLToPath(new URL('./merge-lcov.mjs', import.meta.url));

// One source file with a function and two lines, with the given calls and executions.
const report = (calls, first, second, { file = '/w/a.rs', extra = '' } = {}) =>
  `SF:${file}\nFN:1,a::f\nFNDA:${calls},a::f\nFNF:1\nFNH:${calls ? 1 : 0}\nDA:1,${first}\nDA:2,${second}\n${extra}BRF:0\nBRH:0\nLF:2\nLH:0\nend_of_record\n`;

const merge = (files) => {
  const dir = mkdtempSync(join(tmpdir(), 'merge-lcov-'));
  for (const [name, body] of Object.entries(files)) writeFileSync(join(dir, name), body);
  const out = join(dir, 'merged');
  const run = spawnSync(process.execPath, [script, dir, out], { encoding: 'utf8' });
  return { status: run.status, stdout: run.stdout, stderr: run.stderr, merged: existsSync(out) ? readFileSync(out, 'utf8') : null };
};

test('adds up lines and calls, and counts a line covered when any part ran it', () => {
  const run = merge({ 'lcov-1-of-2.info': report(0, 0, 0), 'lcov-2-of-2.info': report(3, 4, 0) });
  assert.equal(run.status, 0, run.stderr);
  assert.equal(run.merged, 'SF:/w/a.rs\nFN:1,a::f\nFNDA:3,a::f\nFNF:1\nFNH:1\nDA:1,4\nDA:2,0\nLF:2\nLH:1\nend_of_record\n');
  assert.match(run.stdout, /2 parts, 1 files, 1 of 2 lines covered/);
});

test('sums the same line over every part', () => {
  const run = merge({ 'lcov-1-of-3.info': report(1, 1, 0), 'lcov-2-of-3.info': report(1, 2, 0), 'lcov-3-of-3.info': report(1, 4, 5) });
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.merged, /FNDA:3,a::f\n/);
  assert.match(run.merged, /DA:1,7\nDA:2,5\nLF:2\nLH:2\n/);
});

for (const [name, files, message] of [
  ['a missing part', { 'lcov-1-of-3.info': report(1, 1, 1), 'lcov-3-of-3.info': report(1, 1, 1) }, /part 2 of 3 is missing/],
  ['no parts', {}, /no coverage parts/],
  ['parts of different splits', { 'lcov-1-of-2.info': report(1, 1, 1), 'lcov-2-of-3.info': report(1, 1, 1) }, /disagree on how many/],
  ['a stray report', { 'lcov-1-of-1.info': report(1, 1, 1), 'lcov.info': report(1, 1, 1) }, /not a coverage part/],
  ['an empty part', { 'lcov-1-of-1.info': '' }, /measured no source file/],
  ['a part cut off', { 'lcov-1-of-1.info': 'SF:/w/a.rs\nDA:1,1\n' }, /cut off/],
  ['an unknown record', { 'lcov-1-of-1.info': report(1, 1, 1, { extra: 'BRDA:1,0,0,1\n' }) }, /cannot merge "BRDA/],
  ['a different file', { 'lcov-1-of-2.info': report(1, 1, 1), 'lcov-2-of-2.info': report(1, 1, 1, { file: '/w/b.rs' }) }, /same code/],
  ['an extra file', { 'lcov-1-of-2.info': report(1, 1, 1), 'lcov-2-of-2.info': report(1, 1, 1) + report(1, 1, 1, { file: '/w/b.rs' }) }, /same code/],
  ['an extra line', { 'lcov-1-of-2.info': report(1, 1, 1), 'lcov-2-of-2.info': report(1, 1, 1, { extra: 'DA:3,1\n' }) }, /same code/],
  ['a different line', { 'lcov-1-of-2.info': report(1, 1, 1), 'lcov-2-of-2.info': report(1, 1, 1).replace('DA:2,', 'DA:3,') }, /line 3 of/],
  ['an extra function', { 'lcov-1-of-2.info': report(1, 1, 1), 'lcov-2-of-2.info': report(1, 1, 1, { extra: 'FN:2,a::g\n' }) }, /functions of/],
  ['a different function', { 'lcov-1-of-2.info': report(1, 1, 1), 'lcov-2-of-2.info': report(1, 1, 1).replaceAll('a::f', 'a::g') }, /function a::g/],
]) {
  test(`refuses ${name}`, () => {
    const run = merge(files);
    assert.equal(run.status, 2, run.stdout);
    assert.match(run.stderr, message);
    assert.equal(run.merged, null);
  });
}
