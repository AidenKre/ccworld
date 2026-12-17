# 0167. A dev build can choose how many cells the diff looks at to order a row

Date: 2026-12-17
Status: accepted

## Context

`diff::order` picks each next cell of a row from the next 10 still to write, because that
saved 7% of the bytes. It was chosen by bytes only: nobody measured the cycles the look costs
against the cycles the saved bytes would have cost in `write`, which the CPU benchmark counts.
The choice has to be measured on the same binary, and a constant needs a rebuild per value.

## Decision

In a dev build, `CCWORLD_REORDER_WINDOW=N` (1 to 64) sets the window of every big frame, read
once at the start of any command. Without the variable, or in a release build, the window is
10 as before. `ccworld-term` gets a `dev` feature, which `ccworld`'s `dev` turns on.

## Alternatives

A constant per benchmark build needs one compile per value and two builds differ in more than
the value. A setting in a file would make a release build read a file on its hot path.

## Consequences

Both arms of a benchmark must be one binary with the variable set to each value. The
default is changed by editing the constant, never by the variable.
