#!/usr/bin/env bash
# Experiment only, never merged: times the coverage build and run under several build settings,
# then the rebuild after a one-line change, all on one runner.
set -uo pipefail
out="$RUNNER_TEMP/exp"
mkdir -p "$out"
now() { date +%s.%N; }
took() { awk -v a="$1" -v b="$(now)" 'BEGIN { printf "%.0f", b - a }'; }

coverage() { # name, then VAR=value settings
  local name="$1" t
  shift
  rm -rf target
  t=$(now)
  env "$@" make coverage-part COVERAGE_PART=3/3 >"$out/$name.log" 2>&1
  local status=$?
  echo "COVERAGE $name exit=$status step_s=$(took "$t") $(grep -oE 'Finished .*in [0-9ms. ]+' "$out/$name.log" | head -1) | $(grep -oE 'Summary \[[^]]*\] [0-9]+ tests run: [^,]*' "$out/$name.log")"
  python3 exp/lcov-hits.py target/coverage-parts/lcov-3-of-3.info >"$out/$name.hits"
  echo "  lines=$(wc -l <"$out/$name.hits") target_MB=$(du -sm target | cut -f1) differing_from_base=$(diff "$out/base.hits" "$out/$name.hits" | grep -c '^>')"
}

coverage base
coverage lines CARGO_PROFILE_DEV_DEBUG=line-tables-only
coverage nodebug CARGO_PROFILE_DEV_DEBUG=0
coverage base-again

export CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_DEV_LTO=off CARGO_INCREMENTAL=1
build() { # name, then cargo arguments
  local name="$1" t
  shift
  t=$(now)
  cargo test --no-run --all-features --locked "$@" >"$out/$name.log" 2>&1
  echo "BUILD $name exit=$? s=$(took "$t")"
}
edit() { sed -i "s/if age_ms >= PULSE_MS {/if age_ms >= PULSE_MS + $1 {/; s/if age_ms >= PULSE_MS + [0-9]* {/if age_ms >= PULSE_MS + $1 {/" crates/ccworld/src/world/pulse.rs; }

rm -rf target
build cold-all --timings
cp target/cargo-timings/cargo-timing.html "$out/timing-cold.html"
for i in 1 2 3; do
  edit "$i"
  build "edit-all-$i" --timings
done
cp target/cargo-timings/cargo-timing.html "$out/timing-edit.html"
edit 4
build edit-lib-only --lib
edit 5
build edit-lib-and-bin --lib --bins
git diff --stat
git checkout -q crates/ccworld/src/world/pulse.rs
python3 - "$out" <<'PY'
import json, re, sys
for name in ("timing-cold", "timing-edit"):
    html = open(f"{sys.argv[1]}/{name}.html", encoding="utf-8").read()
    units = json.loads(re.search(r"const UNIT_DATA = (\[.*?\]);\n", html, re.S).group(1))
    print(f"== {name}: {len(units)} units, {sum(u['duration'] for u in units):.0f} unit-seconds")
    for u in sorted(units, key=lambda u: -u["duration"])[:28]:
        print(f"  {u['duration']:7.1f}  start {u['start']:6.1f}  {u['name']} {u['target']}")
PY
