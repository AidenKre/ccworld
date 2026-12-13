#!/usr/bin/env node
// warm-target.mjs: what a CI job does around restoring the target/ that a push to main saved: it
// names the saved build, and makes what was restored safe to build on (docs/decisions/0134, 0134).
// It must not know how a build is restored or saved, or what is built in it.
//
// Usage: node scripts/warm-target.mjs name <test|mutants>
//          prints prefix=<the start of the saved build's cache key>, for $GITHUB_OUTPUT
//        node scripts/warm-target.mjs settle
//          after a restore, with RESTORED the key it matched, or empty
// Exit:  0 done, 2 it could not be done, and the target/ is not to be built on
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, rmSync, utimesSync } from 'node:fs';

// One per kind of build. A key is matched by its start, so none may begin another.
const FLAVOURS = ['test', 'mutants'];
// What makes an older build of no use: the files here and every variable that matches.
const FILES = ['rust-toolchain.toml', 'Cargo.lock'];
const VARIABLES = /^(CARGO_INCREMENTAL|CARGO_PROFILE_|CARGO_BUILD_|CARGO_TARGET_\w+_LINKER$|RUSTFLAGS)/;
// What the tests and the mutation gate wrote in target/ belongs to the run that saved it.
const LEFTOVERS = ['tmp', 'test-home', 'nextest', 'mutants.out', 'mutants.out.old', 'mutants-shards'];

const bail = (message) => {
  console.error('warm-target: ' + message);
  process.exit(2);
};
const hash = (parts) => createHash('sha256').update(parts.join('\0')).digest('hex').slice(0, 16);

const name = (flavour) => {
  if (!FLAVOURS.includes(flavour)) bail(`the kind of build must be one of ${FLAVOURS.join(', ')}`);
  const { RUNNER_OS: os, RUNNER_ARCH: arch, ImageOS } = process.env;
  if (!os || !arch) bail('RUNNER_OS and RUNNER_ARCH must be set');
  // Binaries linked against a newer image's C library do not start on an older one. GitHub's
  // images set ImageOS but do not promise to; without it the runner label alone pins the image,
  // which is not worth failing the job for.
  if (!ImageOS) console.error('warm-target: ImageOS is not set, so the name does not hold the runner image');
  const image = ImageOS || 'noimage';
  const variables = Object.entries(process.env)
    .filter(([variable]) => VARIABLES.test(variable))
    .map(([variable, value]) => `${variable}=${value}`)
    .sort();
  const files = FILES.map((file) => readFileSync(file, 'utf8'));
  console.log(`prefix=target-${os}-${arch}-${image}-${flavour}-${hash(files)}-${hash(variables)}-`);
};

const settle = () => {
  // A restore that stopped part way may have left half a build.
  if (!process.env.RESTORED) {
    rmSync('target', { recursive: true, force: true });
    console.log('warm-target: nothing restored, so the build starts from nothing');
    return;
  }
  // Cargo keeps an output that is newer than its sources. The checkout is normally the newer, but
  // not if the build was saved after it, so date every source now. Never earlier: that would run
  // the tests on the old code.
  const tracked = execFileSync('git', ['ls-files', '-z'], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 })
    .split('\0')
    .filter(Boolean);
  const now = new Date();
  for (const file of tracked) utimesSync(file, now, now);
  for (const leftover of LEFTOVERS) rmSync(`target/${leftover}`, { recursive: true, force: true });
  console.log(`warm-target: building on ${process.env.RESTORED}, with ${tracked.length} sources dated now`);
};

const [command, flavour] = process.argv.slice(2);
try {
  if (command === 'name') name(flavour);
  else if (command === 'settle') settle();
  else bail('the command must be name or settle');
} catch (e) {
  bail(e.message);
}
