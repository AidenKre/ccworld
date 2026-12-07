# 0031. The keeper's launch profile is one object in ccworld's settings

Date: 2026-12-07
Status: accepted

## Context

The keeper's launch is a profile the user can change (0026), and ccworld's settings live in one
file with flat keys (0019). The built-in profile's directory and files are not settled, and a
user who changes one field should keep the built-in values of the others.

## Decision

`settings.json` may hold a `keeper` object, every member optional:

```json
{"keeper":{"dir":"/srv/agent","model":"sonnet","name":"keeper","args":[],"safety":true}}
```

Each usable member is laid over the built-in profile: `dir` an absolute path, `model` and `name`
non-empty strings, `args` a list of strings only, `safety` a boolean. Anything else reads as the
built-in value and stays in the file. A `dir` from the file drops the built-in notes file, which
is not a setting. Members are written one by one, as 0019 does for keys.

A save writes what differs from what the program last read, not from what the file holds at
that moment, so a hand edit it has not seen, `safety` among them, is not undone. When a save
fails, sea ice and notifications stay as chosen until the file is next read, but the keeper's
fields show the file, because that is what is launched.

The settings screen shows every field and switches `safety`; the others are changed in the file.

## Alternatives

- **Flat `keeper_dir`, `keeper_model` and so on.** Nothing groups what is launched together.
- **A list of named profiles.** Nothing asks for a second one.
- **The whole object or nothing.** Naming only a model would lose the built-in directory.

## Consequences

`dir` is not expanded, so `~/agent` reads as the built-in directory, which the screen says.
`safety: false` applies to the built-in profile too when no usable `dir` is given. Editing text
fields on the screen would need a text editor there; that is the reason to revisit.
