#!/bin/sh
# Makes cargo link with the pinned toolchain's rust-lld for the later steps of a job on an
# aarch64 Linux runner. x86_64 Linux does that by default; aarch64 would use GNU ld
# (docs/decisions/0130). A linker wrapper and not RUSTFLAGS, which cargo-llvm-cov writes itself.
set -eu
dir="$(rustc --print sysroot)/lib/rustlib/aarch64-unknown-linux-gnu/bin/gcc-ld"
test -x "$dir/ld.lld"
printf '#!/bin/sh\nexec cc -B%s -fuse-ld=lld "$@"\n' "$dir" >"$RUNNER_TEMP/lld-cc"
chmod +x "$RUNNER_TEMP/lld-cc"
echo "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=$RUNNER_TEMP/lld-cc" >>"$GITHUB_ENV"
