// Tests for bar-notice.mjs: the guard's report becomes a notice only when the bar changed.
// Run with `node --test scripts/`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { barLines, notice } from './bar-notice.mjs';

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

test('the command exits 0 with the notice on a bar change and 1 on none', () => {
  const changed = spawnSync('node', [SCRIPT], { input: BAR, encoding: 'utf8' });
  assert.equal(changed.status, 0);
  assert.ok(changed.stdout.startsWith('## Bar change'));
  const clean = spawnSync('node', [SCRIPT], { input: 'floor-guard: clean\n', encoding: 'utf8' });
  assert.equal(clean.status, 1);
  assert.equal(clean.stdout, '');
});
