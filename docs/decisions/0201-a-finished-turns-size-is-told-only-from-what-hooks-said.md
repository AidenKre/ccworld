# 0201. A finished turn's size is told only from what hooks said

Date: 2026-12-24
Status: accepted

## Context
The panel says when a session finished but not whether that was a question answered or an hour
of edits. The tracker keeps a turn's start only while the turn runs, and that start may be no
more than the time ccworld first saw the session busy. The edits kept for clashes carry a file
and a time, 64 files a session.

## Decision
A turn has a time only when a hook told both its prompt and its `Stop`. Its files are the kept
edits since that prompt, so they are told only with the time, and none seen is not told as zero.
When all 64 kept files are the turn's, the count reads `64+`.

## Alternatives
- **The session file's status times or the transcript's turn end.** Sessions without hooks would
  get a size, from times that can be a poll or a restart off.
- **A count kept per turn in the tracker.** Exact past 64 files, at the price of a second record
  of the same edits.

## Consequences
Sessions without hooks show no size. Files changed by shell commands are never counted.
