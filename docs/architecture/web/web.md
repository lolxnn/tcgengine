# The simulator and online play {#web}

Status: **Built**, written from the code on 2026-12-14. Covers `web/` (SvelteKit, Svelte 5), `crates/tcg-play/` (the
session the page talks to, built to wasm), `scripts/web.sh`, `scripts/reports.py`, `scripts/online-e2e.mjs`,
`scripts/net-usage.py`. What is designed and not built is in `web.designed`.

The simulator is a web app that runs the engine in the browser. There is **no game server**: every page holds the
whole engine, and online play is browsers exchanging a signed history of answers. This file says how the parts fit,
what the page may and may not do, and where the traps are. The engine side it relies on is not repeated: the decision
protocol is `engine.api.protocol`, what an audience may see is `engine.api.views`, replays and determinism are
`engine.api.replay`.

## The parts {#web.parts}

Status: **Built**.

| Part | Where | Does |
|---|---|---|
| The session | `crates/tcg-play/` (`cdylib` + `rlib`) | Wraps one `tcg_kernel::Game`: text commands in, JSON out; labels, auto-pay, auto-pass, a random agent, an undo tree, the replay file |
| The bridge | `web/src/lib/engine.ts` | Loads the wasm, calls the session, turns a wasm trap into `EnginePanic` |
| The game store (state) | `web/src/lib/game.svelte.ts` | The state the board draws, the computer opponent's schedule, history mode, watch mode |
| The pages | `web/src/routes/`, `web/src/components/` | Routes, the table, dialogs |
| The kit | `web/src/lib/kit/` | Every control and overlay, tokens, keyboard registry |
| Local storage | `web/src/lib/store/` | Saved games and decks in IndexedDB |
| Online play | `web/src/net/` | Rooms, signed history, replication |
| The server | `web/server.mjs`, `web/relay.mjs`, `web/src/routes/api/` | Static files, the signalling relay, TURN credentials, reports, the connection log |

The one rule that shapes all of it: **every rule is the engine's; the page only draws and sends the index of a chosen
option.** `lib/types.ts` says so at its head. The page never decides legality, never reads the kernel's types, and
holds no copy of a card's behaviour.

## The engine in the page {#web.engine}

Status: **Built**: `crates/tcg-play/src/lib.rs` (the `wasm` module), `web/src/lib/engine.ts`, `scripts/web.sh`.

### The crate and how it is built {#web.engine.build}

Status: **Built**.

`tcg-play` depends on the kernel, the language compiler and `tcg-harness` (for deck and card parsing, random decks).
`scripts/web.sh` builds it with `cargo build --release -p tcg-play --target wasm32-unknown-unknown`, copies
`tcg_play.wasm` into `web/src/lib/assets/`, runs `tcg bundle` (the card pool as one text file, `pool.bundle`: the
prelude, every `cards/oracle/*.card`, the raw Oracle text, image URLs and token art) and copies `docs/cr/cr.txt`. The
assets are not committed. The page imports each by URL (`?url`), so Vite gives it a content hash in its name.

The wasm has no imports and no JavaScript glue: three exports (`alloc`, `dealloc`, `call`). The page writes UTF-8 into
memory from `alloc`, calls `call(ptr, len)`, and reads a little-endian `u32` length then the JSON answer at the
returned pointer. Why so plain: no `wasm-bindgen` means nothing to version-match and a trap is the only failure mode
to handle.

The first command, `init\n<bundle>`, compiles the whole pool in the page (`Pool::from_bundle`: prelude, then each
card through `tcg_lang::compile_source`, then `CardDb::with_keywords`). So the wasm is the language compiler and the
kernel together, and the card database the page plays with is built from the bundle's source, not shipped compiled.
The scripts' gate step "golden native == wasm" (`scripts/check.sh`) is what keeps a native run and a wasm run the same
game (`tcg-golden`).

### The command interface {#web.engine.commands}

Status: **Built**: `lib.rs` (`Session::command`).

One method, `Session::command(&str) -> String`: the first word is the command, the rest its arguments, the answer is
JSON or `{"error": ...}`. The groups:

| Group | Commands | Notes |
|---|---|---|
| Pool | `pool`, `random-deck`, `random-deck N commander` | The deck builder's card list; random legal decks |
| Start | `new SEED` + decks separated by `---`, `load-replay`, `replay` | Two to eight deck lists (the session's limit; the kernel allows more, `engine.api.setup`) |
| Look | `state [all\|pN\|seatN\|-]`, `debug`, `inspect ID`, `tree`, `path` | `state` is the board; the others are the engine panel and history mode |
| Answer | `respond N`, `answer N [1]`, `agent N`, `auto PAY PASS STEPS [SEAT]`, `pass-step`, `pass-turn`, `auto-pay` | `answer` applies without drawing and returns only the hash: online play |
| Rewind | `undo`, `redo`, `jump NODE`, `before NODE` | The session's decision tree |
| Bookkeeping | `mark`, `marks`, `hash`, `answers FROM` | `mark` starts a "since the last answer" window; `hash` is `state_hash` plus the answer count and who decides |

An answer is always **the index into `legal()`** (canonical order, `engine.api.legal`), never a description of an
action. That is what makes a replay a list of numbers and the same on every host.

Why text commands and JSON rather than a typed interface: the same `Session` runs natively (tests, `tcg-play`'s
`session.rs`, `inspect.rs`) and in wasm with no second implementation. The cost is that the state JSON is written by
hand with `write!` in `view.rs`; `lib/types.ts` is its hand-kept mirror, and the two are checked only by use. A field
added in one place and not the other fails silently.

### The state the page draws {#web.engine.state}

Status: **Built**: `crates/tcg-play/src/view.rs`, `log.rs`, `labels.rs`; `web/src/lib/types.ts`.

`state` returns one JSON object: players (life, library size, hand, graveyard, mana, commanders with tax and damage),
battlefield, stack, exile, the **pending decision with its options already labelled**, the log, and what happened since
the last `mark` (`recent`, `steps`, `hits`, `chance`). The audience argument picks `Game::view(audience)`:

| Argument | Audience | Used by |
|---|---|---|
| `all` | `Omniscient` | Watch mode, and the default setting (`settings.view = 'all'`) |
| `` (empty) | the player who decides now | Hot seat with "view" set to the decider |
| `pN` | `Player(N-1)` | A fixed seat, 1-based |
| `seatN` | `Player(N)`, 0-based, and **another player's decision is blanked** | Online play |
| `-` | the decider | The automations' own reads |

Hiding itself is the kernel's (`engine.api.views`): the session passes `view(audience)` through and does not decide
what is hidden. What the session adds on top is read from the **omniscient** event list: the target lists, `recent`,
`steps`, `hits`, `chance`, and the object names it remembers (`Session::names`, filled from an omniscient view).
These are built to be public actions only (a cast, a combat blow, a die roll), but nothing in the type separates a
public text from a private one; a new field built from `all_events` needs checking against `engine.api.views` by hand.
See `web.online.hidden`.

Option labels, the question text and the log lines are English prose made in `labels.rs` and `log.rs`: the page does
not word anything about the game, and a translation of the game's own text would have to start there
(`web.designed`).

Two things are deliberately not in `state`: whether auto-pay can do each option (the `marks` command, asked by the page
once the answer is drawn: computing it for every option of every view was 58% of the session's time when profiled on
2026-11-29), and the omniscient debug data (`debug`, `inspect`, which is a debugger and says so).

### The engine's life in the page {#web.engine.life}

Status: **Built**: `web/src/lib/engine.ts`, `play.ts`, `game.svelte.ts` (`init`).

- One engine per tab, loaded once, the first time a page under `/play` or `/decks` shows (`startPlay`, called from
  those two layout components, never from a `load`: a link's preload would run a `load`, and navigating must not start
  a download). The deck editor needs it because the card pool is the engine's.
- `engineVersion()` is the first 8 bytes of SHA-256 over the wasm and the bundle. It is **the build id**: stored on every
  saved game, sent when joining a room. A change to a rule or a card changes it, which is the point (answers are indices
  into `legal()`, so another engine would not fail on an old answer, it would play another game).
- A wasm trap (a Rust panic) is `EnginePanic`: the instance's memory is not trusted afterwards. `reloadEngine()`
  makes a fresh instance from the same bytes. Local play lets it propagate (the error surfaces for a report); online
  play rebuilds and replays the shared history (`web.online.ladder`).
- The page is single-threaded around the engine: `call` is synchronous, and every automation (auto-pay, auto-pass, the
  computer) runs in the page's own turn. The cost of a command is why `marks` and the animations' `holdFor` exist.

## The session in the page {#web.session}

Status: **Built**: `web/src/lib/game.svelte.ts`, `settings.svelte.ts`, `ai.ts`, `ui.svelte.ts`.

`game` is one runes object. `state` is replaced whole on each answer (`$state.raw`), so components compare by identity
and the board animates between two snapshots (FLIP, `lib/animate.ts`). Every answer goes through `Game.run(command)`:
`mark`, the command, then the automations (`settings.autoCommand`: auto-pay, and auto-pass to the player's chosen
stops), then redraw under the current view.

- **Who plays a seat** is `game.who[seat]`: `local` (a person at this screen; hot seat has several), `computer`,
  `random`, or `remote`. `locked` is true when the pending decision is not this page's to make (the computer's, another
  player's online, or the room is catching up or in trouble).
- **The computer** (`ai.ts`) decides from the same JSON a person sees (labels and option categories), so it can do only
  what a click could. It is a heuristic player, not an engine feature; `random` uses the session's `agent` command. Its
  answers wait for the board's animations (`holdFor`), so the game never moves on under a flight.
- **History mode** and **undo** are the session's tree (`play.rs`): every answer is a node, answering differently after
  a rewind makes a branch, a snapshot is kept every 32 answers so a jump replays at most that many. Rewinds are off by
  default because they can show what comes next (the library order is fixed by the seed); pressing undo turns them on.
- **Watch mode** is the computer on every seat, game after game, from random decks, view `all`.
- **n seats**: seat is a number everywhere. The setup screen offers 2 to 6 (`setup.svelte.ts`), the session accepts
  2 to 8 (`play.rs`), the kernel 2 to 64. The default setup is a three-seat Commander game. The bottom seat is "yours":
  your seat online, the first local seat, or with `flip` the active player's.

## The decision UI {#web.decisions}

Status: **Built**: `crates/tcg-play/src/view.rs` (`pending` JSON, `frame_json`, `select_json`),
`web/src/lib/ask.svelte.ts`, `select.svelte.ts`, `declare.svelte.ts`, `components/table/AskBar.svelte`,
`components/ChoiceDialog.svelte`.

The engine's decision kinds are a closed set (`engine.api.protocol`), so the UI is a **small, fixed number of
presentations**, and a new card never needs a new screen. The session maps the kernel's kind to one of seven page
types and, where a decision is a dialog, to a `frame`:

| `pending.type` | Kernel kind | Presented as |
|---|---|---|
| `priority` | `Priority` | Cards on the table that can be played are outlined; the ask bar's main button passes |
| `attackers`, `blockers` | `Declare(...)` | Click a creature, then what it attacks or blocks (`declare.svelte.ts`); confirm |
| `mana`, `pay` | `ManaAbilities`, `Pay` | Tap sources on the table; or the ask bar's loose options; owed cost shown |
| `target` | `ChooseTarget`, `Attacking` | Click a highlighted card or life total |
| `choose` | the rest | One of the three below |

A choice of `choose` is shown where its subject is (a rule of the table, decided in `select_json` and `frame_json`):

1. **On the table**, when every option is an object the player can see there (permanents, the stack, the command zone,
   their own hand): `pending.select` (how many, "up to", where an arrangement goes, the prompt). The page gathers the
   chosen ids and sends them as **one sequence of answers** (`game.answerSequence`), so a choice is one step to undo.
2. **In the decision box**, a yes or no about cards on the table: `pending.about` outlines them; the usual answer is
   the main button.
3. **In the choice dialog** (`ChoiceDialog`), otherwise: cards the table does not show (a library, a graveyard,
   exile), modes, the order of triggered abilities, counters, numbers, colors, names. `frame.kind` is `order`, `modes`,
   `triggers`, `pick`, `options`, `counters` or `amounts`.

Why this follows from the protocol:

- **Atomic choices** (`engine.api.atomic`): the engine asks for one object at a time (choose three = three
  `ChooseObject`s). The page may gather them into one gesture but answers them in order, one `respond` each, so every
  answer is valid by itself and a replay is a list of numbers. The page must read the *newest* state for each step,
  because option indices change after every answer (`answerSequence` does this).
- **The frame never offers a dead end** (the protocol's own constraint): the page can show "confirm" disabled and say
  why (a creature that must attack, 508.1d; the aim of an attack, 508.1b, and of a block, 509.1a, come with the option
  as `to`), but never needs to explain an answer that fails later.
- **The legal set is the authority**: a greyed-out card is explained by `state.why` (built from `Game::unplayable`),
  never by page code.
- **An arrangement's order** is the library-position rule (401.4): `place` says whether the last chosen ends on top or
  the first at the bottom, and the page reverses the sequence for "top".
- **Triggers' order** is asked of the player who controls them (603.3b), and the dialog numbers the triggers so the
  page can answer them in the order shown.

The ask bar's logic lives in `lib/ask.svelte.ts` and is shared by the table's bar and anywhere else that shows the
decision. Hint texts are keyed by `pending.type`.

Auto-pass and auto-pay are **page automations on top of ordinary answers**, run by the `auto` command in the
decider's own page: auto-pass stops for anything on the stack, any decision other than priority, and the steps the
player has not clicked off (`PRIORITY_STEPS`; the main phases always, and on another player's turn only when the
player can act). Online they travel as
normal answers, never as a separate message.

## The platform {#web.platform}

Status: **Built**: `web/vite.config.ts`, `web/server.mjs`, `web/relay.mjs`, `web/package.json`, `web/src/routes/+layout.ts`,
`web/src/hooks.server.ts`.

- **SvelteKit 3 with `adapter-node`, client-rendered** (`ssr = false`, `prerender = true` in the root layout): the engine
  is wasm and nothing about a game can render on a server. Routes with a parameter set `prerender = false`.
  `$lib` is replaced by the subpath import `#lib/*` (`package.json` `imports`). Runes are on for everything outside
  `node_modules`.
- **The server is `web/server.mjs`**: adapter-node's handler on a Node `http` server, `/healthz`, and the signalling
  relay attached to the server's `upgrade` for `/relay` only (`relay.mjs`: a `ws` server attached with `server` would
  answer every other upgrade with a 400 and cut Vite's hot-reload socket, so it is `noServer`). The body limit is raised
  to 4 MB for reports. The same `attachRelay` is a Vite plugin, so `vite dev` and `preview` play online as production
  does.
- **Cross-origin isolated** (2026-12-18; owner: the target is modern Chrome): `server.mjs` sends
  `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: credentialless`, so `crossOriginIsolated`
  holds and `SharedArrayBuffer` exists, for wasm threads when the engine has parallel work (none today). `credentialless`,
  not `require-corp`: card images come from `cards.scryfall.io` as plain `<img>`, fetched without cookies (Scryfall also
  answers `Access-Control-Allow-Origin: *`). Checked in headless Chromium on `scripts/web.sh serve`: isolated, a Scryfall
  image loads, the engine's wasm instantiates, no console error. Under `vite dev` the headers are not sent.
- **The deployed engine is optimized in the Docker build only**: fat LTO and one codegen unit for `tcg-play`'s wasm, then
  `wasm-opt -O3` (binaryen 132.0.0 from npm, with exactly rustc's default wasm features). Measured 2026-12-18: 5.80 MB to
  2.90 MB (gzip 1.54 to 1.08 MB), the golden game 10.7 to 10.2 ms, the same golden hash as native, and
  `scripts/choice-audit.mjs` (40 games, 16,000 decisions) printing the same output as the default build. The Chrome-only
  wasm features (`simd128`, `tail-call`, `extended-const`) were measured too and left out: 0.2% faster, 10 KB smaller.
- **Server routes** (`src/routes/api/`): `report` (bug reports, `web.reports`), `ice` (TURN credentials, `web.online.server`),
  `net` (a page's connection report). Nothing else runs on the server. `/dev/*` pages exist under `vite dev` only
  (`hooks.server.ts` answers 404 otherwise: a page's own `load` could not, since without SSR the shell is sent first).
- **Environment**: `PORT`, `HOST`, `REPORTS_DIR`, `COMMIT`, `TURN_URLS`, `TURN_SECRET` (or `TURN_USERNAME` and
  `TURN_CREDENTIAL`), `NET_LOG_DIR`, `NET_LOG_DAYS`, and adapter-node's `ADDRESS_HEADER` and `XFF_DEPTH`. The Docker
  image's last stage runs `node server.mjs`; `compose.yaml` adds coturn.
- **Scripts**: `scripts/web.sh` (dev, `build`, `preview`, `serve`). The gate, when the working tree has changes under `web/src`, `web/messages`, `web/vite.config.ts` or
  `web/package.json` (and `svelte-check` is installed), runs `svelte-check` and the simulated-peers test
  (`npm run test:net`); with the same condition and a Chrome (`$CHROME`, default `chromium`) it also runs the `page`
  step, which measures the table's performance against `scripts/page-baseline.txt` (`scripts/check.sh page`).
- **Messages**: Paraglide JS compiles `web/messages/en.json` into typed functions (`m.name({...})`), so a missing key is
  a type error `svelte-check` catches. The locale strategy is `localStorage`, browser preference, base locale: never the
  URL or a cookie. English only; new screens write their words as messages, and the game's own text (labels, the log)
  is still English from `tcg-play`.

## Routes {#web.routes}

Status: **Built**: `web/src/routes/`.

| Route | Is | Engine |
|---|---|---|
| `/` | Landing: games to resume, links | not loaded |
| `/decks`, `/decks/[id]` | The deck library and the editor | starts loading (layout; the card pool is the engine's) |
| `/play` | Resume, start a game (the setup), join a room | starts loading (layout) |
| `/play/g/[id]` | A saved local game, reopened at its last answer | waits for it |
| `/play/room#room=ID` | An online room: lobby, then the game | waits for it |
| `/play/watch` | Watch mode | waits for it |
| `/play/replay#r=...` | Opens a shared replay as a game | waits for it |
| `/coverage` | The coverage map (`static/coverage.json`, written by `scripts/coverage-map.py`) | not loaded |
| `/dev/*` | kit, blows, chance, sizes, table: developers' pages, dev server only | |

Rules that shape the routes (each is a trap if broken):

- **The engine runs only under `/play` and `/decks`** (the landing page and `/coverage` never load it), and nothing that
  navigates may start it (`load` functions read only route
  parameters and write nothing; creating a game is a click handler). SvelteKit preloads a link's `load` when the
  pointer rests on it.
- **Secrets stay in the fragment.** A room's id is what lets anyone join it, and a replay holds every deck and answer;
  both are in the URL's fragment, which reaches no server and no log. Paths carry only what may be logged.
- A navigation that changes only the fragment does not remount a page or run `load`, so the room page follows the hash
  itself.
- Old links keep working: the root layout moves `/#replay=`, `/#room=` and `/#coverage` to their routes, in the browser,
  before drawing.
- The game page `/play/g/[id]` shows a game whose build is not the current one as a **summary, not a game** (`stale`):
  answers are indices, so replaying them on another engine would play another game. Its decks and summary can be
  exported; nothing is deleted.
- `window.tcg` (`game`, `ui`, `settings`, `online`, `games`, `saved`) is set by `startPlay` for the console and for
  `scripts/online-e2e.mjs`. It is a test hook; do not remove it without that script.

## Local storage {#web.store}

Status: **Built**: `web/src/lib/store/`.

IndexedDB through one module (`db.ts`, on `idb`), database `tcg`, three stores: `games` (a header per game), `answers`
(one small record per answer, keyed `[game, i]`), `decks`. Per-browser preferences are in `localStorage`
(`settings.svelte.ts`, key `tcg-settings-v2`; `setup.svelte.ts`, `tcg-setup`).

- **A game is rebuilt from `head` plus its answers**: `head` is the replay text before its `answers` line (seed and deck
  lists exactly as the engine wrote them), and each answer record is one replay token (`*` first for an automatic
  answer). `deckText` on each seat is the list as it was at the start: that is what counts, not the library deck it was
  picked from.
- **Written as it changes**: each answer is one transaction (its record and the header's counters), no debounce, nothing
  left for `beforeunload`. Undo and jumps make the list shorter or different, so each write replaces what differs from
  the last write.
- **No forks**: `games.write(id, expected, ...)` is refused unless the header's answer count is `expected`, checked in
  the same transaction. This, not the tab lock, is what prevents a fork (a Web Lock is released asynchronously and a
  computer player can answer in between). A refused write sets `saved.lost = 'changed'`.
- **One tab per game**: a Web Lock `tcg-game-<id>`; a second tab is asked to "take over" (`steal`), and the first, losing
  it, stops writing and says so.
- **The hash check**: on reopening, the state's hash after the last answer is compared with the header's. A difference
  within one build is an engine bug, shown as one.
- **Builds**: `GameHeader.build` is `engineVersion()`. Only the current build plays. The schema only ever adds (new
  stores, indexes, optional fields) and the database is opened without a version so that an older page does not fail on
  a newer one; the trap `db.ts` names is that a transaction commits by itself when the code awaits anything that is
  not IndexedDB, so no transaction spans a fetch, an engine call or a timer.
- **Deleting** a game removes its answers and keeps the header as a tombstone (`deleted`).
- **Watch mode** keeps only its latest game unless the player keeps it (`kept`).
- Online games are **not** in this store; a room's records are its own (`web.online.history`).

### Replay files and links {#web.store.replay}

Status: **Built**: `crates/tcg-play/src/replay.rs`, `web/src/lib/share.ts`.

The page's replay is **not** the kernel's `Replay` (`engine.api.replay`). It is a text file: `tcg-replay 1` (two decks)
or `2` (any number), the seed, `deck0` .. `deckN`, and `answers` as a list of option indices. It carries no card
database hash and no final hash, so loading one on another build does not fail: it plays whatever those indices
mean there. The page's guard is the build id on the saved game, not the file. A replay link is the text deflated
and base64url-encoded into `#r=` (the fragment: it can be hosted anywhere and is never logged). Opening a link saves it
as a game of mode `replay` with `source` set to the text's hash, so opening it twice finds the same game; a replay
never changes ("play on" makes a new game).

## The component kit {#web.kit}

Status: **Built**: `web/src/lib/kit/`.

Every control and overlay is a kit component with its options documented above it; a page arranges kit components and
writes layout, not its own button, dialog, input or list styles. What the kit lacks is added to the kit first. The kit
today: Button, IconButton, Checkbox, Select, SegmentedControl, TextInput, TextArea, NumberInput, Field, SearchBox, Menu,
Dialog, Panel, Toaster, Page, ListRow, EmptyState, Split, Splitter, Scroller, CardImage, CardStack, ManaSymbol, ManaCost,
ManaPool, SymbolText, Icon, Avatar, ZoneButton.

Decisions that outlive a component:

- **Tokens**: no color value outside `kit/tokens.css`. Seat colors exist for up to eight seats (`--seat-N`); the five
  mana colors are for mana only; one accent for "what you can do now". The style rules (flat surfaces, lines before
  shadows) are written and reviewed on `/dev/kit`, not checked by the gate.
- **`CardImage` is the only place a card is drawn** (the image, or a drawn face when there is none or it fails). The
  large preview is provided once in the root layout (`providePreview`), so a card previews on any page.
- **Dialogs are the browser's `<dialog>`** opened with `showModal()`; things that must show over one (the card zoom,
  toasts) join it as manual popovers (`topLayer.ts`). A phone gets a bottom sheet from the same component.
- **One keyboard registry** (`keys.svelte.ts`): each screen pushes a layer while shown; an open dialog pushes a modal
  one and the layers under it wait; keys typed into a field are not offered to layers. The layer list is a plain array,
  not state, because layers are pushed from effects, which must not depend on what they change.
- **Layout asks the container, not the device** (`web.table`), CSS is in layers (`reset, tokens, kit, game, page`), and
  `app.css`'s legacy global classes (`.card`, `.badge`, ...) still exist and leak onto any element of the same class: a
  kit component does not use them.

## The table {#web.table}

Status: **Built**: `web/src/components/table/`, `lib/table.svelte.ts`, `lib/pile.ts`, `lib/combat.ts`, `lib/animate.ts`.

The game screen is one grid at every window size (the old phone shell is gone). The invariants that are expensive to
rediscover:

- **Regions are resizable and sized by floors**: each boundary is a `Splitter`; a region is `minmax(FLOOR, SHARE fr)`;
  the floor is what its content needs (CSS, from tokens), the share is the player's, kept in the browser. Shares are
  read back from laid-out sizes after a drag, so a handle dragged past a floor stops there. No region is limited by a
  number in script.
- **Never measure content on the table.** Cards are sized by their containers; anything that makes the browser lay a
  container out at a trial size (an `auto` grid track, `min-content` floors, `:has()` over the board) restyles every card
  under it and took watch-mode style recalculation from 0.4 s to 13.5 s when it was tried (profiled 2026-11-28,
  `docs/reports/2026-11-28-table-performance.md`). The page step of the gate measures it.
- **N seats**: opponents are a row of panes that scrolls one per view when they do not fit; the player header has a
  strip form and a line form chosen by the pane's shape; commander tax and damage have a place at every size.
  `/dev/table?seats=4` renders the real table on a made-up state of up to six seats without the engine.
- **A pile** (identical permanents with a count) is sized and drawn from one function (`pile.ts`); when drawing and
  sizing disagreed, piled tokens were counted card by card and shrank the whole side.
- **Combat is animated from the state, not from events**: the schedule of who strikes when is computed once from the
  state, a flight lands where its card now is (`Landing`), and the game waits for the blows (`game.holdFor`), so the
  computer's next answer and auto-pass never run under a flight. `/dev/blows` plays scenarios with the real code and
  tunes the timings (`tune`).
- **What chance decided** (who chooses who goes first, dice, coins) arrives as `chance` in the state and is shown on
  the table; the game waits for it as for the blows.
- **Played** (`Played.svelte`): what came and went from the stack without the player seeing it there is shown for a
  moment in the stack's place, from `recent` (`kind`, `name`, `who`, `targets`), never repeated if still on the stack.

### Layout principles {#web.table.layout}

Status: **Built**: `web/src/lib/kit/tokens.css`, `web/src/app.css`, `web/src/components/table/Table.svelte`.

How every screen sizes itself; no screen gets a rule of its own for "small".

- **The container decides, not the device.** A part is as big as its content needs within what its container gives it;
  where it changes shape it asks its own container (`container-type`, `@container`, `cqi`/`cqb`): the game (`game`), the
  board, a pane, the hand row, a dialog's body, a page's column. The viewport is asked only for what is placed against
  it (dialogs, sheets) and for the device (`pointer`, `hover`, reduced motion). The Dialog's own width query is the only
  width query of the kit.
- **One scale.** Space, type, control heights (`--control-h`, bigger under `pointer: coarse`) and radii are tokens in
  `tokens.css`; no length in a component that is not a token or derived from its container.
- **The card is the table's unit**: a width and `--card-ratio`; piles, the stack, zone thumbnails and menus are sized in
  cards, and a card's width comes from its pane.
- **CSS is in layers** (`reset, tokens, kit, game, page`), and `app.css`'s global classes are in a `legacy` layer, so a
  component's rule wins over them without `!important`.

### The table's regions {#web.table.regions}

Status: **Built**: `web/src/components/table/Table.svelte`, `Seat.svelte`, `PlayerHeader.svelte`, `StackPanel.svelte`,
`AskBar.svelte`, `web/src/lib/kit/Split.svelte`, `Scroller.svelte`, `cssValue.svelte.ts`, `web/src/lib/table.svelte.ts`.

One grid: the top bar; the board and, when open, a docked side panel (log, settings); the hand row; the history or
watching bar. A region costs what its content needs and the player chooses the rest (shares: `web.table`).

- **The side panel** docks beside the table and the board gives it room; a game container under 66rem opens it as a bottom
  sheet instead (one component, two placements: `Panel`).
- **The top bar** is a container; its parts drop in order as it narrows: the last event, then the phases down to the
  current one, then the buttons to icons. The online state is a dot on the room button; the online bar under it exists
  only when there is something to do.
- **A pane is a size container.** The player's header has two forms of one markup, chosen by the pane's shape in CSS
  (Seat sets `--ph-axis`, PlayerHeader follows it with `cssValue`, never `:has()`): the **strip** at the start edge
  (avatar, life, zones, counted mana, marks) when the pane is wide and tall enough, the **line** at the outer edge
  otherwise. The line never scrolls; what does not fit wraps, the mana first. Under 30rem of pane it is one line.
- **The opponents' row** scrolls one pane per view, with snapping, when they do not fit at a usable card size, with scroll
  markers shown only while it scrolls (`scroll-state(scrollable: inline)`).
- **The stack is a region of the board**, never over it: a column at the board's end edge, or a one-line band under the
  players on a board under 36rem; always there, empty it says so.
- **One surface**: every region is `--surface-1`, the boundaries are the handles' lines.
- **One scroll policy**: every region that scrolls uses `Scroller` (thin scrollbar in its own gutter, edge fade while more
  continues); none hides its scrollbar.

### Phones {#web.table.phones}

Status: **Built**: `web/src/components/table/Table.svelte`, `PlayerHeader.svelte`, `StackPanel.svelte`, `AskBar.svelte`,
`OnlineBar.svelte`, `TopBar.svelte`.

The rule: what is always the same costs a line at most; what needs reading or a decision gets the room when it is there;
what is given back goes to the cards. All by container queries on `game`, `board`, `handrow` and `pane`.

- **Upright** (game under 36rem wide): your header moves under your hand (`--me-header: foot`, read by Table with
  `cssValue`), so your pane is all battlefield; the stack is a band of 2.25rem (the top object as a thumbnail, its name and
  target, then the rest), its default share nothing past its floor; the ask bar is the question on one line, its
  explanation only when it is not the usual one, and the answers in one row (no key names on touch).
- **Sideways** (game under 30rem tall): the ask bar beside the hand is one line plus one row of answers, so the hand row
  is small and the board takes the rest.
- **Open**: a sideways pane still spends its header's line (the strip needs 13rem of height).

### What floats and the motion layer {#web.table.floats}

Status: **Built**: `web/src/components/Overlays.svelte`, `CardPreview.svelte`, `RuleChip.svelte`, `web/src/lib/kit/Menu.svelte`,
`Dialog.svelte`, `Panel.svelte`, `web/src/lib/zoom.ts`, `web/src/lib/fx.ts`, `web/src/app.css`.

- **Menus, the side preview, the rule chip, the coverage tips and search results are popovers anchored to what opened
  them** (`anchor-name`, `position-area`, `position-try-fallbacks: flip-*`); CSS places them and keeps them on screen,
  not script. A dialog is a `<dialog>`, centred on a wide window and a bottom sheet on a narrow one; its body is a
  container, so a choice of cards lays out by the dialog's size. Toasts are manual popovers.
- **The card zoom** keeps its placement in script, because it is the game's motion (rises out of the card, glides
  between cards). On touch a tap opens the card sheet and a long press shows the zoom until the finger lifts (`zoom.ts`).
- **The motion layer** (`#fx`, `fx.ts`): ghosts of cards, a blow's flyer and sparks, floating numbers, targeting arrows
  and a dragged card share one fixed box over the game and under the top layer, with their own small stacking order, so a
  dialog always covers it. All motion scales by the animation setting and stops for reduced motion.

### Pages outside the game and how layout is checked {#web.table.pages}

Status: **Built**: `web/src/lib/kit/Page.svelte`, `web/src/routes/dev/sizes/+page.svelte`, `web/src/routes/dev/table/+page.svelte`.

- **`Page`** is a centred column (a container named `page`, `max-inline-size` in `ch`, safe-area padding); lists and
  galleries are `auto-fill` grids of `minmax(min(100%, …), 1fr)`, and headers wrap their actions under the title. The
  setup, decks and coverage pages use only this. Kit controls take their height from `--control-h`, an icon-only button
  is square, and a group of controls wraps.
- **`/dev/sizes`** shows any page at many window sizes at once (each frame its own viewport, from a small phone upright
  and sideways to an ultrawide); "Find overflow" lists what sticks out of a window, is cut off or squeezed. With
  `/dev/table` (the real table on a made-up state of up to six seats) it is where a layout change is looked at before it
  is committed.

## Bug reports {#web.reports}

Status: **Built**: `web/src/components/Report.svelte`, `web/src/routes/api/report/+server.ts`, `scripts/reports.py`,
`crates/tcg-play/tests/inspect.rs`.

The **Report** button (key `R`; also on the watch bar, which pauses watching) opens a dialog. The report is one JSON
object: the player's text, the game's **replay text**, where the game was (turn, step, answers, outcome, lives, the
decision with its option labels, the stack, the last 40 log lines), the card under the pointer, settings, and the page
(URL, size, touch, user agent). It is POSTed to `/api/report`, which saves it as `<time>-<first words>.json` with the
commit the server runs from (`+changes` when `crates`, `cards` or `web/src` differ from it):

- Under `vite dev`: in `reports/` at the repository root.
- A deployed server: only when `REPORTS_DIR` is set, with a 4 MB size limit and 60 reports an hour; otherwise it answers
  501 and **the page downloads the report as a file** (`tcg-report-<time>.json`) instead. Nothing is sent anywhere else.

`reports/` is git-ignored. `scripts/reports.py` works the folder: `list`, `show` (without the replay), `replay` (writes
`target/report.replay` and prints the `inspect` test command that plays it to that moment), `done REPORT STATUS NOTE`
(moves it to `reports/done/` with `fixed | not-a-bug | cant-reproduce | duplicate`). The `inspect` test is `#[ignore]`d
and is a debugger, not a check. A report holds a replay, hence every deck and answer of the game: handle as such.

An online engine panic also saves a report (`web.online.ladder`).

## Online play {#web.online}

Status: **Built**: `web/src/net/`, `web/src/lib/server/netlog.ts`, `web/src/routes/api/{ice,net}/`,
`web/relay.mjs`, `scripts/online-e2e.mjs`, `scripts/net-usage.py`.

A group of friends play together (Commander first), two to six seats, the rest watching. **Information is hidden by
the page only**: every browser has every deck, the seed and the whole history. Play against untrusted opponents is a
different system (`web.designed`).

### The guarantee {#web.online.guarantee}

Status: **Built**.

**The shared game survives whatever happens**: a disconnection, a reload, a desync, an engine panic, a lost peer. A
choice that trades this away is wrong. It follows from:

1. **The history is the game.** The engine is derived from it and can be thrown away and rebuilt at any time.
   Nothing is recorded only in an engine. (This is `engine.api.replay`'s "a game is a pure function of its inputs",
   used as the replication scheme.)
2. **The history lives outside the engine**, in JavaScript and IndexedDB, because a trapped wasm instance is not
   trusted.
3. **Tried, saved, sent, shown**: the writer's engine applies an answer first; only one that worked is saved, then sent.
   An answer that panics is never sent: the engine is rebuilt and the player chooses again.
4. **Every peer has everything**, so any one of them (or none, from its own saved copy) reopens the room.
5. **Nothing is deleted**: losing branches and rewound entries stay.

### What is whose {#web.online.libraries}

Status: **Built**: `web/src/net/room.ts`, `sync.ts`, `sign.ts`, `store.ts`, `history.ts`, `online.svelte.ts`.

Not ours: rooms, signalling, the WebRTC mesh, chunking, TURN use and the verified user id are **Trystero** 0.27 (pinned;
it is young, so it is reached only through `room.ts`). Ours: what an entry is and which branch is current (`history.ts`),
who may write what, replication of signed streams (`sync.ts`), the page's saving (`store.ts`) and the recovery ladder
(`online.svelte.ts`). `sync.ts` and `history.ts` import nothing at run time, so the simulator (`net/sim/`) runs the
page's own code. Yjs is **not** used any more (it was replaced on 2026-11-30: anyone could delete or overwrite anything
in a Yjs document, which signatures cannot prevent); the comment at the head of `room.ts` still says Yjs and is stale.

### The history {#web.online.history}

Status: **Built**: `web/src/net/history.ts`.

An `Entry` is `start`, `answer` or `rewind`:

| Kind | Holds | Written by |
|---|---|---|
| `start` | seed, the deck lists, `seats` (user ids, in turn order), `version` (the build id) | the room leader, if permitted |
| `answer` | `parent`, `epoch`, `seat`, `option` (index into `legal()`), `human`, `hash?` | the player of the deciding seat |
| `rewind` | `parent` (the entry play goes back to), `epoch` | a player of the game |

The entry's id is its stream and number (`sync.ts`), so nobody can write one under another's id. `hash` is the state hash
after the answer and is carried by the **last answer of a batch** (an answer plus what the writer's automations did),
not by every answer. There is no concession entry and no chain hash.

- **Answers have one writer.** Only the decider can answer, so within an epoch two answers for one place can come only
  from a double writer (two tabs, a reload that answers again).
- **A start or rewind begins an epoch** (`nextEpoch`: one more than any known). The **current branch** is the one of the
  greatest `(epoch, author, id)` among starts and rewinds that count and whose history is complete, then its answers in
  order, taking only those written by the player of their seat. It is a pure function of the set of entries, so every
  peer with the same entries picks the same branch in any arrival order. Of two answers at one place, the one more
  answers follow wins, then the smaller id, so an answer a page forgot and wrote again, arriving late, never undoes what
  was played after the second.
- **Permissions** (`permitted`, `allowed`): an answer counts only from the player of the seat that decides; a start counts
  when no game has begun, or when its writer sits in the game that counted last; a rewind counts when its writer sits in
  the game it goes back into. So a watcher cannot take a game over. No vote and no clock exist: any player of a game may
  rewind it to any entry. Restrictions would be added in these two functions and nowhere else.
- The page applies the current branch to its engine (`Online.#sync`): it finds the common prefix with what the engine has
  applied, jumps back if needed, then applies the rest with the `answer` command, comparing each carried hash to the
  engine's.

### Replication {#web.online.sync}

Status: **Built**: `web/src/net/sync.ts`, `store.ts`, `sign.ts`.

- **Signed append-only streams.** Each page load writes one stream of records numbered from 0, each signed (ECDSA P-256)
  with its player's key. Record 0 holds the key and a nonce; the stream id is a hash of both and its writer is the user
  id the key hashes to (Trystero's identity, read from its IndexedDB). A record is taken only in order and only if its
  signature is its writer's, whoever passes it on. The records are the entries, the player's `member` record (name, deck,
  build, join time, watch) and `links` (whom it is connected to).
- **A page that lost its storage starts a new stream.** One who signs two records for one place is a forger: both
  records, passed on as a `proof`, freeze that stream at the place for everyone. Own records are saved with IndexedDB
  `strict` durability **before** they are sent: Chrome otherwise reports a write done before it reaches the disk, and a
  killed browser came back without records its peers held, wrote them again differently, and was frozen as a forger.
- **Wire**: `update` (records), `have` (per stream, a count and a running hash of signatures) answered by `diff`, every
  5 s a `sum` digest answered by `have` from a peer whose own differs, and `proof`. A page passes a peer's update only to
  its own peers that the sender's record does not name as linked, so two players who cannot connect still play through a
  third without every answer being sent about 12 times in a four-player room.
- **A page answers nothing until it has caught up** (`Remote.held` is `catching-up`): it asks the first peer that
  connects, then each other; caught up once all connected peers have answered, or after 5 s with nobody there. Until
  then the board is locked and it writes nothing, not even a rewind.
- **Rooms saved before the streams** (database `tcg-room-<id>`) do not open; the lobby offers to delete them. New rooms
  are `tcg-log-<id>`.

### Rooms, identity and the lobby {#web.online.rooms}

Status: **Built**: `web/src/net/room.ts`, `online.svelte.ts`, `components/Online.svelte`, `OnlineBar.svelte`.

- A room is a random 128-bit id in the link's fragment: `/play/room#room=<id>`. A user id is Trystero's verified key
  hash; a seat belongs to a user id. A player who lost their storage has a new one, and any player may give them the
  seat by a new start.
- **The room leader** is the first present member by join time; they press Start. Seats are the present players in join
  order, the first six; those who chose to watch and any past the sixth watch. After the start the leader is an
  ordinary player.
- **Start is blocked** unless the page has caught up, the starter is seated in the previous game (if any), at least two
  players are present, every player's `version` equals the first's, and every player has a deck. The compared version is
  the build id (hash of the wasm and the bundle), which covers the card database as it covers the rules.
- The room's link has no build in it: there is one build served at a time (see `web.designed`).

### Hidden information online {#web.online.hidden}

Status: **Built**, with a stated limit.

Online a page reads its own seat's view (`state seatN`: `Audience::Player(N)`, and another player's decision blanked, so
the question a hidden choice asks is not sent to the screen). That is **presentation, not secrecy**: the engine in every
browser holds every deck in order and the seed, so developer tools show every hidden card, and a page can compute the
shuffled library. A peer also sees every other peer's IP address. This is accepted for friends.

What would make it real is not a page change: a server that holds the one `Game` and sends each player only
`view(Audience::Player(p))` and `events(p)` (`engine.api.views`, which already hides in the kernel and not in the
host), with an object's id and key no longer following deck-list order (today they do, and survive shuffling) and a
non-reproducible shuffle. `engine.api.views` is the contract such a server would use; nothing in the page depends on
the engine being local except `engine.ts`, but the page reads the game through `game.svelte.ts` and the session's JSON,
so the seam is the session's command interface (`web.engine.commands`), not a `GameSource` type (there is none in the
code).

### The recovery ladder and the safety nets {#web.online.ladder}

Status: **Built**: `web/src/net/online.svelte.ts` (`#sync`, `#rescue`, `rewindTo`), `history.ts`, `sync.ts`.

| Failure | Net |
|---|---|
| Desync (a carried hash differs from the engine's) | One rebuild from the history, then `trouble`: the board is locked (`Remote.held` is `trouble`) and a rewind is the way on |
| Engine panic on one's own answer | It was never sent: `#rescue` rebuilds the engine, the answer is dropped, automations stay off until the player acts (`#careful`) |
| Engine panic on another's answer | The same rebuild, then the same ladder |
| Double writer | A tab lock, saving before sending, synchronizing before answering; if it still happens both are kept and `current` picks one (above); a rewind can go to the other |
| Reload, crash | Records in IndexedDB; rejoin by replay |
| A forger | Refused on arrival or kept and not counted; a `proof` freezes the stream; the page says once, quietly, who passed it on |
| Storage lost or refused | The other peers' copies; the page asks for persistent storage |
| Everyone leaves | Any one reopens the room from its saved history |
| A player gone | The game waits for them; there is no concession |

The designed ladder had two more steps (agree on the last entry whose hash is the same for all and rewind everyone to
it; show a peer whose engine keeps differing another peer's engine) which are not built; "trouble" ends in a manual
rewind (`web.designed`).

### The server's part {#web.online.server}

Status: **Built**: `web/server.mjs`, `web/relay.mjs`, `src/routes/api/ice/+server.ts`, `src/routes/api/net/+server.ts`,
`src/lib/server/netlog.ts`, `compose.yaml`.

The server keeps no game and sees none. It does three things for online play:

- **The signalling relay** at `/relay` (Trystero's `ws-relay`): introduces the browsers of a room. A build without one
  (no `VITE_RELAY`) uses Trystero's public Nostr relays, which see encrypted connection messages; `?relay=public` forces
  them.
- **TURN credentials** at `/api/ice`: `TURN_URLS` with `TURN_SECRET` (coturn's `static-auth-secret`; each answer
  carries credentials good for a day, the username naming the browser) or fixed `TURN_USERNAME`/`TURN_CREDENTIAL`; empty
  when unset (STUN only). Without TURN, players behind NATs that cannot be punched through never connect. Rate-limited
  to 60 answers an hour per address.
- **The connection log** (`NET_LOG_DIR`, `/api/net`, `scripts/net-usage.py`): to see misuse of the TURN server and how
  many players need it. A page in a room reports its peers' routes (direct or TURN), failures and round trips, with a hash
  of the room's id (never the id: it opens the game). One file a day, deleted after `NET_LOG_DAYS` (30). The lobby's
  privacy line says it exists.

The lobby shows each peer's route and why someone could not connect (`?ice=relay` allows only TURN; `?ice=host` only
this machine's addresses, for tests).

### Tests {#web.online.tests}

Status: **Built**: `web/src/net/sim/`, `scripts/online-e2e.mjs`.

- `npm run test:net` (in the commit gate when `web/src` changed): simulated peers, seeded, on a virtual clock, with
  fake signing so a seed replays (`sim/keys.ts`; real keys in `sim/sign.test.ts`). They run loss, repeats, reordering,
  splits, reloads, lost storage, racing rewinds, reloads while saving and a forger. Every honest peer must end on the
  same branch with the same entries, nothing received lost, no double writer but after lost storage, nothing of the
  forger's counting, no honest player taken for a forger. `node src/net/sim/report.ts` measures a long game.
- `scripts/online-e2e.mjs` (not in the gate; needs Chromium, and `ICE=relay` needs coturn): two browsers, or four with
  `SEATS=4`, play over WebRTC on one machine with injected faults (a reload, a killed browser, racing rewinds, engine
  traps, wrong hashes) and checks the connection log against what the pages saw.
- Not tested: real NATs, other browsers' WebRTC behaviour, the public relays at scale.

## What is designed and not built {#web.designed}

Status: **Deferred** (owner, 2026-12-14: no current need). Decided 2026-11-26 in `docs/archive/architectures/web.md` (the
record); none of these exists in the code, checked 2026-12-14. **Peer-to-peer play with a shared history
(`web.online`) is the final form of online play**; the authoritative server below is deferred with the rest, and
`engine.api.views` stays its contract should it ever be built.

| Item | What was decided | Reality now |
|---|---|---|
| Two builds served (`/b/<id>/`), a previous build for finishing games and rooms | Keep current plus one previous build; a build is the engine | The server mounts one build; a game of another build is shown, not played |
| The deck checker as its own wasm (`tcg_deck.wasm`) and `cards.json` | One implementation of the deck rules for editor, library and setup | Deck rules run in the engine at game start; the editor's `deckview.ts` has its own problem list (size, colors, pairs) |
| `/settings` route | Preferences as a page | `Settings.svelte` is a panel in the game |
| `Game.mode = 'room'` and a room header in the games list | Online games listed with the others | `GameMode` has no `room`; rooms are not in the store |
| Replay format v2 with the card database hash and build id | A replay that refuses another build | `tcg-replay 1 and 2` carry only the seed, decks and answers |
| Accounts, server decks and games | Behind `/api`, same stores | None |
| Offline play (service worker) | Cache by hashed names | None |
| Translations | Messages for other locales; the session's text as message ids | English only; `labels.rs` and `log.rs` produce English |
| The ladder's steps 3 and 4 (agree on a last common entry; play from another peer's engine) | See `web.online.ladder` | Not built |
| An authoritative server (hidden information that holds against a hostile player) | The engine on a server, views per player | Not built; `engine.api.views` is its contract |
| Online start comparing the card database's hash and a golden game's hash | Block Start on any difference | Only the build id is compared |
| Entries keeping the answer itself besides its index | So a history can be replayed on a fixed build | Only the index is kept |

## Traps {#web.traps}

Status: **Built**.

- `lib/types.ts` mirrors JSON that `view.rs` writes by hand. A field added on one side only is not a compile error.
- A state's object `id` is the engine's `ObjectId` printed (`oid`); `key` is the physical card (`instance`) and is the
  stable identity across zone changes (400.7 makes the id new). Animations and piles key on `key`.
- Option indices (`Option.i`) are valid for **one** pending decision. Anything that answers more than once must read the
  newest state each time (`answerSequence`).
- Rewinds show what comes next (the library order is the seed's), so they are off by default locally; online only
  `undo` rewinds, and it rewinds for everyone.
- `engineVersion()` hashes the wasm **and** the bundle: rebuilding the pool changes the build id and makes every saved
  game `stale`, which is correct.
- `startPlay` and the stores are singletons living as long as the tab; code that assumes a fresh `game` on navigation is
  wrong.
- Never start the engine, write a store or open a room from a `load` function.
- Do not put a color value, a page-local button style or an `auto`/`min-content` track around the table in a component.
- `scripts/reports.py` and `.gitignore` still say reports are saved by `web/vite.config.ts`; it is
  `src/routes/api/report/+server.ts` now.
