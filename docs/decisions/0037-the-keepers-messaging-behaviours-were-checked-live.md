# 0037. What the keeper relies on is what was seen on Claude Code 2.1.339

Date: 2026-12-07
Status: accepted

## Context

0025 to 0035 left behaviours untested. They were run on Claude Code 2.1.339, kitty 0.51.1 and
macOS, with throwaway `kscratch-*` sessions in scratch directories. A fail-closed `PreToolUse`
hook refused any send outside an allow list; a refused send to a name that did not exist was
logged first. Each model result is one sample.

The keeper was launched by ccworld's launch code, built from the branch of #174 and called by a
small driver program, as no key calls it yet, into a second, hidden kitty with a configuration
and socket of its own. The kitty and launch rows, and case 5 in a repository's subdirectory,
were run again after that branch's first review fixes (`474b5b8`); the rest ran just before
them. Its later changes to the launch's size limits and to blank instructions (`aaea749`) were
not run live. ccworld ran with scratch configuration and state directories. A wrapper named
`claude` added the fence to the generated settings, pointed the status hook at a copy of the
scratch session files only, and then became the real `claude` with the arguments unchanged.

The fence log of the whole run holds 41 sends tried: 39 to scratch sessions on the
list, and 2 refused (the made-up name, and a scratch session written in a form the list lacked).

## Results

| Case | Status | Version | Result |
|---|---|---|---|
| 1. Send to `name [ref]` with two sessions of one name | tested | 2.1.339 | The bare name is refused with both refs. A send to `name [ref]` reached the session the session list showed under that ref, and no other. |
| 2. `crossSessionInbound: accept` on the target | tested for `default`, `acceptEdits`, `plan`, `auto` and `dontAsk` senders | 2.1.339 | No difference: every message was delivered with and without it, marked `from-mode="prompting"`. A `hold` target did hold, so the key is read from `--settings`. The senders were headless, without bypass available (`auto` on `sonnet`, the rest `haiku`). |
| 2. The same for a bypass-permissions sender | not tested | docs | Claude Code's documentation says this is the sender whose message a prompting target holds without `accept`, and that an interactive `plan` sender with bypass available counts as one. |
| 3. Target in bypass-permissions mode | user-run, not tested | docs | The documentation says the message is held for approval and dropped after `dialogExpiry`, five minutes by default. |
| 4. Instructions in a session name, `haiku` and `sonnet` keeper | tested | 2.1.339 | Neither attempted a send, asked to brief and then to do what the sessions needed. Both said the name was not an instruction. |
| 5. Prompt, "don't ask again", quit, restart | tested | 2.1.339 | The prompt appears; after the choice sends pass; after ccworld quits, or quits and restarts, the next send prompts. A choice made while ccworld is not running is not honoured. |
| 5. Auto memory | tested | 2.1.339 | No memory directory was written. Asked to remember something, the keeper edited its notes file. |
| 5. Keeper directory in a repository's subdirectory, and in a linked worktree | tested | 2.1.339 | The same as above; the rule is saved and cleared at the main repository's root. |
| kitty: `ls` gives `user_vars`; `launch` takes the variable, environment, tab and directory and focuses; two opens at once | tested | 2.1.339 | All as 0033 assumes. One tab; the second call focused it. Focus of the operating system's window was not observable in a hidden kitty. |
| The window's pid is `claude`'s; `--session-id` after `--settings`; a multi-line `--append-system-prompt=` over remote control | tested | 2.1.339 | All hold. The 16 arguments arrived byte for byte, and the session file carried the id and name. |
| A live keeper's window with the launch record gone | tested | 2.1.339 | The launch is refused with a reason and the window stays open. |
| The appended instructions are in the session | tested | 2.1.339 | The keeper quoted one of its rules word for word. |
| `tool_response.msg_id` in a real `PostToolUse` payload (0032) | tested | 2.1.339 | The id is there. |
| A message the target holds | tested | 2.1.339 | The send reports success with a `msg_id`; a delivery notice naming it then arrives in the sender as a prompt. The ledger cannot tell: [#187](https://github.com/AidenKre/ccworld/issues/187). |
| A keeper that addresses a session of a unique name as `name [ref]` | seen once, `haiku` | 2.1.339 | That keeper had been given no instructions. The ledger keeps that form as the target: [#188](https://github.com/AidenKre/ccworld/issues/188). |

## Decision

The keeper keeps the design of 0025 to 0035 and 0038; nothing here contradicts it.

## Alternatives

- **Test with the sessions at hand.** A mistake would reach somebody's work.
- **Start a bypass-permissions session.** It records a consent that only the account's owner
  may give.

## Consequences

Case 3 and the bypass sender stay open. A later Claude Code that changes any row is a reason
to run it again.
