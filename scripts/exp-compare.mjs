#!/usr/bin/env node
//! For the branch exp/ci-arm64 only: compares what the x64 and arm64 runners produced, and
//! prints it as Markdown. It reads every directory under <results> that holds a meta.json (one
//! per coverage part or mutation shard). It must not judge coverage or a mutation score
//! against any minimum.
//!
//!   node scripts/exp-compare.mjs <results> --mutants <number each architecture must have judged>
//!
//! Exit 1 when data is missing, a line is measured or hit on one architecture only, or a
//! verdict differs other than between TIMEOUT and CAUGHT. Exit 2 on a usage error.

import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdtempSync, readdirSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ARCHES = ['X64', 'ARM64'];
const PARTS = [1, 2, 3];
const SHARDS = [0, 1, 2, 3, 4];
const LIST_CAP = 300;

const [root] = process.argv.slice(2);
const expected = Number(process.argv[process.argv.indexOf('--mutants') + 1]);
if (!root || !process.argv.includes('--mutants') || !Number.isInteger(expected)) {
  console.error('exp-compare: usage: exp-compare.mjs <results> --mutants <count>');
  process.exit(2);
}

const problems = [];
const say = (s = '') => console.log(s);

const runs = [];
const walk = (dir) => {
  if (!existsSync(dir)) return;
  if (existsSync(join(dir, 'meta.json'))) runs.push({ dir, ...JSON.parse(readFileSync(join(dir, 'meta.json'), 'utf8')) });
  for (const e of readdirSync(dir, { withFileTypes: true })) if (e.isDirectory()) walk(join(dir, e.name));
};
walk(root);
const find = (kind, arch, index) => runs.find((r) => r.kind === kind && r.arch === arch && r.index === index);

// Seconds of the phases cargo-mutants recorded for one shard.
const outcomesOf = (run) => {
  const file = run && join(run.dir, 'outcomes.json');
  return file && existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')).outcomes : null;
};
const phase = (outcome, name) => outcome?.phase_results.find((p) => p.phase === name)?.duration;
const mean = (values) => (values.length ? values.reduce((a, b) => a + b, 0) / values.length : null);
const fmt = (v) => (v === null || v === undefined || v === '' ? '-' : Number(v).toFixed(0));

say('## Time (seconds of the make step)');
say();
say('| job | x64 CPU | x64 | arm64 CPU | arm64 | x64 / arm64 |');
say('|---|---|---|---|---|---|');
for (const [kind, indexes] of [['coverage', PARTS], ['mutation', SHARDS]]) {
  for (const i of indexes) {
    const [a, b] = ARCHES.map((arch) => find(kind, arch, i));
    const ratio = a && b && b.seconds ? (a.seconds / b.seconds).toFixed(2) : '-';
    say(`| ${kind} ${i} | ${a?.cpu ?? 'missing'} | ${fmt(a?.seconds)} | ${b?.cpu ?? 'missing'} | ${fmt(b?.seconds)} | ${ratio} |`);
    for (const [arch, r] of [['x64', a], ['arm64', b]]) {
      if (!r) problems.push(`${kind} ${i} on ${arch} left no result`);
      else if (r.status !== 0) problems.push(`${kind} ${i} on ${arch} exited ${r.status}`);
    }
  }
}
say();
say('Coverage test run alone (nextest summary), and each shard\'s own phases (baseline build / baseline test / mean caught build / mean caught test):');
say();
say('| job | x64 | arm64 |');
say('|---|---|---|');
for (const i of PARTS) say(`| coverage ${i} tests | ${fmt(find('coverage', 'X64', i)?.testSeconds)} | ${fmt(find('coverage', 'ARM64', i)?.testSeconds)} |`);
for (const i of SHARDS) {
  const cells = ARCHES.map((arch) => {
    const outcomes = outcomesOf(find('mutation', arch, i));
    if (!outcomes) return '-';
    const baseline = outcomes.find((o) => o.scenario === 'Baseline');
    const caught = outcomes.filter((o) => o.summary === 'CaughtMutant');
    const meanOf = (name) => mean(caught.map((o) => phase(o, name)).filter((v) => v !== undefined));
    return [phase(baseline, 'Build'), phase(baseline, 'Test'), meanOf('Build'), meanOf('Test')].map(fmt).join(' / ');
  });
  say(`| shard ${i} | ${cells[0]} | ${cells[1]} |`);
}

// One architecture's parts merged by the script check-full uses, as a map of "file:line" to
// whether the line was hit.
const merger = join(dirname(fileURLToPath(import.meta.url)), 'merge-lcov.mjs');
const linesOf = (arch) => {
  const dir = mkdtempSync(join(tmpdir(), 'exp-compare-'));
  for (const i of PARTS) {
    const name = `lcov-${i}-of-${PARTS.length}.info`;
    const run = find('coverage', arch, i);
    if (run && existsSync(join(run.dir, name))) copyFileSync(join(run.dir, name), join(dir, name));
  }
  const out = join(dir, 'merged.lcov');
  const merge = spawnSync(process.execPath, [merger, dir, out], { encoding: 'utf8' });
  if (merge.status !== 0) {
    problems.push(`${arch}: the coverage parts did not merge: ${merge.stderr.trim()}`);
    return null;
  }
  const lines = new Map();
  let file = null;
  for (const line of readFileSync(out, 'utf8').split('\n')) {
    if (line.startsWith('SF:')) file = line.slice(3).replace(/^.*?\/(?=crates\/)/, '');
    else if (line.startsWith('DA:')) {
      const [at, hits] = line.slice(3).split(',');
      lines.set(`${file}:${at}`, Number(hits) > 0);
    }
  }
  return lines;
};

say();
say('## Coverage lines');
say();
const [x, a] = ARCHES.map(linesOf);
if (x && a) {
  const state = (lines, key) => (!lines.has(key) ? 'not measured' : lines.get(key) ? 'hit' : 'not hit');
  const differ = [...new Set([...x.keys(), ...a.keys()])].filter((k) => state(x, k) !== state(a, k)).sort();
  say(`x64 measured ${x.size} lines, arm64 ${a.size}. Lines that differ: **${differ.length}**.`);
  if (differ.length > 0) {
    problems.push(`${differ.length} coverage lines differ`);
    say('```');
    for (const k of differ.slice(0, LIST_CAP)) say(`${k}  x64: ${state(x, k)}  arm64: ${state(a, k)}`);
    if (differ.length > LIST_CAP) say(`... and ${differ.length - LIST_CAP} more`);
    say('```');
  }
} else {
  say('Not compared: see the problems below.');
}

say();
say('## Mutant outcomes');
say();
const verdictsOf = (arch) => {
  const verdicts = new Map();
  for (const i of SHARDS) {
    for (const o of outcomesOf(find('mutation', arch, i)) ?? []) {
      if (o.scenario !== 'Baseline') verdicts.set(o.scenario.Mutant.name, o.summary);
    }
  }
  return verdicts;
};
const [vx, va] = ARCHES.map(verdictsOf);
for (const [arch, v] of [['x64', vx], ['arm64', va]]) {
  const count = (s) => [...v.values()].filter((o) => o === s).length;
  const [caught, missed, timeout, unviable] = ['CaughtMutant', 'MissedMutant', 'Timeout', 'Unviable'].map(count);
  const judged = caught + missed + timeout;
  const score = judged ? ((100 * (caught + timeout)) / judged).toFixed(1) : '-';
  say(`- ${arch}: ${v.size} mutants; ${caught} caught, ${missed} missed, ${timeout} timeout, ${unviable} unviable; score ${score}%`);
  if (v.size !== expected) problems.push(`${arch} judged ${v.size} mutants, not ${expected}`);
}
const names = [...new Set([...vx.keys(), ...va.keys()])].sort();
const differ = names.filter((n) => vx.get(n) !== va.get(n));
const timeoutOnly = (n) => [vx.get(n), va.get(n)].sort().join() === 'CaughtMutant,Timeout';
const other = differ.filter((n) => !timeoutOnly(n));
if (other.length > 0) problems.push(`${other.length} verdicts differ`);
for (const [title, list] of [['Differ beyond TIMEOUT and CAUGHT', other], ['TIMEOUT on one, CAUGHT on the other (score-neutral)', differ.filter(timeoutOnly)]]) {
  say();
  say(`${title}: **${list.length}**`);
  if (list.length === 0) continue;
  say('```');
  for (const n of list) say(`x64 ${vx.get(n) ?? 'absent'}  arm64 ${va.get(n) ?? 'absent'}  ${n}`);
  say('```');
}

say();
say('## Verdict of the comparison');
say();
if (problems.length === 0) say('Identical results on both architectures.');
for (const p of problems) say(`- ${p}`);
process.exitCode = problems.length === 0 ? 0 : 1;
