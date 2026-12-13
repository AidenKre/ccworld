// mutation-gate-tree.mjs: whether a run may mutate the checkout itself (cargo-mutants --in-place,
// docs/decisions/0136), and the check that the checkout is then still the commit it was. It must
// not know which mutants run or how a run is judged. It restores no file, and removes only
// untracked paths that were not there when the run began.

import { rmdirSync, rmSync, unlinkSync } from 'node:fs';
import { bail, git, localJobs } from './mutation-gate-common.mjs';

// The changed paths a failure lists; a mutant that writes junk can leave thousands.
const LISTED = 20;

// Whether this run was asked to mutate the checkout. CI's jobs ask with MUTATION_IN_PLACE=1; it
// is honoured only on a GitHub runner, whose checkout is thrown away, and never in a local run
// (MUTATION_JOBS): a run that is killed leaves a mutant in the source it was mutating.
export const inPlaceAsked = () => {
  const mode = process.env.MUTATION_IN_PLACE ?? '0';
  if (!['0', '1'].includes(mode)) bail('MUTATION_IN_PLACE must be 0 or 1');
  return mode === '1' && process.env.GITHUB_ACTIONS === 'true' && !localJobs;
};

// Git's names are bytes, which need not be UTF-8: latin1 keeps each one as a character, so that the
// path removed is the path git named.
const bytes = (name) => Buffer.from(name, 'latin1');
// A name as a line of the log: quoted, so that no character in it can start a line of its own,
// which the runner could read as a command.
const printed = (name) => JSON.stringify(bytes(name).toString('utf8'));

// The environment of the builds and tests run in the checkout: git looks for a repository no higher
// than `top`, so that from a crate it finds none and build.rs names the build `unknown`, as in a
// copy. Otherwise a mutant would be built as `<commit>-dirty` and the confirm step as `<commit>`,
// and a test failing only on the first would catch every mutant.
export const placedEnv = (env, top) => ({ ...env, GIT_CEILING_DIRECTORIES: top });

// The commit checked out and every path that differs from it, untracked files included; ignored
// ones, target/ among them, are not the tree under test. Each change is git's two letters of
// state, a space and the path; a renamed file's old path follows as an entry of its own.
const state = () => {
  const head = git(['rev-parse', 'HEAD']);
  // Without --no-optional-locks git may rewrite the index, which build.rs watches.
  const changes = git(['--no-optional-locks', 'status', '--porcelain', '-z', '--untracked-files=all'], { encoding: 'latin1' });
  if (head === null || changes === null) bail('could not read the state of the checkout');
  return { head: head.trim(), changes: changes.split('\0').filter(Boolean) };
};
const untracked = (change) => change.startsWith('?? ');
const shown = (changes) => {
  const more = changes.length > LISTED ? `\n  and ${changes.length - LISTED} more` : '';
  return changes.slice(0, LISTED).map((c) => `\n  ${c.slice(0, 2).trim()} ${printed(c.slice(3))}`).join('') + more;
};

// Removes one untracked path as git named it, then the directories that leaves empty; a fresh
// checkout has none of its own. A link is removed, never what it points to. A name ending in "/"
// is a repository of its own, which git does not look into.
const remove = (path) => {
  if (path.endsWith('/')) rmSync(bytes(path.slice(0, -1)), { recursive: true });
  else unlinkSync(bytes(path));
  const parts = path.replace(/\/$/, '').split('/');
  while (parts.length > 1) {
    parts.pop();
    try {
      rmdirSync(bytes(parts.join('/')));
    } catch (e) {
      if (e.code === 'ENOTEMPTY' || e.code === 'ENOENT') return;
      throw e;
    }
  }
};

// Ends the run, before anything has touched the checkout, where it is not clean: an in-place run
// could not tell its own leftovers from such changes, and could lose them. Otherwise returns
// `unchanged(after)`, run from the top of the checkout; `after` says in its messages what has just
// run. It ends the run, failed, where HEAD moved or a tracked file differs from it. Paths that are
// merely new, it names and removes, and ends the run only if that does not leave the tree clean.
export const holdTree = () => {
  const before = state();
  if (before.changes.length > 0) {
    bail(`an in-place run mutates the checkout, which has changes of its own, so nothing was run:${shown(before.changes)}`);
  }
  const changed = (after, how, { head, changes }) =>
    bail(
      `after ${after}, the checkout is ${how}, so nothing run on it can be trusted and nothing is recorded ` +
        `(a mutant left in a source, or a file a test or a mutant wrote):${head === before.head ? shown(changes) : `\n  HEAD moved from ${before.head} to ${head}`}`,
    );
  return (after) => {
    const now = state();
    if (now.head !== before.head || !now.changes.every(untracked)) changed(after, 'not as it was', now);
    if (now.changes.length === 0) return;
    for (const path of now.changes.map((c) => c.slice(3))) {
      console.log(`mutation-gate: removing the untracked path ${printed(path)}, which was not there before ${after}`);
      try {
        remove(path);
      } catch (e) {
        bail(`could not remove ${printed(path)} from the checkout: ${e.code ?? e.message}`);
      }
    }
    const left = state();
    if (left.head !== before.head || left.changes.length > 0) changed(after, 'still not as it was', left);
  };
};
