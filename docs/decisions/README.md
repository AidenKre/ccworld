# Decision records

A decision record is a short note on one choice that constrains future code: a module
boundary, a file format, a protocol, one dependency chosen over another. It exists so that
whoever meets the constraint later, person or agent, can learn why it is there before
deciding whether it still should be.

Write one when a choice would be expensive to reverse or would look arbitrary without its
reason. Do not write one for anything the code or `CONSTRAINTS.md` already explains.

## Format

One file per decision, named `NNNN-short-title.md`, numbered in order. Keep it under a page.

```markdown
# NNNN. Title, as a statement of what was decided

Date: YYYY-MM-DD
Status: accepted | superseded by NNNN

## Context
What forced a choice. Facts and measurements, not opinions.

## Decision
What was chosen, in one or two sentences.

## Alternatives
What else was considered and why it lost.

## Consequences
What this makes easy, what it makes hard, and what would be a reason to revisit it.
```

A record is never edited to say something different. When a decision changes, write a new
record and mark the old one superseded.
