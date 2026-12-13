// mutation-gate-tree.mjs: whether a run may mutate the checkout itself (cargo-mutants --in-place,
// docs/decisions/0136), and the check that the checkout is then still the commit it was. It must
// not know which mutants run or how a run is judged, and it never writes or restores a file.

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

// The commit checked out and every path that differs from it, untracked files included; ignored
// ones, target/ among them, are not the tree under test.
const state = () => {
  const head = git(['rev-parse', 'HEAD']);
  // Without --no-optional-locks git may rewrite the index, which build.rs watches.
  const changes = git(['--no-optional-locks', 'status', '--porcelain', '--untracked-files=all']);
  if (head === null || changes === null) bail('could not read the state of the checkout');
  return { head: head.trim(), changes: changes.split('\n').filter(Boolean) };
};
const shown = (changes) => {
  const more = changes.length > LISTED ? `\n  and ${changes.length - LISTED} more` : '';
  return changes.slice(0, LISTED).map((line) => `\n  ${line}`).join('') + more;
};

// Ends the run, before anything has touched the checkout, where it is not clean: an in-place run
// could not tell its own leftovers from such changes, and could lose them. Otherwise returns
// `unchanged(after)`, which ends the run, failed, unless the checkout is still that commit with
// nothing changed or added; `after` says in the message what has just run.
export const holdTree = () => {
  const before = state();
  if (before.changes.length > 0) {
    bail(`an in-place run mutates the checkout, which has changes of its own, so nothing was run:${shown(before.changes)}`);
  }
  return (after) => {
    const now = state();
    if (now.head === before.head && now.changes.length === 0) return;
    const what = now.changes.length > 0 ? shown(now.changes) : `\n  HEAD moved from ${before.head} to ${now.head}`;
    bail(
      `after ${after}, the checkout is not as it was, so nothing run on it can be trusted and nothing is recorded ` +
        `(a mutant left in a source, or a file a test or a mutant wrote):${what}`,
    );
  };
};
