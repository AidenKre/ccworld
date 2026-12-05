// Tests for bar-notice.mjs: the guard's report becomes a notice only when the bar changed.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { barLines, classify, notice } from './bar-notice.mjs';

const SCRIPT = fileURLToPath(new URL('./bar-notice.mjs', import.meta.url));
const BAR = [
  'floor-guard: BAR CHANGED. 2 change(s) to the bar itself, for the repository owner to approve:',
  '  [config-edited] Makefile',
  '  [dependency-added] crates/app/Cargo.toml',
  '  (A new dependency is permanent weight.)',
  '',
  'See "Changing the bar" in CONSTRAINTS.md.',
].join('\n');

test('a clean report gives no notice', () => {
  assert.deepEqual(barLines('floor-guard: clean\n'), []);
  assert.equal(notice('floor-guard: clean\n'), '');
});

test('code violations alone give no notice', () => {
  const report = 'floor-guard: 1 floor violation(s). Fix the code:\n  [stub] src/a.rs:3\n';
  assert.equal(notice(report), '');
});

test('the bar block runs from its header to the first unindented line', () => {
  const block = barLines(BAR);
  assert.equal(block.length, 4);
  assert.equal(block[2], '  [dependency-added] crates/app/Cargo.toml');
});

test('the notice lists every finding under the header without its prefix', () => {
  const text = notice(BAR);
  assert.ok(text.startsWith('## Bar change\n\nBAR CHANGED. 2 change(s)'));
  assert.ok(text.includes('  [config-edited] Makefile\n  [dependency-added] crates/app/Cargo.toml\n'));
});

const CODE = 'floor-guard: 1 floor violation(s). Fix the code:\n  [stub] src/a.rs:3\n';
const run = (input) => spawnSync('node', [SCRIPT], { input, encoding: 'utf8' });

test('a bar block after a code-violation block is still found', () => {
  const both = CODE + BAR;
  assert.equal(classify(both), 'bar');
  assert.ok(barLines(both)[0].startsWith('floor-guard: BAR CHANGED.'));
  assert.ok(!notice(both).includes('[stub]'));
  assert.equal(run(both).status, 0);
});

test('the hint lines under the findings stay in the notice', () => {
  assert.ok(notice(BAR).includes('  (A new dependency is permanent weight.)'));
});

test('a fatal guard message is unrecognised, never clean', () => {
  const fatal = 'floor-guard: no merge base against origin/nope\n';
  assert.equal(classify(fatal), 'unknown');
  assert.equal(run(fatal).status, 3);
  assert.equal(run(fatal).stdout, '');
});

test('empty input is unrecognised', () => {
  assert.equal(classify(''), 'unknown');
  assert.equal(run('').status, 3);
});

test('clean and code-only reports mean no bar change', () => {
  assert.equal(classify('floor-guard: clean\n'), 'none');
  assert.equal(classify(CODE), 'none');
  assert.equal(run(CODE).status, 10);
});

test('the command exits 0 with the notice on a bar change and 10 on none', () => {
  const changed = spawnSync('node', [SCRIPT], { input: BAR, encoding: 'utf8' });
  assert.equal(changed.status, 0);
  assert.ok(changed.stdout.startsWith('## Bar change'));
  const clean = spawnSync('node', [SCRIPT], { input: 'floor-guard: clean\n', encoding: 'utf8' });
  assert.equal(clean.status, 10);
  assert.equal(clean.stdout, '');
});
