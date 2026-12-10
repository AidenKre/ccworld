# 0090. The token history keeps the start size, the cold write, subagent input and the repository

Date: 2026-12-10
Status: accepted

## Context

A weekly token report (#287) needs, per session, how large it started, how much cache cold
requests wrote again, the full share subagents used (record 0081 gave only their output) and
which repository the work was in: worktrees of one repository show as separate folders.
Record 0082 set the way a bucket keeps more than its tally: beside it, in new members, with
the seven-number tally and the three-element detail array unchanged, because a ccworld that
reads an array of another length sets the whole file aside.

## Decision

`ccworld tokens --json` prints six more fields on each session row, kept as follows.

- **`start_context`**: input + cache write + cache read of the session's first reply outside
  subagents (not a top-up), whatever window is asked for. Saved once per session as `"start":N`
  and never changed: a reply known to the ledger is not counted again, so a resumed or forked
  file that copies earlier replies cannot move it. A session whose first reply was counted
  before this change has none: its tallies exist and `start` is missing, so it loads as
  *lost*, and no later reply stands in for it. A session with tallies that has had no such
  reply yet (only subagent replies) is saved as `"start":false`, so it does not become lost at
  its next load. The field is left out for a lost or unseen start.
- **`cold_write`**: the sum, over the window, of the cache-write tokens of the requests counted
  in `cold` (record 0045's judged requests, `is_cold`). A top-up and a request that could not
  be judged add nothing.
- **`subagent_input`, `subagent_cache_write`, `subagent_cache_read`**: the parts of `input`,
  `cache_write` and `cache_read` that subagents used, over the window; a top-up of a subagent's
  reply adds as it does to the totals.
- **`repo`**: the name of the folder that holds `.git` above the session's latest working
  directory, found by reading files only (`claude::repo`, no `git`). For a linked worktree,
  whose `.git` is a file `gitdir: <main>/.git/worktrees/<name>`, it is the folder holding the
  main repository's `.git`; for a bare repository holding worktrees, its own folder name; for
  a submodule's `.git` file, the folder holding it. It is absent when there is no repository,
  the directory is gone, or a `.git` file points nowhere. Only the name is saved (`"repo"` in
  the session's object) and printed, never a path. A directory is looked in once per session
  until the session's working directory changes; a directory with no repository keeps the name
  already found.

How they are kept. `cold_write`, `subagent_input`, `subagent_cache_write` and
`subagent_cache_read` are new fields of `Detail`, so an hour folds into its day with them
(record 0082). They are saved in a new member of the session's object,
`"more":{"hours":{"<h>":[cold_write,sub_in,sub_cw,sub_cr]},"days":{...}}`, only for buckets
where one is not 0; a bucket with them and no detail array gets one on loading. `"repo"` and
`"start"` are new members of the session's object. The version stays 1.

## What is missing before the change

Nothing is read again from the past. Hours counted before this version have no `cold_write`
and no subagent input, cache write or cache read (they read 0), and a window reaching back
over the upgrade undercounts them; the totals and their `subagent_output` are unchanged. A
session that began before the change has no `start_context`; its `repo` appears when its
next reply is counted. A session whose replies were read only by the keeper's prompt hook
has no `repo` until it replies again while ccworld is running, and one that never replies
again keeps none. The hook counts transcript lines but does not look for the repository,
because walking folders would hold up the user's prompt. A history saved before this change
loads with every total unchanged, and saved again by this version it is the same file with
the members added only where there is something to say.

## Alternatives

- **More numbers in the tally or the detail array.** An older ccworld would set the whole file
  aside as damaged (record 0082).
- **Taking the first reply by time from every file.** It would need the transcripts of the
  past; the first reply counted is the first one read, oldest file first (record 0045).
- **Running `git rev-parse --git-common-dir`.** Out of scope: it spawns a process per
  directory, and the files it reads are the ones read here.
- **Saving the working directory.** A path says where a person works; a name does not.

## Consequences

- An older ccworld reading a file saved by this one keeps every tally and id, ignores `more`,
  `repo` and `start`, and drops them at its next save.
- The file grows by about 30 bytes for each bucket with a subagent or cold write, and by a
  name and a number for each session.
- A session read for the first time by this version while only a subagent's file has been read
  has no start yet; the first reply of its own file sets it.
