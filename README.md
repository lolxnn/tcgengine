# tcg-engine

A deterministic rules engine for Magic: The Gathering, written in Rust, with a browser simulator
for playing it by hand.

The engine follows the [Comprehensive Rules](docs/cr/cr.txt) (effective November 6, 2026)
rule by rule. Cards are data, not code: each card is a short S-expression compiled to an
intermediate representation (IR) that the kernel interprets, and no card has code of its own.
The same seed and the same answers always give the same game, natively and in WebAssembly,
which makes games replayable, rewindable and testable bit for bit.

## Status and scope

- **Version 0.1.0** ([release](https://github.com/lolxnn/tcgengine/releases/tag/v0.1.0)): the
  from-scratch rewrite following the [v0.5 architecture](docs/architectures/v0.5.md). It was
  developed on the `rewrite` branch and merged into `master` for this release; `master` is where
  work continues. `v0.0.1` was the rewrite's first release (Magic 2012 complete); the code from
  before the rewrite is tagged `v0.3-final`.
- **Cards**: three complete sets, every card playable:
  [Magic 2012](cards/sets/m12.md) (234), [Scars of Mirrodin](cards/sets/som.md) (234),
  [Innistrad](cards/sets/isd.md) (254), plus a small stress set. Each set's page is generated
  by `tcg set NAME`, along with the gaps of cards not yet expressible.
- **Corpus scope**: real Magic means the cards that are `legal:commander OR restricted:vintage`
  on Scryfall; un-cards and the few cards outside that line are out of scope.
- **Players**: the kernel takes 2 to 64 players; the sets are tested in two-player games, and
  the simulator is two-player.
- **Not a game client.** The engine answers "what can be done now" and applies answers; hosts
  (the simulator, tests, agents) choose. Hiding information is the host's job.

## Quick start

Requirements: Rust (the version is pinned in `rust-toolchain.toml` and installed automatically
by rustup, with the `wasm32-unknown-unknown` target) and, for the simulator, Node.js.

### Play in the browser

```sh
scripts/web.sh            # build the engine as wasm and the card pool, then run the dev server
scripts/web.sh build      # or: a static build in web/dist (any web server can serve it)
scripts/web.sh preview    # or: build and serve the static build
```

Open http://localhost:8000. The simulator runs the engine in the page: choose two decks (presets,
your own from the deck builder, or random), then play both sides, or let the computer play
Player 2. Press `?` in the page for the keyboard shortcuts. Highlights:

- every legal action glows on the board; cards that can't be played are dimmed, and their
  preview says which rule stops them;
- the log reads as sentences, each line with the rule it follows (`§`, click for the text);
- undo, rewind to any decision, and a history mode that replays the game with animations;
- an engine panel (`D`): decision timeline, continuation stack, event trace, and a card inspector
  showing the printed and projected (613 layers) card;
- replays as files or links (the game is packed into the link's `#` fragment);
- a phone layout: the decision and the tools at the bottom, cards and menus in bottom sheets
  (the dev server listens on the local network: open the Network URL it prints).

The page's code is a Svelte 5 app in [`web/`](web/); its design is described in the
[Simulator section of v0.5](docs/architectures/v0.5.md#simulator-2026-11-17-for-testing-quality-by-hand).

### Command line

```sh
cargo run --release -p tcg-cli -- pool              # the card pool and what's playable
cargo run --release -p tcg-cli -- check FILE...     # compile card files, report errors or gaps
cargo run --release -p tcg-cli -- set isd           # a set's status (writes cards/sets/isd.md)
cargo run --release -p tcg-cli -- run --seed 7 --log   # one random game with its event log
cargo run --release -p tcg-cli -- bench             # random games and decisions per second
cargo run --release -p tcg-cli -- replay FILE       # replay a simulator replay file
```

After `cargo build --release -p tcg-cli`, the same commands are `./target/release/tcg …`.

### Rules lookup

```sh
cargo cr show 613.8          # a rule with its sub-rules, examples, our notes and tests
cargo cr search dies --in 7  # search the rules text
cargo cr term "mana value"   # glossary
cargo cr check               # every rule cited in code and notes still matches the CR
```

### Tests

```sh
scripts/check.sh quick [FILTER]   # seconds: changed cards, the harness tests matching FILTER
scripts/check.sh commit           # before a commit: fmt, clippy, all tests (150 random games),
                                  # cargo cr check, golden native == wasm, benchmark
scripts/check.sh bench [--save]   # decisions/s vs scripts/bench-baseline.txt (fails below 85%)
```

Each step is timed and has a time limit, so a hang fails instead of running on.

**Bug reports.** In the simulator, 🐞 Report (or R) saves what you write with the game's replay
and the decision on screen in `reports/` (the dev server does it; a static build downloads the
report instead). `scripts/reports.py list` shows the open ones, `replay` turns one back into the
exact moment it was sent, and `done` files it with its resolution in `reports/done/`. The harness's
tests are one binary (`crates/tcg-harness/tests/it/`); `TCG_SEEDS=N` sets how many random games
the property tests play (30 by default).

`node scripts/choice-audit.mjs` plays random games through the simulator's wasm session and
checks every decision the page has to show: each option points at something on screen or in the
card picker, and no label or prompt is a placeholder.

The golden game is a fixed game played by a fixed random agent. CI checks that its hash is the
same natively and in WebAssembly (`scripts/golden-wasm.mjs`), so the two builds can't drift
apart. See [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## How it fits together

```
cards/raw/*.txt  ──►  cards/oracle/*.card  ──►  tcg-lang  ──►  IR v2 (tcg-ir)
 Oracle text          card language             compiler       card definitions
 (Scryfall)           (+ cards/prelude.card)                       │
                                                                   ▼
                       hosts: tcg-play (web/), tcg-cli,  ◄──►  tcg-kernel
                       tcg-harness (tests), agents          pending → legal → respond
```

| Crate | Role |
|---|---|
| [`tcg-base`](crates/tcg-base) | Deterministic foundations: random number generator, hashing, canonical encoding |
| [`tcg-ir`](crates/tcg-ir) | IR v2: card definitions, programs, rules |
| [`tcg-lang`](crates/tcg-lang) | The card language: S-expressions and the prelude, compiled to IR v2 |
| [`tcg-kernel`](crates/tcg-kernel) | The rules kernel: continuation frames, events, layers (613), the public protocol |
| [`tcg-harness`](crates/tcg-harness) | The card pool, random games, and the test suites per set and per rule |
| [`tcg-golden`](crates/tcg-golden) | The golden game (native and wasm) |
| [`tcg-play`](crates/tcg-play) | A play session for the simulator: text commands answered with JSON, a wasm interface |
| [`tcg-cli`](crates/tcg-cli) | The `tcg` command |
| [`tcg-cr`](crates/tcg-cr) | The Comprehensive Rules as a database (`cargo cr`) |

Data lives in [`cards/`](cards): `raw/` (Oracle text from Scryfall), `oracle/` (one `.card`
file per Oracle card, named `<slug>--<oracle_id>`), `rulings/`, `sets/` (set lists, status
pages, gaps), `images.tsv` and `prelude.card` (shared definitions such as keywords).

## Documentation

- [Architecture v0.5](docs/architectures/v0.5.md): the design, its decisions, the rewrite plan
  (K0–K7) and the status of each set. Start here.
- [IR v2](docs/architectures/ir-v2.md): the card representation the kernel interprets, and the
  card language.
- [Test vectors](docs/architectures/test-vectors.md): external reference values (random
  generator output, hashes) the rewrite must reproduce.
- [Corpus effects](docs/corpus/effects.md): every effect in the corpus as a kernel primitive,
  a composition in the prelude, or missing, with how many cards use it.
- [Opinions](docs/opinions/): design notes on hard choices, e.g.
  [granting abilities](docs/opinions/granting-abilities.md).
- [ADRs](docs/adr/): the reviews behind v0.5, including the
  [stress catalog](docs/adr/stress-catalog.md), [prior art](docs/adr/prior-art.md) (Arena, Forge,
  XMage) and the [rewrite manifest](docs/adr/rewrite-manifest.md).
- Card conversion: [`.claude/skills/card-conversion`](.claude/skills/card-conversion/SKILL.md)
  is the current guide to writing `.card` files.
  [`docs/card-authoring.md`](docs/card-authoring.md) describes the old v0.3 language and is kept
  as history only.
- Rules lookup: [`.claude/skills/cr-lookup`](.claude/skills/cr-lookup/SKILL.md).

## Adding cards

1. Import Oracle text with the Scryfall scripts, which use Scryfall's bulk data files (one
   download, cached) rather than a request per card:
   `scripts/scryfall-import.py SET` for a set, or `--cards NAME...` for single cards.
2. Write `cards/oracle/<slug>--<oracle_id>.card`, following the card-conversion guide. Compose
   what the language already has; new IR is general, never for one card.
3. Check it with `tcg check FILE`, then refresh the set page with `tcg set NAME`.
4. Rebuild the simulator's pool with `scripts/web.sh` (or `tcg bundle`).

## License and data

MIT, for everything in this repository that is ours: see [LICENSE](LICENSE).

Card names, Oracle text and images are © Wizards of the Coast; the data comes from
[Scryfall](https://scryfall.com) (bulk data and image CDN). This project is unofficial and not
endorsed by Wizards of the Coast. The Comprehensive Rules in `docs/cr/cr.txt` are Wizards of the
Coast's.
