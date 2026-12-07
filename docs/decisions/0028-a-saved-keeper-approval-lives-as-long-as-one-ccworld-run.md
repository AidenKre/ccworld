# 0028. A saved keeper approval lives as long as one ccworld run

Date: 2026-12-07
Status: accepted

## Context

"Don't ask again" on the keeper's send is saved to a file that outlives ccworld (0025), and
Claude Code does not rewrite a file that already holds the rule. Something has to say which
saved rules belong to the ccworld now running.

## Decision

`keeper-run.json` in the state directory, mode 0600:

```json
{"pid":0,"start_s":0,"written_ms":0}
```

`pid` and `start_s` name the ccworld that wrote it; it is live only while `procs::alive`
accepts the pair. `written_ms` is when it was written, in milliseconds since the epoch. A live
record is never rewritten. A rule file not modified since `written_ms` is from before the run,
and its `SendMessage` allow is removed at start and before the keeper is launched. The owner
removes the allow and the record when it quits. Whatever honours a rule needs a live record.

## Alternatives

- **A time in the settings file.** It is Claude Code's file, and it writes the rule alone.
- **Delete the rule at every start.** Opening a second window would reset the first's approvals.

## Consequences

A crash leaves a record that is not live, so nothing is honoured until a ccworld starts again.
When the owning window quits, the others have no record until one of them launches the keeper,
so until then every send is asked about. The age test is the whole file's, not the rule's.
