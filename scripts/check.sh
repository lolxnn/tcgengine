#!/usr/bin/env bash
# The development loop, in tiers. Every step is timed and has a time limit: a step that runs
# past it is killed and reported (a hang, or a regression worth looking at), never waited out.
#
#   scripts/check.sh quick [FILTER]   seconds: `tcg check` on changed cards, the harness tests
#                                     matching FILTER (e.g. k7_nph), 30 random games
#   scripts/check.sh commit           before every commit, in this order: the code map and the
#                                     language reference are up to date (docs/code-map.md,
#                                     docs/language-reference.md), the card lint
#                                     (scripts/card-lint.py), the file sizes (a warning only,
#                                     scripts/file-sizes.py), fmt (it formats), the card layout,
#                                     the verification record (tcg verify gate --check), clippy, the
#                                     page's types and the netcode's convergence test
#                                     (web/src/net/sim, when web/src changed), all tests
#                                     with 150 random games, `cargo cr check`, the XMage ratchet
#                                     (skipped without target/xmage/tests.sx), fragarach's grammar,
#                                     passes and laws (skipped, loudly, without .toolchain/), golden
#                                     native == wasm, bench
#   scripts/check.sh deep [SEEDS]     on demand, in the background: the random games with the
#                                     runtime invariants on (all of them run checked) at SEEDS
#                                     seeds (default 1000), and the hidden-zone captures over them
#                                     printed for judgement (master plan step 6)
#   scripts/check.sh bench [--save]   decisions/s per core (its own non-incremental build in target/bench)
#                                     on fixed random games, run side by side
#                                     on a quarter of the hardware threads (decks from the frozen
#                                     pool scripts/bench-pool.txt) vs scripts/bench-baseline.txt
#                                     (fails below 85% of it; --save records a new baseline)
#   scripts/check.sh page [--save]    the page's performance: the built page, a seeded watch game in
#                                     headless Chromium (frames over 50 ms, style and layout time)
#                                     vs scripts/page-baseline.txt (scripts/page-perf.mjs); in the
#                                     commit tier too when web/ changed (needs chromium)
set -uo pipefail
cd "$(dirname "$0")/.."

# Everything is also appended to target/check.log: `tail -f target/check.log` follows a run live, and the
# progress row above Claude Code's prompt reads it ("===", ▶, ✔ with its seconds, ✘, "all green").
LOG=target/check.log
mkdir -p target
note() { echo "$@" | tee -a "$LOG"; }

# step NAME LIMIT_SECONDS CMD...: run CMD with a time limit, streaming its output (each test
# prints as it finishes; libtest warns about a test running over 60 s), with a heartbeat every
# 15 s naming the step and its last line. Stops on failure.
step() {
  local name=$1 limit=$2; shift 2
  local start=$SECONDS out
  out=$(mktemp)
  note "▶ $name (limit ${limit}s)"
  perl -e '$SIG{ALRM} = sub { kill "TERM", -$$; exit 124 }; alarm shift; setpgrp(0, 0); system(@ARGV) == 0 or exit 1; exit 0' \
    "$limit" "$@" > >(tee -a "$LOG" "$out" | sed -u 's/^/    /') 2>&1 &
  local pid=$!
  while kill -0 $pid 2>/dev/null; do
    sleep 1
    local t=$((SECONDS - start))
    if [ $((t % 15)) -eq 0 ]; then
      note "  … $name: ${t}s — $(grep -v '^$' "$out" | tail -1 | cut -c1-100)"
    fi
  done
  wait $pid
  local rc=$?
  local took=$((SECONDS - start))
  rm -f "$out"
  if [ $rc -eq 0 ]; then
    note "✔ $name ${took}s"
  else
    if [ $rc -eq 124 ]; then note "✘ $name: TIME LIMIT (${limit}s)"; else note "✘ $name: FAILED after ${took}s"; fi
    exit 1
  fi
}

# Runs a command that counts as it goes ("(921/1246)", nextest's), its count kept where the progress rows read it.
COUNTED=(python3 -I scripts/with-progress.py)

# page [--save]: build the page, then measure it against its baseline (scripts/page-perf.mjs).
page() {
  step "page build" 600 scripts/web.sh build
  step "page performance" 300 node scripts/page-perf.mjs "$@"
}

bench() {
  local start=$SECONDS
  note "▶ bench"
  # Its own build, not incremental (owner's decision, 2026-12-13): an incremental release build splits each
  # crate into many codegen units, and a pure move of code shifted its speed by 4% (refactor step 5: an
  # incremental A/B read 4% slower, a non-incremental one level). Only the crates that changed rebuild.
  CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=target/bench cargo build -q --release -p tcg-cli ||
    { note "✘ bench: the build failed"; exit 1; }
  # Best of two runs (the machine's noise only ever slows a run down).
  local best=0 r
  for _ in 1 2; do
    r=$(./target/bench/release/tcg bench --games 80 --pool scripts/bench-pool.txt | sed -E 's/.* ([0-9]+) decisions\/s per core.*/\1/')
    [ "$r" -gt "$best" ] && best=$r
  done
  local file=scripts/bench-baseline.txt
  if [ "${1:-}" = "--save" ] || [ ! -f "$file" ]; then
    # Comment lines (#) are kept: the history of baselines and the machines they were taken on.
    { grep '^#' "$file" 2>/dev/null; echo "$best"; } >"$file.new" && mv "$file.new" "$file"
    echo "  bench: $best decisions/s (saved as the baseline)"
    note "✔ bench $((SECONDS - start))s"
    return 0
  fi
  local base
  base=$(grep -v '^#' "$file" | head -1)
  local pct=$((best * 100 / base))
  echo "  bench: $best decisions/s, ${pct}% of the baseline ($base)"
  if [ "$pct" -lt 85 ]; then
    echo "  REGRESSION: more than 15% slower (if intended: scripts/check.sh bench --save)"
    note "✘ bench: FAILED after $((SECONDS - start))s"
    return 1
  fi
  note "✔ bench $((SECONDS - start))s"
}

note "=== check.sh ${1:-quick} $(date +%T)"
case "${1:-quick}" in
  quick)
    filter=${2:-}
    step build 300 cargo build -q --release -p tcg-cli
    cards=$(git status --porcelain -- cards/oracle | awk '{print $NF}' | grep '\.card$' || true)
    if [ -n "$cards" ]; then
      # shellcheck disable=SC2086
      step "tcg check ($(echo "$cards" | wc -l | tr -d ' ') cards)" 120 \
        sh -c "./target/release/tcg check $(echo $cards) | grep -v ': playable' | grep . && exit 1 || exit 0"
    fi
    if cargo nextest --version >/dev/null 2>&1; then
      step "harness tests ${filter:-(all)}" 300 "${COUNTED[@]}" "Harness tests" cargo nextest run --release -p tcg-harness --test it -- "$filter"
    else
      step "harness tests ${filter:-(all)}" 300 cargo test --release -p tcg-harness --test it -- "$filter"
    fi
    ;;
  commit)
    # Cheap checks first: they fail in a second instead of after the tests.
    step "code map up to date" 30 python3 -I scripts/code-map.py --check
    step "language reference up to date" 30 python3 -I scripts/lang-ref.py --check
    step "card lint" 30 python3 -I scripts/card-lint.py
    # A warning, never a failure: source files over 1,200 lines not excused in
    # scripts/file-sizes-exceptions.tsv (P5 of docs/archive/opinions/2026-12-13-code-structure.md).
    step "file sizes (a warning)" 30 python3 -I scripts/file-sizes.py
    # Every card has its image (cards/images.tsv), or the simulator draws its face instead.
    step "card images" 30 python3 -I scripts/scryfall-images.py --check
    step fmt 60 cargo fmt --all
    # The cards, the prelude and the scenarios in the card language's canonical layout (tcg fmt).
    step "card layout" 300 cargo run -q --release -p tcg-cli -- fmt --check cards
    # The verification record (cards/verify/): valid rows, and a gate row for every card's hash.
    step "verification record" 60 cargo run -q --release -p tcg-cli -- verify gate --check
    step clippy 400 cargo clippy -q --release --workspace --all-targets -- -D warnings
    # The page's types, when it changed.
    if [ -x web/node_modules/.bin/svelte-check ] && [ -n "$(git status --porcelain -- web/src web/messages web/vite.config.ts web/package.json)" ]; then
      # The messages are compiled and SvelteKit's types generated first (arch: web.engine.build).
      step "page types" 120 sh -c 'cd web && npm run -s messages && node_modules/.bin/svelte-kit sync && node_modules/.bin/svelte-check --tsconfig ./tsconfig.json --output machine'
      # Simulated peers through every fault end on the same history (arch: web.online.tests).
      step "net convergence" 120 sh -c 'cd web && npm run -s test:net'
    fi
    # cargo-nextest when installed (.config/nextest.toml: every test in parallel, a stuck one
    # killed after 60 s); plain cargo test otherwise.
    if cargo nextest --version >/dev/null 2>&1; then
      step "tests (150 random games)" 600 env TCG_SEEDS=150 "${COUNTED[@]}" "Tests" cargo nextest run --release --workspace
    else
      step "tests (150 random games)" 600 env TCG_SEEDS=150 cargo test --release --workspace
    fi
    step "cr check" 120 cargo cr check
    # The XMage ratchet: no passing test may stop passing, none may fail (or be disputed with
    # the rule). Skipped without the translated tests (scripts/xmage-import.py).
    if [ -f target/xmage/tests.sx ]; then
      step "xmage ratchet" 120 sh -c \
        'cargo build -q --release -p tcg-cli && ./target/release/tcg xmage >/dev/null && python3 -I scripts/xmage-ratchet.py'
    fi
    # fragarach: the grammar and the Haskell passes build, and the IR's laws hold (no card data; about 5 s warm,
    # the first build about 6 minutes). Skipped, loudly, without its toolchain (tcg fragarach setup). Until the
    # disagreements are judged, this stands in for the agreement ratchet (arch: verification.agreement).
    if [ -x .toolchain/.ghcup/bin/cabal ] && [ -d .toolchain/gf-pkg ]; then
      step "fragarach (grammar, passes, laws)" 900 sh -c \
        'fragarach/bin/build-grammar && fragarach/bin/build-passes > /dev/null && fragarach/bin/laws'
    else
      note "⚠ fragarach (grammar, passes, laws): SKIPPED, no toolchain in .toolchain/ (tcg fragarach setup)"
    fi
    step "golden native == wasm" 400 sh -c \
      'cargo build -q --release -p tcg-golden --target wasm32-unknown-unknown &&
       test "$(cargo run -q --release -p tcg-golden)" = "$(node scripts/golden-wasm.mjs)"'
    bench || exit 1
    # The page's performance, when the page changed (and a browser is there to measure it).
    if command -v "${CHROME:-chromium}" >/dev/null 2>&1 && [ -x web/node_modules/.bin/vite ] \
      && [ -n "$(git status --porcelain -- web/src web/messages web/vite.config.ts web/package.json)" ]; then
      page
    fi
    note "  all green"
    ;;
  deep)
    seeds=${2:-1000}
    step build 300 cargo build -q --release -p tcg-cli
    # nextest's profile `deep` (.config/nextest.toml) kills a test after 10 minutes, not 1: more
    # seeds take longer on purpose.
    step "checked random games ($seeds seeds)" 3000 env TCG_SEEDS="$seeds" "${COUNTED[@]}" "Random games" cargo nextest run --release \
      -P deep -p tcg-harness --test it -- properties::random commander::random step6_invariants
    step "hidden-zone captures ($seeds seeds)" 3000 env TCG_SEEDS="$seeds" cargo nextest run --release \
      -P deep -p tcg-harness --test it --run-ignored only --no-capture -- step6_invariants::hidden_zone
    ;;
  bench)
    bench "${2:-}" || exit 1
    ;;
  page)
    shift
    page "$@"
    ;;
  *)
    sed -n 2,20p "$0"
    exit 2
    ;;
esac
