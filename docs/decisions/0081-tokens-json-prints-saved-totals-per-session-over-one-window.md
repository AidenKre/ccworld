# 0081. `ccworld tokens --json` prints the saved token totals per session over one window

Date: 2026-12-10
Status: accepted

## Context

Scripts that report token use would otherwise read Claude Code's transcripts a second time.
ccworld already keeps per-session totals in `tokens/history.json` (record 0045): hourly for
eight days, then per local day. The token table sums them over its steps (`tokens/range.rs`).
Scripts will parse what the command prints, so its shape is an interface. Record 0062 set the
pattern for `usage --json`.

## Decision

`ccworld tokens --json` and exactly one window: `--range STEP` (a step of the token table:
`1h` to `24h`, `2d` to `7d`, `2w` to `4w`, `2mo`, `3mo`, `6mo`, `12mo`, `all`), `--since S
[--until S]` (Unix epoch seconds; up to now without `--until`), or `--plan-window` (the seven
days up to the saved `resets_at` of the seven-day plan window, taken from the newest status
line snapshot that has one, so a newer snapshot with only a five-hour window does not hide it).
It prints one line, exit 0:

```json
{"window":{"kind":"range","range":"5h","from":1699981200,"until":1700002800},"age_ms":10000,"complete":true,"short":false,"sessions":[{"id":"11111111-2222-3333-4444-555555555555","name":"harbour","folder":"shipyard","repo":"fleet","keeper":false,"start_context":4096,"input":11,"cache_write":22,"cache_read":303,"output":45,"subagent_input":3,"subagent_cache_write":4,"subagent_cache_read":5,"subagent_output":15,"cold":1,"cold_write":7,"judged":4,"requests":5,"compactions":1,"models":{"claude-alpha":{"input":10,"cache_write":20,"cache_read":300,"output":40},"unknown":{"input":1,"cache_write":2,"cache_read":3,"output":5}},"helpers":[{"label":"Explore","model":"claude-alpha","input":3,"cache_write":4,"cache_read":5,"output":15,"requests":1}],"context":{"under_50k":3,"from_50k":1,"from_100k":1,"over_150k":0,"largest":120000},"started_by":{"user":{"requests":4,"input":7,"cache_write":16,"cache_read":295,"output":25},"session":{"requests":0,"input":0,"cache_write":0,"cache_read":0,"output":0},"task":{"requests":1,"input":3,"cache_write":4,"cache_read":5,"output":15},"other":{"requests":0,"input":0,"cache_write":0,"cache_read":0,"output":0}},"tools":{"Read":{"calls":3,"result_tokens":12000,"large_results":1}},"repeat_reads":1}]}
```

- `window` names the window summed: `kind` (`range`, `since` or `plan_window`), `range` for a
  range, `from` and `until` in epoch seconds. `from` is left out for `all`. A range is summed
  as the table sums it, so a day step starts at a local midnight; `until` is the end of the
  current hour.
- Any other window starts at the whole hour its start falls in and ends at the end of the hour
  its end falls in: the history holds whole hours, so an hour counts whole or not at all. A
  start before the hourly history (the first whole hour eight days back) is refused, because
  older time is folded into local days that cannot be cut at an hour; `--range` reaches it.
  An `--until` not after its `--since` is refused as given, before either is rounded, so two
  instants in one hour given the wrong way round do not become that whole hour.
- `age_ms` is how long ago the history file was saved. It is left out when the file's time
  cannot be read (or is before 1970), rather than given as 0, which would claim the totals are
  fresh. `complete` is false until the first
  reading of every transcript has finished. `short` is true when the window reaches back before
  the history begins.
- `sessions` are those with anything in the window, most output first, then by id: `id`,
  `name` (empty when unnamed), `folder` (the last component of the working directory, or
  empty), `repo` (the git repository's name; left out when not known), `keeper`,
  `start_context` (left out when not known) and `input`, `cache_write`, `cache_read`,
  `output`, `subagent_input`, `subagent_cache_write`, `subagent_cache_read` and
  `subagent_output`. Subagents' tokens are already inside their session's four totals; each
  `subagent_` field is the part of that kind they used. Then `cold` and `judged` (cold
  requests and the requests that could be judged, as record 0045 counts them), `cold_write`
  (the cache written by the cold ones), `requests` (replies counted, each once),
  `compactions`, and `models`: an object of the four kinds by model name as the transcript
  names it, whose parts add up to the four totals, with whatever no model accounts for under
  `unknown` (left out when nothing is). How these are kept, and why older hours have none of
  them, is record 0082; what `repo`, `start_context`, `cold_write` and the three `subagent_`
  fields mean, and what time before them lacks, is record 0090. Last come `helpers` (one
  object per helper with its `label`, `model`, four kinds and `requests`), `context` (requests
  by the size of their context, and the `largest`) and `started_by` (requests and four kinds by
  what started them: `user`, `session`, `task`, `other`), `tools` (by tool name: `calls`,
  `result_tokens` and `large_results`) and `repeat_reads` (reads of a file already read);
  record 0092 says what they mean and what time before them lacks.
- With no history, no state directory or no usable `HOME` it prints `{}` and `ccworld: no
  token history is saved` on standard error, exit 0. A state or `tokens` directory open to
  other users prints `{}` and `ccworld: state directory is not private to you; token history
  not read`, exit 0.
- A window refused (before the hourly history, ending before it starts, no seven-day plan
  window saved, or one whose `resets_at` is not in the future, which would sum a week that has
  ended as if it were the current one) prints nothing on standard output, one line on standard
  error, exit 1.
- It reads the history as last saved, without its lock, and reads no transcript. It writes,
  locks and sets aside nothing, so the totals are as fresh as the last save: ccworld saves
  while it runs, and the keeper's hook when the keeper is prompted.

## Alternatives

- **Reading the transcripts or updating the history first.** It would make the command slow,
  make it a writer that must take the lock, and duplicate the worker. Out of scope; `age_ms`
  tells the script how fresh the numbers are.
- **Summing day totals for an arbitrary window.** A day cannot be cut at an hour, so the
  totals would silently cover more time than asked. Refusing says so.
- **Rounding `--since` up instead of down.** It would drop the tokens of the hour the start
  falls in, and the output names the window used either way.
- **A total row.** A script can add the rows; a second sum is a second place to get wrong.

## Consequences

New fields may be added; a script should ignore ones it does not know. Renaming or removing
one breaks scripts, so it needs a new decision.
