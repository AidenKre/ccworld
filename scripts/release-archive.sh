#!/usr/bin/env bash
# release-archive.sh TAG TARGET BINARY OUTDIR: packs a built ccworld with its licence, the
# README and the licences of the crates built into it for TARGET, and writes the archive's
# SHA-256 beside it. Run from the repository root.
set -euo pipefail
tag=$1 target=$2 binary=$3 out=$4
name="ccworld-$tag-$target"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

mkdir -p "$stage/$name/third-party" "$out"
install -m 755 "$binary" "$stage/$name/ccworld"
cp LICENSE README.md "$stage/$name/"

# Every crate from a registry that this target links, as "name-version<TAB>directory".
cargo metadata --format-version 1 --locked --filter-platform "$target" |
  node -e '
    const all = JSON.parse(require("fs").readFileSync(0, "utf8"));
    const used = new Set(all.resolve.nodes.map((n) => n.id));
    for (const p of all.packages) {
      if (p.source && used.has(p.id)) {
        console.log(p.name + "-" + p.version + "\t" + require("path").dirname(p.manifest_path));
      }
    }' >"$stage/crates"

while IFS=$'\t' read -r crate dir; do
  mkdir "$stage/$name/third-party/$crate"
  # A crate that ships no licence text stops the release rather than go out without one.
  cp "$dir"/LICENSE* "$stage/$name/third-party/$crate/"
done <"$stage/crates"

# No macOS metadata files in an archive other systems unpack.
COPYFILE_DISABLE=1 tar -C "$stage" -czf "$out/$name.tar.gz" "$name"
(cd "$out" && shasum -a 256 "$name.tar.gz" >"$name.tar.gz.sha256")
