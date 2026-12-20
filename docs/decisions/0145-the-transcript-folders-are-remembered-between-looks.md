# 0145. The transcript folders are remembered between looks

Date: 2026-12-13
Status: accepted; superseded in part by 0172

## Context
A real 7 h run with about 7,700 transcript files (most under `<project>/<session>/subagents/`)
spent 2.07% of a core and had a tick p99 of 22.5 ms (budget 10). Two things walked the whole
tree again and again: the frame thread's `Subagents::scan` every 5 s (a stat of each agent file
of each live session), and the token worker's listing every 10 s (a stat of each file, a second
stat of each agent file, a path comparison with the ledger). A synthetic archive of 7,700
files with three live sessions, one with 1,500 agent files, shows both:

- the frame thread's poll: p50 7 us, p90 191 us, p97 5,747 us (the slow polls every 5 s);
- the whole process, idle: 0.205 Ginstr/s, about 1.4 to 2% of a core on a loaded machine.

The other jobs of the 5 s tick (usage, hooks, points, prune, sessions, events) cost 18 to
50 us each on that load, so the scan was the whole of it.

## Decision
`claude::transcript::tree::Tree` keeps each folder with its modification time and the packed
names of its wanted files. A folder whose time has not changed is not read again. A file
written within 15 minutes is stat-ed at every look; each other file at one look in six, the
look chosen by a hash of its name, so the order a folder lists in does not matter. A folder
changed within 2 s is read again at the next look. The frame thread's scan and the token
worker's listing both use it. A pass of the worker that follows one that read everything is
offered only what the tree stat-ed; any other pass lists everything, as before.

## Alternatives
Watching the folders with the platform's change notices: needs `unsafe` or a crate, and the
growth of a file does not change its folder either way. Stat-ing everything less often:
a new file or a growth would then be late for everything, not only for old files. Keeping only
a list of paths: still a stat of each at each look, which is the cost.

## Consequences
After: poll p97 688 us, and 0.084 Ginstr/s for the process (frame-thread step and worker step
measured on their own commits). What a person may see later than before: an agent file quiet
over 15 minutes and then written again is followed up to 30 s later (6 scans of 5 s) and the
worker counts its growth up to 60 s later (6 passes of 10 s); so does a file the worker could
not read and tries again. New files, removals and anything written within 15 minutes are as
fast as before. The worker still looks for vanished files when the tree saw one go and every
10 minutes. A fix to the tree needs the tests of both users. Revisit if the sweep length
(`ROUNDS`) or the warm window must differ between the two.
