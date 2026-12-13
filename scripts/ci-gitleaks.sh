#!/usr/bin/env bash
# Puts gitleaks on the path of a Linux job's later steps: the official archive of the runner's
# architecture, refused unless it has the SHA-256 the workflow pins for it. Reads RUNNER_ARCH,
# RUNNER_TEMP, GITHUB_PATH, GITLEAKS_VERSION, GITLEAKS_SHA256_X64 and GITLEAKS_SHA256_ARM64.
set -e
case "$RUNNER_ARCH" in
  X64) arch=x64 sum="$GITLEAKS_SHA256_X64" ;;
  ARM64) arch=arm64 sum="$GITLEAKS_SHA256_ARM64" ;;
esac
archive="$RUNNER_TEMP/gitleaks.tar.gz"
curl -sSfL -o "$archive" \
  "https://github.com/gitleaks/gitleaks/releases/download/v${GITLEAKS_VERSION}/gitleaks_${GITLEAKS_VERSION}_linux_${arch}.tar.gz"
echo "${sum}  ${archive}" | sha256sum --check -
mkdir -p "$RUNNER_TEMP/bin"
tar -xzf "$archive" -C "$RUNNER_TEMP/bin" gitleaks
echo "$RUNNER_TEMP/bin" >> "$GITHUB_PATH"
