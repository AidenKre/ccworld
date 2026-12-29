# 0192. A session that a plan limit stopped is marked cut off

Date: 2026-12-24
Status: accepted

## Context
A plan limit stops a turn wherever it is. When the limit lifted, the session went back to
plain idle, so nobody could tell which sessions had stopped in the middle of their work.
Claude Code can be set to go on by itself once a limit lifts.

## Decision
A session that is still at rest two minutes after its limit lifted, and was not looked at, is
`cut off`. It needs the person: it is counted in the top bar, comes last in the `Tab` queue
and has its own entry in the logbook. It stops being so when it works again, ends or is
visited. It sends no notice.

It goes on working when a hook says so, or when its session file says busy with a change
after the reset. `status --json` calls it `idle`: it reads once, so it never sees a limit lift.

## Alternatives
Marking it at the lift would flash the mark on every session that Claude Code resumes. A
notice would be a fourth kind, and the owner chose three. Keeping it `limit` past the reset
says something that is no longer true.

## Consequences
The mark is held in memory: a ccworld started after the lift marks nothing. A ship cut off
looks like an anchored one; its label and panel tell them apart.
