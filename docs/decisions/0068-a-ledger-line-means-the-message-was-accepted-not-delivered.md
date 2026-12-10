# 0068. A ledger line means the message was accepted, not that it was delivered

Date: 2026-12-10
Status: accepted

## Context

`ccworld keeper-hook sent` writes a ledger line (0032, 0067) when a `SendMessage` result does not
say it failed. On Claude Code 2.1.339 a send to a target whose `crossSessionInbound` is `hold`
returns `success: true` and a `msg_id`, as a delivered send does (0037). A
`[Cross-session delivery notice]` naming that `msg_id` arrives in the sender later, as a
`UserPromptSubmit`, saying the message was not delivered. Claude Code's documentation says a
bypass-permissions target holds such messages and by default drops them after five minutes.
Nothing reads the ledger yet, and the notice's wording is not documented.

## Decision

A ledger line promises only that Claude Code accepted the message for the target's inbox: the
send did not fail, and `msg_id` is the id it gave. It says nothing about whether the target
received, held, refused or dropped it. ccworld does not read delivery notices, and does not
mark lines after they are written. A reader that needs delivery must not infer it from a line.

## Alternatives

- **Mark the line when a notice arrives.** The status hook would parse undocumented text inside
  a prompt and rewrite or append to the ledger from a second hook, for a reader that does not
  exist yet. A held message may also be released later, so a mark written at the notice could
  itself turn out wrong.
- **Hold the line back until delivery is known.** Nothing reports a delivery, so the line would
  never be written.

## Consequences

The ledger stays one line per accepted send, written once, with no message text. A future
reader that shows sends must call them sent, not delivered. Reading notices becomes worth
doing when something acts on delivery; that change supersedes this record and needs the notice
format confirmed against a live payload first.
