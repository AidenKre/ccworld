#!/usr/bin/env node
// bar-notice.mjs: turns the floor guard's report (on stdin) into the bar-review job summary.
//
// Usage: node scripts/floor-guard.mjs ... 2>&1 | node scripts/bar-notice.mjs
// Prints a markdown notice and exits 0 when the report says the bar changed. Exits 10 when the
// report says it did not, and 3 when the report is not one the guard prints. Any other exit
// (a crash of this script exits 1) must be read as unknown, so 10 is the only "no change".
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

/**
 * What a report says: 'bar' (the bar changed), 'none' (clean, or code violations only, which
 * check-full fails on its own) or 'unknown' (a crash message, empty input, anything else).
 */
export function classify(report) {
  if (barLines(report).length > 0) return 'bar';
  const lines = report.split('\n');
  if (lines.includes('floor-guard: clean')) return 'none';
  if (lines.some((l) => /^floor-guard: \d+ floor violation\(s\)\. Fix the code:$/.test(l))) {
    return 'none';
  }
  return 'unknown';
}

// Exit 0 with the notice on stdout for a bar change, 10 for none, 3 for an unrecognised report
// or any failure of this script, so a guard that could not run is never read as "no change".
// 10 is not 1 because node exits 1 on an uncaught error, such as a broken import.
if (import.meta.url === `file://${process.argv[1]}`) {
  try {
    const report = readFileSync(0, 'utf8');
    const kind = classify(report);
    if (kind === 'bar') process.stdout.write(notice(report));
    process.exit({ bar: 0, none: 10, unknown: 3 }[kind]);
  } catch {
    process.exit(3);
  }
}
