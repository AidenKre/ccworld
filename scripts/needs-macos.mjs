#!/usr/bin/env node
// needs-macos.mjs: decides whether a change needs the macOS test job.
//
// Usage: git diff --name-only --no-renames -z <base> | node scripts/needs-macos.mjs
// Exits 0 when any listed path can change what `make test` does (Rust, Cargo, the toolchain
// and checker configuration, the Makefile, the scripts, the workflow), 10 when none can. Any
// other status (a crash exits 1) means the tests run.
// Paths are NUL-separated, so a name with a newline or non-ASCII bytes arrives whole, and
// --no-renames lists both sides of a rename.
// Empty input exits 0: a diff that could not be listed must not skip the tests.
import { readFileSync } from 'node:fs';

const EXACT = new Set(['Makefile', 'rust-toolchain.toml', 'clippy.toml', 'deny.toml']);

/** True when the repository-relative path can change the macOS test run. */
export function touchesTests(path) {
  return (
    path.startsWith('crates/') ||
    path.startsWith('scripts/') ||
    path.startsWith('.github/') ||
    EXACT.has(path) ||
    /^Cargo\.(toml|lock)$/.test(path) ||
    path.endsWith('.rs')
  );
}

/** True when the changed paths call for the macOS job. */
export function needsMacos(paths) {
  return paths.length === 0 || paths.some(touchesTests);
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const paths = readFileSync(0, 'utf8').split('\0').filter((p) => p !== '');
  process.exit(needsMacos(paths) ? 0 : 10);
}
