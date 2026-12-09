//! The resource profiler (docs/decisions/0053), first part: the parts that hold numbers and
//! files. The counters the frame loop adds to with relaxed atomics, the histogram that keeps
//! percentiles in bounded memory, one line of a run file, and the run files themselves.
//!
//! Nothing a person wrote can reach a line: lines are built from numbers, flags and words
//! fixed in the program.
//!
//! Must not know: what the app does. Callers hand over numbers.

pub mod counters;
pub mod files;
pub mod hist;
pub mod line;
