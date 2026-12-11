#!/usr/bin/env node
//! Adds up the LCOV reports of the coverage parts into the one report a whole-suite run writes,
//! so the coverage minimum is judged once, on all of the tests. It refuses to judge less than
//! that: every part of 1..n must be there, and all must have measured the same lines and
//! functions, which parts of one build do. It must not know what the minimum is.
//!
//!   node scripts/merge-lcov.mjs <directory of lcov-k-of-n.info> <merged report>

import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const bail = (msg) => {
  console.error('merge-lcov: ' + msg);
  process.exit(2);
};

const [dir, out] = process.argv.slice(2);
if (!dir || !out) bail('usage: merge-lcov.mjs <directory of lcov-k-of-n.info> <merged report>');

let names;
try {
  names = readdirSync(dir).filter((f) => f.endsWith('.info'));
} catch (e) {
  bail('could not list ' + dir + ': ' + e.message);
}
if (names.length === 0) bail('no coverage parts in ' + dir);
const parts = names.map((name) => {
  const m = /^lcov-([1-9]\d*)-of-([1-9]\d*)\.info$/.exec(name);
  if (!m) bail('not a coverage part: ' + name);
  return { name, k: Number(m[1]), n: Number(m[2]) };
});
const n = parts[0].n;
if (parts.some((p) => p.n !== n)) bail('the parts disagree on how many there are: ' + names.join(', '));
const absent = [...Array(n).keys()].map((i) => i + 1).filter((k) => !parts.some((p) => p.k === k));
if (absent.length > 0) bail(`coverage of part ${absent.join(', ')} of ${n} is missing`);
if (parts.length !== n) bail(`expected ${n} parts, found ${names.join(', ')}`);
parts.sort((a, b) => a.k - b.k);

// One part as a map of source file to its functions (name to start line and calls) and its
// lines (number to executions). The totals LCOV repeats (FNF, FNH, LF, LH) are recomputed.
const parse = (name) => {
  const files = new Map();
  let file = null;
  const text = readFileSync(join(dir, name), 'utf8');
  const number = (s, line) => (/^\d+$/.test(s) ? Number(s) : bail(`${name}: not a count in "${line}"`));
  for (const line of text.split('\n')) {
    if (line === '') continue;
    const colon = line.indexOf(':');
    const key = colon < 0 ? line : line.slice(0, colon);
    const rest = line.slice(colon + 1);
    const comma = rest.indexOf(',');
    if (key === 'SF') {
      if (file || files.has(rest)) bail(`${name}: two records for ${rest}`);
      file = { path: rest, functions: new Map(), lines: new Map() };
      continue;
    }
    // A branch record, or any other kind not added up here, would be lost from the merged report.
    if (!['FN', 'FNDA', 'FNF', 'FNH', 'DA', 'BRF', 'BRH', 'LF', 'LH', 'end_of_record'].includes(key)) bail(`${name}: cannot merge "${line}"`);
    if (!file) bail(`${name}: "${line}" outside a source file`);
    if (key === 'end_of_record') {
      files.set(file.path, file);
      file = null;
    } else if (key === 'FN') {
      file.functions.set(rest.slice(comma + 1), { start: number(rest.slice(0, comma), line), calls: 0 });
    } else if (key === 'FNDA') {
      const f = file.functions.get(rest.slice(comma + 1));
      if (!f) bail(`${name}: calls of an unlisted function in "${line}"`);
      f.calls += number(rest.slice(0, comma), line);
    } else if (key === 'DA') {
      const [at, hits] = rest.split(',');
      file.lines.set(number(at, line), (file.lines.get(Number(at)) ?? 0) + number(hits ?? '', line));
    } else if ((key === 'BRF' || key === 'BRH') && rest !== '0') {
      bail(`${name}: cannot merge branch coverage`);
    }
  }
  if (file) bail(`${name}: cut off in ${file.path}`);
  if (files.size === 0) bail(name + ' measured no source file');
  return files;
};

const [first, ...others] = parts.map((p) => ({ name: p.name, files: parse(p.name) }));
const merged = first.files;
for (const { name, files } of others) {
  const differ = (what) => bail(`${name} and ${first.name} did not measure the same code: ${what}`);
  if (files.size !== merged.size) differ(`${files.size} source files against ${merged.size}`);
  for (const [path, file] of files) {
    const into = merged.get(path);
    if (!into) differ(path);
    if (file.lines.size !== into.lines.size) differ('lines of ' + path);
    for (const [at, hits] of file.lines) {
      if (!into.lines.has(at)) differ(`line ${at} of ${path}`);
      into.lines.set(at, into.lines.get(at) + hits);
    }
    if (file.functions.size !== into.functions.size) differ('functions of ' + path);
    for (const [fn, { start, calls }] of file.functions) {
      const f = into.functions.get(fn);
      if (!f || f.start !== start) differ(`function ${fn} of ${path}`);
      f.calls += calls;
    }
  }
}

const covered = (values) => values.filter((v) => v > 0).length;
let found = 0;
let hit = 0;
const records = [...merged.values()].map(({ path, functions, lines }) => {
  const calls = [...functions.values()].map((f) => f.calls);
  found += lines.size;
  hit += covered([...lines.values()]);
  return [
    'SF:' + path,
    ...[...functions].map(([fn, f]) => `FN:${f.start},${fn}`),
    ...[...functions].map(([fn, f]) => `FNDA:${f.calls},${fn}`),
    `FNF:${functions.size}`,
    `FNH:${covered(calls)}`,
    ...[...lines].map(([at, hits]) => `DA:${at},${hits}`),
    `LF:${lines.size}`,
    `LH:${covered([...lines.values()])}`,
    'end_of_record',
  ].join('\n');
});
writeFileSync(out, records.join('\n') + '\n');
console.log(`merge-lcov: ${n} parts, ${merged.size} files, ${hit} of ${found} lines covered`);
