# 0100. The rate counts a reply from when its line is first read

Date: 2026-12-10
Status: superseded in part by 0102

## Context

A reply's line reaches the transcript long after the `timestamp` it carries: a median of 9 s
and up to 42 s on live transcripts, longest for long replies. The rate averaged 30 s by that
timestamp, so such a reply was partly or wholly missed. In one 4 minutes, 2 of 8 subagent
replies, holding 31% of the output, arrived over 30 s old, and 48% of the seconds with agents
writing showed 0 t/s. This takes over from record 0042, whose following of subagent files it
keeps except as said here.

## Decision

A line that arrives while its file is followed counts from when ccworld first reads it. A line
the first read of a file finds (at start-up, or in a file picked up late) counts at its own
time, as does one stamped more than 5 minutes ago. This holds for the session's own transcript
and its subagents'. Everything else a transcript says, `% of usage` among it, still goes by the
line's time.

Subagent files are still found as record 0042 says (every 5 s, two levels deep, no symbolic
link, at most 32, newly followed only if written in the last 60 s, and only for the rate), but
a followed file is now kept until it has been quiet for 10 minutes, because nothing is written
while a reply is generated.

## Alternatives

- **A longer span for every reply.** The rate would be slower to rise and fall, and a reply
  later than the span would still be lost.
- **The file's modification time.** One time for every line read together, and it says nothing
  that the time of the read does not.
- **Every line read counting as new.** A restart would show the last minutes as one burst.

## Consequences

The rate is late by as much as the file is, and then whole. A file read after ccworld could not
poll (the machine asleep) can show up to 5 minutes of replies at once, for 30 s. While one
reply is being generated nothing is in the file, so a busy session can still read 0 t/s.
