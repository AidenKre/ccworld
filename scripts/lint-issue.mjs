#!/usr/bin/env node
// lint-issue.mjs: decides whether an issue body is a finished spec.
//
// Usage: node scripts/lint-issue.mjs < body.md
// Exit:  0 the body is a finished spec, 1 it is not, with one line per problem on stdout.
//
// The input is written by whoever opens the issue. It is only matched against, never run, and
// none of it is repeated in the output, which is posted back on a public issue. Every pattern
// stays linear in the input, so a huge body cannot stall the run.
// It must not know about GitHub's API, labels or comments (the workflow does), and it does not
// judge whether a criterion is a good one.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

/** The sections a body must have, in this order. The issue form's labels are these. */
export const SECTIONS = [
  'What needs to happen',
  'Why',
  'Where',
  'Out of scope',
  'Requirements',
  'Acceptance criteria',
  'Tests to write',
  'Merge criteria',
  'Blocked by / blocks',
  'If stuck',
];

/**
 * The lines every Merge criteria section holds, each compared whole after trimming. The issue
 * form and the pull request template carry the same lines.
 */
export const MERGE_LINES = [
  '- [ ] `make pre-push` passed locally before the first push (it runs `make check-task`, then mutation testing of the diff, niced, two jobs).',
  '- [ ] CI `check-full` and `test-macos` are green on the pull request; changed lines are at least 80% covered and at least 80% of mutants in them are caught.',
  '- [ ] One pull request from branch `keeper/<issue>-<slug>`, body contains `Closes #<issue>`; commit subjects are imperative, at most 72 characters, and the body says why.',
  '- [ ] No new suppression, skipped or deleted test, edited threshold, changed checker configuration or exception row. A new dependency is named in the commit message with what was considered instead.',
  '- [ ] Every new module starts with a `//!` comment (what it is for, what it must not know about) and every item another module can see has a `///` comment.',
  '- [ ] No real session data, user paths, names or transcripts anywhere in code, fixtures, records or comments (the repository is public).',
  '- [ ] If something here cannot be met, the agent stops and comments on the issue; it does not weaken a check.',
];

/** The most words a body may have outside its Merge criteria section. */
export const MAX_WORDS = 900;

const HOME_PATH = /\/(?:Users|home)\/[\p{L}\p{N}]/u;
// One character before the @ is enough to know it, and keeps the scan linear.
const EMAIL = /[\p{L}\p{N}._%+-]@(?:[\p{L}\p{N}-]+\.)+\p{L}{2,}/u;
// Spelled this way so the floor guard does not read the pattern itself as unfinished work.
const UNDECIDED = /\bT(?:BD|ODO)\b/;
const CHECKBOX = /^(\s*)- \[([ xX])\]/;

// True for each line that belongs to a fenced code block, the fences included.
const fencedLines = (lines) => {
  let open = null;
  return lines.map((line) => {
    const fence = /^ {0,3}(`{3,}|~{3,})([^]*)$/.exec(line);
    if (!open) {
      // A backtick later on the line makes it an inline span, not the start of a block.
      if (fence && !(fence[1][0] === '`' && fence[2].includes('`'))) open = fence[1];
      return open !== null;
    }
    if (fence && fence[1][0] === open[0] && fence[1].length >= open.length && fence[2].trim() === '') open = null;
    return true;
  });
};

// Blanks the inline code spans of one paragraph and keeps its line breaks. A span opens at a
// run of backticks and closes at the next run of the same length.
const blankSpans = (text) => {
  const runs = [...text.matchAll(/`+/g)];
  const closer = new Array(runs.length);
  const later = new Map();
  for (let i = runs.length - 1; i >= 0; i--) {
    closer[i] = later.get(runs[i][0].length);
    later.set(runs[i][0].length, i);
  }
  let out = '';
  let from = 0;
  for (let i = 0; i < runs.length; i++) {
    const j = closer[i];
    if (j === undefined) continue;
    const end = runs[j].index + runs[j][0].length;
    out += text.slice(from, runs[i].index) + text.slice(runs[i].index, end).replace(/[^\n]/g, ' ');
    from = end;
    i = j;
  }
  return out + text.slice(from);
};

// The lines with all code blanked: fenced blocks, and inline spans within each paragraph.
const prose = (lines, fenced) => {
  const out = [];
  let paragraph = [];
  const flush = () => {
    // One by one: spreading a huge list into a call overflows the stack.
    if (paragraph.length > 0) for (const line of blankSpans(paragraph.join('\n')).split('\n')) out.push(line);
    paragraph = [];
  };
  lines.forEach((line, i) => {
    if (!fenced[i] && line.trim() !== '') paragraph.push(line);
    else {
      flush();
      out.push('');
    }
  });
  flush();
  return out;
};

// A level 1 or 2 heading ends a section. The web form renders its labels at level 3, so a
// level 3 heading counts when it names a section; any other is part of the section it is in.
const sectionsOf = (lines, fenced) => {
  const marks = [];
  lines.forEach((line, i) => {
    const m = fenced[i] ? null : /^ {0,3}(#{1,6})[ \t](.*)$/.exec(line);
    if (!m) return;
    const name = m[2].trim();
    if (m[1].length <= 2 || (m[1].length === 3 && SECTIONS.includes(name))) marks.push({ name, start: i });
  });
  return marks.map((mark, i) => ({ ...mark, end: marks[i + 1]?.start ?? lines.length }));
};

// True when nothing is written: blank lines, HTML comments and the form's empty answer.
const isBlank = (text) => {
  let rest = '';
  let from = 0;
  for (;;) {
    const open = text.indexOf('<!--', from);
    const close = open < 0 ? -1 : text.indexOf('-->', open + 4);
    if (close < 0) break;
    rest += text.slice(from, open);
    from = close + 3;
  }
  const left = (rest + text.slice(from)).trim();
  return left === '' || left === '_No response_';
};

const unnumbered = (body) => {
  const bullet = body.find((l) => !l.fenced && /^[-*+][ \t]/.test(l.text));
  if (bullet) return [`Requirements: line ${bullet.number} is a bullet, number every requirement`];
  const numbered = body.some((l) => !l.fenced && /^\s*\d+[.)][ \t]+\S/.test(l.text));
  return numbered ? [] : ['Requirements: not a numbered list'];
};

const acceptance = (body) => {
  const items = [];
  let item = null;
  for (const l of body) {
    const box = l.fenced ? null : CHECKBOX.exec(l.text);
    if (box) {
      item = { number: l.number, indent: box[1].length, open: box[2] === ' ', text: l.text.slice(box[0].length) };
      items.push(item);
    } else if (item && l.text.search(/\S/) > item.indent) item.text += '\n' + l.text;
    else item = null;
  }
  const problems = items.some((i) => i.open) ? [] : ['Acceptance criteria: no "- [ ]" item'];
  for (const i of items) {
    if (/`[^`]+`/.test(i.text) || /\b(?:[Tt]ests?|CI)\b/.test(i.text)) continue;
    problems.push(`Acceptance criteria: line ${i.number} names no backticked command or path and none of: test, tests, CI`);
  }
  return problems;
};

const mergeLines = (body) => {
  const have = new Set(body.map((l) => l.text.trim()));
  return MERGE_LINES.filter((line) => !have.has(line)).map(
    (line) => `Merge criteria: missing or altered standard line starting "${line.slice(0, 40)}"`,
  );
};

const blockedBy = (body) =>
  body.some((l) => l.text.trim().startsWith('Blocked by:')) ? [] : ['Blocked by / blocks: no "Blocked by:" line'];

const CONTENT_RULES = {
  Requirements: unnumbered,
  'Acceptance criteria': acceptance,
  'Merge criteria': mergeLines,
  'Blocked by / blocks': blockedBy,
};

const structure = (lines, fenced, sections) => {
  let problems = [];
  const first = new Map();
  const repeated = new Set();
  for (const s of sections) {
    if (!SECTIONS.includes(s.name)) continue;
    if (first.has(s.name)) repeated.add(s.name);
    else first.set(s.name, s);
  }
  for (const name of SECTIONS) {
    const section = first.get(name);
    if (!section) {
      problems.push(`${name}: section is missing`);
      continue;
    }
    if (repeated.has(name)) problems.push(`${name}: section appears more than once`);
    const body = [];
    for (let i = section.start + 1; i < section.end; i++) body.push({ text: lines[i], number: i + 1, fenced: fenced[i] });
    if (isBlank(body.map((l) => l.text).join('\n'))) problems.push(`${name}: section is empty`);
    else problems = problems.concat(CONTENT_RULES[name]?.(body) ?? []);
  }
  const order = [...first.keys()];
  for (let i = 1; i < order.length; i++) {
    const [before, here] = [order[i - 1], order[i]];
    if (SECTIONS.indexOf(here) < SECTIONS.indexOf(before)) problems.push(`${here}: out of order, it comes after ${before}`);
  }
  return problems;
};

const length = (lines, sections) => {
  const merge = sections.find((s) => s.name === 'Merge criteria');
  const counted = merge ? [...lines.slice(0, merge.start), ...lines.slice(merge.end)] : lines;
  const words = counted.join('\n').split(/\s+/).filter(Boolean).length;
  return words > MAX_WORDS ? [`Length: ${words} words outside Merge criteria, the limit is ${MAX_WORDS}`] : [];
};

// Names the lines, never what is on them.
const onLines = (lines, pattern, what) => {
  const hits = lines.flatMap((line, i) => (pattern.test(line) ? [i + 1] : []));
  if (hits.length === 0) return [];
  const more = hits.length > 10 ? ` and ${hits.length - 10} more` : '';
  return [`${what} on line ${hits.slice(0, 10).join(', ')}${more}`];
};

/** The problems that keep `input` from being a finished spec, one string each; none when it is. */
export function lintIssue(input) {
  const text = input.replace(/^﻿/, '').replace(/\r\n?/g, '\n');
  if (text.trim() === '') return ['Body: empty'];
  const lines = text.split('\n');
  const fenced = fencedLines(lines);
  const sections = sectionsOf(lines, fenced);
  return [
    ...structure(lines, fenced, sections),
    ...length(lines, sections),
    ...onLines(lines, HOME_PATH, 'Private data: a home-directory path'),
    ...onLines(lines, EMAIL, 'Private data: an email address'),
    ...onLines(prose(lines, fenced), UNDECIDED, 'Unfinished: an undecided-work marker outside a code span'),
  ];
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const problems = lintIssue(readFileSync(0, 'utf8'));
  if (problems.length > 0) {
    process.stdout.write(problems.join('\n') + '\n');
    // Not process.exit: it can cut off output still on its way down a pipe.
    process.exitCode = 1;
  }
}
