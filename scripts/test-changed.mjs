#!/usr/bin/env node
// test-changed.mjs: the tests a change can break, for `make check-task`.
//
// A changed file under a crate's src/ runs the unit tests of its module
// (crates/term/src/diff/rows.rs runs `diff::rows::`), widened one module at a time until some
// test matches, so a file whose tests live in its parent still gets them. A crate root runs
// the whole crate. Every integration test under crates/*/tests/ always runs: they check the
// whole tree (the module boundaries, the binary starting) and take seconds. The whole suite,
// measured for coverage, runs in CI's `make check-full`.
//
// Usage: node scripts/test-changed.mjs --base <ref>
// Exit:  0 every selected test passed; otherwise the failing cargo run's status.
import { execFileSync, spawnSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';

const i = process.argv.indexOf('--base');
const base = i > -1 ? process.argv[i + 1] : 'origin/main';
const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).split('\n').filter(Boolean);
const changed = [...git('diff', '--name-only', git('merge-base', base, 'HEAD')[0]), ...git('ls-files', '--others', '--exclude-standard')];

const cargo = (args, capture = false) => {
  const all = ['test', '--all-features', '--locked', ...args];
  if (!capture) console.log(`test-changed: cargo ${all.join(' ')}`);
  const r = spawnSync('cargo', all, { encoding: 'utf8', stdio: ['ignore', capture ? 'pipe' : 'inherit', 'inherit'] });
  if (r.status !== 0) process.exit(r.status ?? 2);
  return r.stdout ?? '';
};

for (const dir of readdirSync('crates').sort()) {
  const pkg = /^name\s*=\s*"([^"]+)"/m.exec(readFileSync(`crates/${dir}/Cargo.toml`, 'utf8'))?.[1];
  const filters = new Set();
  for (const file of changed) {
    if (!file.startsWith(`crates/${dir}/src/`) || !file.endsWith('.rs')) continue;
    const parts = file.slice(`crates/${dir}/src/`.length, -3).split('/');
    if (parts.at(-1) === 'mod' || (parts.length === 1 && ['lib', 'main'].includes(parts[0]))) parts.pop();
    filters.add(parts.length === 0 || parts[0] === 'bin' ? '' : parts.join('::') + '::');
  }
  if (!pkg || filters.size === 0) continue;
  const unit = ['-p', pkg, '--lib', '--bins'];
  let narrowed = [];
  if (!filters.has('')) {
    const names = cargo([...unit, '--', '--list', '--format', 'terse'], true).split('\n').filter((l) => l.endsWith(': test'));
    const widen = (f) => {
      while (f !== '' && !names.some((n) => n.includes(f))) {
        const parent = f.split('::').slice(0, -2);
        f = parent.length > 0 ? parent.join('::') + '::' : '';
      }
      return f;
    };
    narrowed = [...new Set([...filters].map(widen))].sort();
    if (narrowed.includes('')) narrowed = [];
  }
  cargo(narrowed.length > 0 ? [...unit, '--', ...narrowed] : unit);
}
cargo(['--workspace', '--test', '*']);
