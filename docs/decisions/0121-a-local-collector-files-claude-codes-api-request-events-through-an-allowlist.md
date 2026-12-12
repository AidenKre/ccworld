# 0121. A local collector files Claude Code's api_request events through an allowlist

Date: 2026-12-11
Status: accepted

## Context
Claude Code's OpenTelemetry events say outright what the transcript reader has to guess:
the model, the agent that asked, the cache-write kind, and which replies are copies. They
reach ccworld only if something listens. Each event also carries the account's email, user
and organization ids, the host and, in some events, prompt and tool text. This repository is
public, and the file is the user's own.

## Decision
`ccworld telemetry serve [--port N]` listens on `127.0.0.1` (default 4318, the port OTLP over
HTTP uses) and appends one line per `claude_code.api_request` event to
`<state>/telemetry/api_requests.jsonl` (directory 0700, file 0600). Nothing reads the file yet.

- Only OTLP over HTTP with a JSON body, `POST /v1/logs`. Everything else is 404. No protobuf,
  gRPC, metrics, traces or TLS.
- One connection at a time, one request on it, then close (`Connection: close`): a client
  that kept its connection would starve the next session's exporter. A body over 1 MiB is
  answered 413 unread, headers over 16 KiB 400, a connection idle for 5 seconds is closed.
  Bodies are `Content-Length` or `chunked`; a content coding such as gzip is 415.
- A line is built from an allowlist, never copied and pruned: `ts`, `session.id`,
  `request_id`, `model`, `query_source`, `agent.name`, `skill.name`, `agent_id`,
  `parent_agent_id`, `speed`, `effort`, `input_tokens`, `output_tokens`, `cache_read_tokens`,
  `cache_creation_tokens`, `cache_creation_5m_tokens`, `cache_creation_1h_tokens`,
  `cost_usd_micros`, and `job` from the resource's attributes. A missing field is left out. A
  field Claude Code adds later is dropped until it is named here.
- `ts` is the record's `timeUnixNano` (or `observedTimeUnixNano`) in whole milliseconds.
- A record is an `api_request` when its `eventName`, its body text or its `event.name`
  attribute is `claude_code.api_request` or `api_request`: no real export has been compared
  yet, and a collector that matches the wrong name writes nothing.
- A whole number is read from `intValue` (a string or a number), a whole `doubleValue` or
  digits in a `stringValue`; all give the same line. Any other value leaves the field out.
- A `request_id` already written in this run is not written again (at most 100,000 are
  remembered). A record without one is always written.
- The command prints the settings that point Claude Code at it and writes nothing outside the
  state directory; the user's settings are not edited.

## Alternatives
- A collector with a dependency (an HTTP or OTLP crate): each is permanent weight, and one
  request path of a few hundred lines needs none.
- Keep-alive connections served on threads: more code and more to bound, for a few requests a
  minute.
- Copying the record and deleting the private keys: a new private attribute would leak.
- Protobuf: Claude Code's `OTEL_EXPORTER_OTLP_PROTOCOL=http/json` makes it unnecessary.

## Consequences
Telemetry covers only sessions started with it on, so the transcript reader stays. The file
is the only product; a reader that sums it, and any comparison with `ccworld tokens --json`,
is a later piece. The allowlist, the port and the file's name are now a format other code will
read: changing them is a new record. A real export has not been compared with the parser's
shape yet; if its event name or value forms differ, the accepted forms above grow.
