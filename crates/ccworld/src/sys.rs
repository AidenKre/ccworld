//! System calls the rest goes through: `read_capped` (a regular file, under a size cap),
//! `run_with_deadline`, `ensure_private_dir`, `write_atomic`.
//!
//! Must not know: file formats.
