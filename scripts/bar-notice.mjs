#!/usr/bin/env node
// bar-notice.mjs: turns the floor guard's report (on stdin) into the bar-review job summary.
//
// Usage: node scripts/floor-guard.mjs ... 2>&1 | node scripts/bar-notice.mjs
// Prints a markdown notice and exits 0 when the report says the bar changed. Prints nothing
// and exits 1 when it does not, so the workflow labels the pull request only on a change.
// It knows the guard's output format and nothing about git or GitHub.
import { readFileSync } from 'node:fs';

/** Lines of the guard's "BAR CHANGED" block: the header and each indented finding. */
export function barLines(report) {
  const lines = report.split('\n');
  const start = lines.findIndex((l) => l.startsWith('floor-guard: BAR CHANGED.'));
  if (start < 0) return [];
  const block = [lines[start]];
  for (const l of lines.slice(start + 1)) {
    if (!l.startsWith('  ')) break;
    block.push(l);
  }
  return block;
}

/** The markdown notice for a report, or '' when the bar did not change. */
export function notice(report) {
  const block = barLines(report);
  if (block.length === 0) return '';
  const [header, ...rest] = block;
  return [
    '## Bar change',
    '',
    header.replace('floor-guard: ', ''),
    '',
    '```',
    ...rest.map((l) => l.trimEnd()),
    '```',
    '',
    'See "Changing the bar" in CONSTRAINTS.md. This notice never fails the check.',
    '',
  ].join('\n');
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const text = notice(readFileSync(0, 'utf8'));
  if (text === '') process.exit(1);
  process.stdout.write(text);
}
