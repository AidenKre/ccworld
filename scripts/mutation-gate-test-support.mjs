// mutation-gate-test-support.mjs: the throwaway repositories, stand-in cargos and records that the
// tests of the mutation gate (scripts/mutation-gate*.test.mjs) share. It holds no test, and reads
// neither this repository nor cargo.

import { spawnSync, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// A workflow with each step or step's mapping named `&name` written out wherever `*name` repeats
// it, so that a test reads what every job runs.
export const expandAliases = (workflow) => {
  const steps = new Map();
  for (const [, name, body] of workflow.matchAll(/^ {6}- &([\w-]+)\n((?: {8}.*\n)+)/gm)) steps.set(name, '      - ' + body.slice(8));
  const mappings = new Map();
  for (const [, name, body] of workflow.matchAll(/^ {8}[\w-]+: &([\w-]+)\n((?: {10}.*\n)+)/gm)) mappings.set(name, body);
  return workflow
    .replace(/^ {6}- \*([\w-]+)\n/gm, (alias, name) => steps.get(name) ?? alias)
    .replace(/^( {8}[\w-]+:) \*([\w-]+)\n/gm, (alias, key, name) => (mappings.has(name) ? `${key}\n${mappings.get(name)}` : alias));
};

// The script under test.
export const GATE = fileURLToPath(new URL('./mutation-gate.mjs', import.meta.url));
// The hash a shard record holds for a change with no Rust in it.
export const EMPTY_DIFF = createHash('sha256').update('').digest('hex');

// A new git repository with one empty commit.
export const repo = () => {
  const dir = mkdtempSync(join(tmpdir(), 'gate-'));
  const git = (...args) => execFileSync('git', args, { cwd: dir, stdio: 'ignore' });
  git('init', '-q');
  git('-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '--allow-empty', '-m', 'base');
  return dir;
};

// The gate run in `dir` against its last commit, with a minimum of 80.
export const run = (dir, env) =>
  spawnSync('node', [GATE, '--min', '80', '--base', 'HEAD'], {
    cwd: dir,
    encoding: 'utf8',
    env: { PATH: process.env.PATH, ...env },
  });

// Writes the record of shard `k` of `of` for an empty change, `counts` over zeros.
export const shard = (shardsDir, k, of, counts, extra = {}) => {
  mkdirSync(shardsDir, { recursive: true });
  const record = { shard: k, of, diff: EMPTY_DIFF, caught: 0, missed: 0, timeout: 0, unviable: 0, missedLines: [], ...counts, ...extra };
  writeFileSync(join(shardsDir, `shard-${k}.json`), JSON.stringify(record));
};

// The records of four shards in `dir`/shards, one per entry of `counts`; returns that directory.
export const fourShards = (dir, counts) => {
  const shards = join(dir, 'shards');
  counts.forEach((c, k) => shard(shards, k, 4, c));
  return shards;
};

// A stand-in for cargo-mutants: it logs its arguments, then writes the report kept for its
// shard (`all` when unsharded) where cargo-mutants would, and exits 2 when a mutant was missed.
export const fakeCargo = (reports) => {
  const bin = mkdtempSync(join(tmpdir(), 'fake-cargo-'));
  for (const [k, { outcomes, missed, logs = {} }] of Object.entries(reports)) {
    writeFileSync(join(bin, `outcomes-${k}.json`), JSON.stringify({ outcomes: [], total_mutants: 0, success: 0, ...outcomes }));
    if (missed) writeFileSync(join(bin, `missed-${k}.txt`), missed.map((l) => l + '\n').join(''));
    mkdirSync(join(bin, `log-${k}`));
    for (const [name, text] of Object.entries(logs)) writeFileSync(join(bin, `log-${k}`, name), text);
  }
  const script = `#!/bin/sh
case "$*" in *--list*) echo '[{"package":"a"}]'; exit 0 ;; esac
[ "$1" = mutants ] || exit 0
echo "$*" >> "${bin}/args.log"
k=all
while [ $# -gt 0 ]; do [ "$1" = --shard ] && k=\${2%/*}; shift; done
mkdir -p target/mutants.out
cp "${bin}/outcomes-$k.json" target/mutants.out/outcomes.json
cp -R "${bin}/log-$k" target/mutants.out/log
if [ -f "${bin}/missed-$k.txt" ]; then cp "${bin}/missed-$k.txt" target/mutants.out/missed.txt; exit 2; fi
`;
  writeFileSync(join(bin, 'cargo'), script, { mode: 0o755 });
  return bin;
};

// A mutant's log as cargo-mutants 27.1.0 writes it: the diff, then the build, then the tests.
export const mutantLog = (tests, { diff = '' } = {}) => `
*** a.rs:1:1: replace f -> bool with true

*** mutation diff:
--- a.rs
+++ replace f -> bool with true
${diff}

*** /x/cargo nextest run --no-run --cargo-profile=ci

*** result: Success

*** /x/cargo nextest run --cargo-profile=ci
${tests}

*** result: Failure(100)
`;
// A mutant's entry in cargo-mutants' outcomes.json.
export const outcome = (name, log, summary = 'CaughtMutant') => ({ scenario: { Mutant: { name } }, summary, log_path: log && `log/${log}` });

// The nextest config every run gets, before any ordering.
export const PER_TEST_LIMIT = '[profile.default]\nslow-timeout = { period = "30s", terminate-after = 4 }\n';

// A stand-in cargo for a run that proves the unmutated tree. `--list` prints `mutants`, a
// mutants run writes `outcomes`, and every build or test logs its arguments and environment and
// the files of the tree it was started in; `then` is shell run at the end of it.
export const provingCargo = ({ mutants = [{ package: 'b' }, { package: 'a' }, { package: 'b' }], outcomes, then = '', metadata = { packages: [{ name: 'b' }, { name: 'a' }] } } = {}) => {
  const bin = mkdtempSync(join(tmpdir(), 'proof-cargo-'));
  writeFileSync(join(bin, 'list.json'), JSON.stringify(mutants));
  writeFileSync(join(bin, 'outcomes.json'), JSON.stringify(outcomes ?? {}));
  writeFileSync(join(bin, 'metadata.json'), JSON.stringify(metadata));
  const script = `#!/bin/sh
case "$*" in
  "mutants --list"*) cat "${bin}/list.json"; exit 0 ;;
  "metadata "*) cat "${bin}/metadata.json"; exit 0 ;;
  mutants*) echo "$*" >> "${bin}/runs.log"; mkdir -p target/mutants.out; cp "${bin}/outcomes.json" target/mutants.out/; exit 0 ;;
esac
echo "$*" >> "${bin}/calls.log"
pwd -P > "${bin}/cwd"
find . \\( -type f -o -type l \\) | sort > "${bin}/files"
env > "${bin}/env.log"
if [ -f target/mutants-nextest.toml ]; then touch "${bin}/config-in-copy"; fi
${then}
`;
  writeFileSync(join(bin, 'cargo'), script, { mode: 0o755 });
  return bin;
};
// The lines a stand-in cargo wrote to `name`; none where it wrote none.
export const logOf = (bin, name) => (existsSync(join(bin, name)) ? readFileSync(join(bin, name), 'utf8').trim().split('\n') : []);

// A repository with one uncommitted Rust file.
export const changedRepo = () => {
  const dir = repo();
  writeFileSync(join(dir, 'new.rs'), 'fn f() -> bool { true }\n');
  return dir;
};
