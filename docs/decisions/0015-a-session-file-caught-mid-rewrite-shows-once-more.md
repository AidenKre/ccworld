# 0015. A session file caught mid-rewrite shows its last good content once more

Date: 2026-12-05
Status: accepted

## Context

Claude Code rewrites `<pid>.json` in place, so a read can land on a half-written file. R10
says a damaged file skips only that session. Skipping it for one read dropped the session's
trackers and made it flicker out of the fleet and back.

## Decision

`SessionReader` shows the last good content of a file whose text fails to parse, for that
one read. The failed read is what it remembers, so a file that stays damaged is skipped at
the next read, which is what R10 asks for after one poll of grace. Only a parse failure, or
bytes cut inside a character, earns this. A file over 64 KiB or naming a pid other than
its own is skipped at once, as R10 says: neither is a rewrite caught half way.

A liveness probe that cannot run (spawn failure, timeout) is likewise given three tries: the
last answer stands for two failures in a row and is dropped at the third, so a `ps` that
hangs on every call hides sessions instead of showing dead ones for ever. Pruning never takes
the answer for granted while probes fail: it keeps the events of every session whose file
is still on disk, so a live session's blocked state survives a hung `ps`.
