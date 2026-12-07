---
name: write-issue
description: Writes and manages GitHub issues for this repository so an agent with no memory can finish each one. Use when breaking a goal into issues, opening or editing an issue, planning a multi-issue effort, deciding whether to suggest a GitHub Projects board, or handing an issue to an agent.
---

# Writing and running issues

An issue here is a spec, not a note. The body must be enough, with `AGENTS.md` and `CONSTRAINTS.md`, to finish the work.

## The form

`.github/ISSUE_TEMPLATE/task.yml`. Sections, in this order, each a `##` heading:

1. What needs to happen
2. Why
3. Where
4. Out of scope
5. Requirements (a numbered list)
6. Acceptance criteria (`- [ ]` items)
7. Tests to write
8. Merge criteria (the standard lines, copied unchanged from the form)
9. Blocked by / blocks (a `Blocked by:` line: issue numbers or `none`)
10. If stuck

`gh issue create --body-file` skips the form, so check the body before opening it:
`node scripts/lint-issue.mjs < body.md`. The same check runs when an issue is opened or edited, and labels a failing one `needs-spec`. Issues labelled `tracking` (parents) are not checked. In a draft, `{{K<n>}}` stands for an issue number not yet known; replace it once the issue exists.

## Specificity checklist

Before opening, check every item:

- Each requirement is decidable by a test or a command. Replace "works", "clean", "handles errors" with the case and the expected result.
- Each acceptance criterion names what decides it: a backticked command or path, a test, or CI.
- Reuse is named: say which existing module to use so the agent does not write a second one.
- Out of scope lists what a reasonable agent might add.
- Nothing private: no home-directory paths, email addresses, names, session text or transcripts (the repository is public).
- Nothing left undecided in the text.
- At most 900 words, not counting the merge criteria. If it needs more, split it.
- Blocked-by is both written in the body and set as a GitHub link.

The lint checks the shape. Whether a criterion is a good one is for you to judge.

## Running them

- Claim rule: the coordinator assigns the issue and adds `claimed` before starting an agent. One agent per issue.
- Pass the issue body inline in the agent's prompt. The agent does not fetch it.
- The agent skips comments and the timeline unless it is pointed to one. A change to the spec is made in the body.
- Keep a local index so planning never re-reads bodies. Regenerate it, do not edit it by hand (`.notes/` is not tracked):

  ```sh
  mkdir -p .notes && gh api graphql -F owner='{owner}' -F name='{repo}' -f query='query($owner:String!,$name:String!){repository(owner:$owner,name:$name){issues(first:100,states:OPEN){nodes{number title labels(first:5){nodes{name}} blockedBy(first:10){nodes{number state}}}}}}' --jq '.data.repository.issues.nodes[] | "#\(.number) \(.title) [\(.labels.nodes|map(.name)|join(","))] blocked-by: \(.blockedBy.nodes|map(select(.state=="OPEN")|"#\(.number)")|join(" "))"' > .notes/issue-index.md
  ```

- Never weaken a check to close an issue. An agent that cannot meet a criterion comments and stops.

## When to suggest a GitHub Projects board

Suggest one, in one line and only once per effort, when any of these holds:

- a parent issue has four or more sub-issues;
- a blocked-by chain is more than two deep;
- two or more agents will work in parallel;
- the effort will span more than a day.

Do not create it without the owner's yes. Creating one needs the `project` scope on the GitHub token (`gh auth refresh -s project`, which the owner runs). Put the parent and its sub-issues on it with the default Status column. The board is for the owner's view; agents do not read it.
