#!/bin/sh
# Regenerates out/ and REPORT.md from the repository as it is (about a minute and a half; no network).
# The hand labels (labels.tsv) must cover the clusters that disagree: report.py says which are missing.
set -e
cd "$(dirname "$0")"
ROOT=$(cd ../../.. && pwd)
CARGO_TARGET_DIR="$ROOT/target/compiler-readiness" timeout 300 \
  cargo build --release --offline --quiet --manifest-path extract/Cargo.toml
mkdir -p out
timeout 60 "$ROOT/target/compiler-readiness/release/readiness-extract" pairs "$ROOT" > out/extract.jsonl
timeout 400 python3 report.py
