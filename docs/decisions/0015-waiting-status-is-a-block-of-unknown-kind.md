# 0015. A `waiting` session status is a block of unknown kind

Date: 2026-12-05
Status: accepted

## Context
A session with no hook events had no way to be `Blocked`: nothing said it waited on the
person. Claude Code 2.1.337 writes `waiting` to `sessions/<pid>.json` while it waits on the
user, and a real approval produced the statuses idle, busy, waiting, busy, idle.

## Decision
Without hook events, status `waiting` is `Blocked` with `BlockReason::Waiting`, a kind that
names no tool or question. It is labelled `waiting <age>`, sits in the Tab queue and sends the
usual notification. The next `busy` makes the session `Working`, the next `idle` makes it
`Done`. A session that has sent hooks ignores the status and keeps using its events.

## Alternatives
Mapping `waiting` to `Permission("permission")`: the file does not say it is a permission, and
a question or a plan would be mislabelled.

## Consequences
Every place that matches on `BlockReason` handles one more case. Nothing else infers a block
without hooks.
