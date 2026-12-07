# 0025. The keeper is a real Claude Code session in a terminal tab

Date: 2026-12-07
Status: accepted

## Context

The keeper briefs the owner on their other sessions and relays instructions to them, each
message approved first. Observed on Claude Code 2.1.337, in throwaway sessions:

- `--setting-sources ""` with a generated `--settings` and `--tools SendMessage,ListAgents`
  keeps the inbox working; `--restricted` does not (no replies).
- A `permissions.ask` rule on `SendMessage` creates the approval prompt. Without it,
  SendMessage never prompts in default mode.
- The prompt shows the target and the full text.
- Its "don't ask again" option writes an allow rule to `.claude/settings.local.json`, but ask
  beats allow, so on its own the option does nothing.
- Inside a git repository that file is at the root of the main repository, also when the
  session runs in a linked worktree; outside a repository it is in the working directory. The
  option's own wording names the working directory either way.
- The option does not rewrite a file that already holds the rule.
- A `PermissionRequest` hook that answers `allow` skips the prompt. A hook that exits
  non-zero with no output, prints garbage, times out or is missing leaves the prompt up. An
  `allow` printed before a non-zero exit still counts.
- An idle target wakes on a message and can reply without a prompt.
- A busy target reads the message after its running tool returns, in the same turn, with one
  Stop at the end: there is no "started" signal, and a Stop is not proof a job is done.
- Two live sessions with one name make the send fail with `name [ref]` choices.
- `UserPromptSubmit` fires on peer messages, the text wrapped in
  `<cross-session-message from= from-name= from-mode=>`. Its `additionalContext` reaches the
  model, cut at about 10,000 characters.
- `PostToolUse` for `SendMessage` has a `msg_id` but no target pid.
- A session name is verbatim, unbounded text that reaches the keeper's context, so the
  approval prompt is the defence.

## Decision

The keeper is a real Claude Code session in a terminal tab, launched with a `--settings` file
ccworld generates and, while safety is on, the flags 0026 lists, `--setting-sources ""` and
`--tools SendMessage,ListAgents` among them. "Don't ask again" works, covers every send with no
limit, and lasts only while ccworld is running: while safety is on, the ask rule is always
present and the hook is what honours the choice.

## Alternatives

- **`--restricted`.** The keeper gets no replies.
- **Typing into the target's terminal.** Keystrokes land in whatever the target's screen shows
  at that moment, which ccworld cannot know. Claude Code's own cross-session messaging
  delivers the text without typing.
- **A chat inside ccworld driving `claude -p`.** Not now, since the tab already gives the chat
  and the approval prompt; possible later.

## Consequences

ccworld draws no chat or approval screen of its own. It has to delete the saved rule at each
start, where Claude Code writes it, or an old rule outlives the run and a new "don't ask again"
leaves it unchanged. The hook must look in that same place, and print `allow` only after every
check. Revisit if messaging, the prompt, rule precedence or the hook's fail-to-prompt behaviour
changes in a later Claude Code, or if approving in a separate tab proves too clumsy.
