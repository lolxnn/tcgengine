# The simulator as a web app: routes, pages, data and one component kit

Status: design, 2026-11-26. Nothing of it is built. The page in `web/` today is a single Svelte 5 + Vite
screen; this is what replaces its shell. The order of work is in `docs/ROADMAP.md` ("The simulator as a
web app"). Online play's own design is `docs/architectures/multiplayer.md`; section 5.6 changes its
builds rule (amended there too).

Decided by the owner on 2026-11-26: the server keeps the current build and one previous build, where
rooms and local games made with it finish, a build being the engine (5.6); a game of an older build is
not played, its summary shown (5.2); the translation infrastructure from the start, English only for now
(11); deck checks outside `/play` come from a small wasm of their own (4.2); offline play is a later
phase (10); watch mode keeps only its last game (5.2); bug reports are downloaded by default (2); the
style rules are written, not checked by the gate (6.1). Two reviews of the design (2026-11-26) are
folded in.

**Why.** The page grew one feature at a time, and it shows:

- No routing. The fragment means three unrelated things, each read in its own place (`#replay=` in
  `lib/share.ts`, read then deleted; `#room=` in an effect of `App.svelte`; `#coverage` reloads the page
  from `main.ts`). Every other screen is a boolean on `ui` (`newGame`, `deckBuilder`, `online`, `help`,
  `summary`, `report`), kept to one at a time by an effect that closes the others, and the keyboard is
  switched off by a hand-kept `dialogOpen()` list.
- A reload keeps the game by luck: one replay in `sessionStorage`, written on `beforeunload`. Another tab,
  or a crash before unload, loses it. There is no list of games to go back to.
- Decks aren't objects. A saved deck is a name and a text in `localStorage`, reached only from a
  "Deck…" dropdown in the new-game dialog (marked ★). The deck builder is a dialog over the game, and the
  new-game dialog is two raw text areas, for exactly two seats.
- No shared components. Each dialog has its own `.modal`/`.box`, its own Escape handling and its own
  styles; buttons, selects and lists are styled where they're used; 91 distinct hex colors, 21 gradients
  and 41 shadows are spread over the components; phones have a second shell (`components/mobile/`).
- The landing page is the game: opening the site downloads and starts the engine (`tcg_play.wasm`,
  3.7 MB, and `pool.bundle`, 8.4 MB) before anything else can be done.

What works and stays: the session and the engine bridge (`lib/game.svelte.ts`, `lib/engine.ts`), online
play (`net/`), the board's drawing and its animations (FLIP, combat blows, drag to cast, card zoom),
the computer player. Their interfaces are kept; section 7 says what changes around them.

## 1. Principles

1. **The engine runs only under `/play`.** Every way of playing (hot seat, against the computer, watch
   mode, online, a replay) is a page under `/play`, and only there is the engine loaded. The landing page,
   the decks, the coverage map and the settings never load it. (The deck checker, 4.2, is not the
   engine.)
2. **Every URL is a place.** A reload, a bookmark, Back and Forward show what the URL names, and only
   that: `/play/g/ab12…` is that game, at its last answer, on any reload, in any tab (one tab at a time:
   5.4).
3. **Navigating writes nothing.** No `load` function writes to a store or starts loading the engine:
   SvelteKit preloads a link's `load` when the pointer rests on it (`data-sveltekit-preload-data`).
   Creating something is a click handler (`put`, then `goto(…, { replace: true })`). The one
   exception is opening a shared replay link (section 3, "Replays"): links from outside aren't preloaded,
   and opening the same one twice finds the same game. Reading is allowed anywhere: a page outside `/play`
   may load the catalogue and the deck checker (4.2), which aren't the engine.
4. **Every screen is built from the kit (section 6).** A page writes layout and nothing else: no
   page-local button, dialog, input or list styles. What the kit lacks is added to the kit first.
5. **Nothing is lost.** Decks and games are written as they change, each answer as it is made, not on
   unload; deleting is a soft delete (5.1); the whole library exports to one file.
6. **n seats.** No screen assumes two players (the standing rule): seats are a list, seat colors are
   tokens for as many seats as a format allows, setups take a number of seats.
7. **No feature needs our server except the ones that are about it:** keeping bug reports when
   configured, our own signalling relay (`/relay`), and, later, accounts. Online play still works with the
   public relays.
8. **Every word a new screen shows is a message** (section 11), so translating is added later without
   touching components. English only for now.
9. **Commander is native, not an afterthought.** It is the format the group plays (`multiplayer.md`:
   "Commander first"), and every screen is designed for it from its first version, Constructed being the
   simpler case:
   - **Decks:** a deck has a commander slot (one, or two where 702.124 allows it) at the top of the editor;
     the gallery can be filtered to the commander's color identity (903.4); the checker judges 903.5
     (100 cards, singleton and its exceptions, identity); the library's tiles show the commander.
   - **The setup:** Commander as a format with its own seat count (four by default, drawn as four even
     while the session offers two) and its starting life.
   - **The board and the panels:** the command zone, commander tax (903.8) and commander damage from each
     opponent's commander (903.10a) have a place in every layout, the compact one included, designed for
     four players, not added beside a two-player board.
   - **The landing and the lists:** a game or deck shows its commander first.

   The engine already plays it (`docs/architectures/commander.md`); the page's job is not to treat it as an
   option.

## 2. Platform

**SvelteKit with `@sveltejs/adapter-node`, client-rendered.** The root `src/routes/+layout.ts`:

```ts
export const ssr = false;      // pages render in the browser only: the engine is wasm, and nothing
                               // about a game can be rendered on a server anyway
export const prerender = true; // each route's HTML shell is built once, served as a static file
```

Routes with parameters (`/play/g/[id]`, `/decks/[id]`) can't be listed at build time: they set
`prerender = false` and the Node server answers them with the same client-rendered shell.

**Assets with hashed names.** SvelteKit copies `static/` as it is, without hashing. So the engine's files
don't go there: `scripts/web.sh` and `tcg bundle` write `tcg_play.wasm`, `pool.bundle`, `cr.txt` (and
later `tcg_deck.wasm`, `cards.json`) into `web/src/lib/assets/` (not committed), and the code imports each
one's URL (`import wasmUrl from './assets/tcg_play.wasm?url'` in `lib/engine.ts`). Vite emits them under
`_app/immutable/` with a hash in the name; adapter-node serves them compressed and cached for good. The
hashed names are what lets two builds share an origin (5.6) and a later service worker (10) cache files
without pairing a page with another build's engine. `static/` keeps the icons, the manifest and
`coverage.json`, which `scripts/coverage-map.py` writes and no build needs (the coverage page says when it
is missing).

**SvelteKit 3** (3.4, checked 2026-11-26) differs from the 2.x most write-ups describe: its options are
passed to the `sveltekit()` Vite plugin (no `svelte.config.js`); `$lib` is gone, replaced by subpath
imports (`#lib/*` in `package.json`); `dev` and `browser` come from `$app/env`; `$app/paths` has
`resolve()` and `asset()` and no `base`. A server route that needs an environment variable reads
`process.env`, the server being Node.

**The server** is a custom one, `web/server.mjs`: `adapter-node`'s `build/handler.js` mounted on a Node
`http` server, which also takes the WebSocket `upgrade` for `/relay` (Trystero's relay,
`@trystero-p2p/ws-relay/server`, attached by `web/relay.mjs`). About twenty lines, on stable APIs;
SvelteKit's own WebSocket support (experimental at the time of writing) can replace it later. The relay
takes only `/relay`'s upgrades (`noServer`): a `ws` server attached with `server` answers every other
path's upgrade with a 400, which would cut Vite's hot-reload socket in dev. The server raises
adapter-node's body limit to 4 MB for reports (`BODY_SIZE_LIMIT`). From phase 5 it mounts two builds, the
current one at `/` and the previous one under `/b/<id>/` (5.6).

**Server routes.**
- `/api/report` (`src/routes/api/report/+server.ts`): today's `reports()` plugin in `vite.config.ts`.
  The dev server saves reports in `reports/`, as today. A deployed server saves them only when it is
  configured to (a directory, a size limit, a rate limit); otherwise it answers that it doesn't, and the
  page downloads the report as a file, as a static build does today.
- `/api/ice` (`src/routes/api/ice/+server.ts`): the TURN servers for online play, from `TURN_URLS` and
  `TURN_SECRET` (time-limited credentials) or `TURN_USERNAME`/`TURN_CREDENTIAL`; none when unset
  (`multiplayer.md`, "What we don't write"). Each answer is logged when `NET_LOG_DIR` is set.
- `/api/net` (`src/routes/api/net/+server.ts`): a page's report of its connections while in a room, kept
  in the connection log (`multiplayer.md` §10); the code shared by both is `src/lib/server/netlog.ts`.
- Later: `/api/auth/*`, `/api/decks`, `/api/games` (5.5).

**Dev and build.** `scripts/web.sh` builds the wasm and the bundle (into `web/src/lib/assets/`), compiles
the messages (`npm run messages`), then runs `vite dev`, or `build`, `preview`, `serve` (the build behind
`server.mjs`, as in Docker). The gate's page step, when the page changed, compiles the messages and runs
`svelte-kit sync && svelte-check`. The Dockerfile's last stage runs `node server.mjs`; from phase 5 it
builds the page twice (5.6).
- **The relay in dev:** a Vite plugin (`vite.config.ts`) attaches `web/relay.mjs` to the dev and preview
  servers, so `vite dev` plays online through `/relay` as production does. Reports are a server route
  (`src/routes/api/report/+server.ts`) in dev and production alike.
- **Tests:** `window.tcg` (the hook `scripts/online-e2e.mjs` drives) stays, set when the engine starts.
  `online-e2e.mjs` keeps starting its own relay, and runs against the built server (`node server.mjs`,
  `/play`).
- **Messages** (11) compile with the npm package of inlang's message-format plugin, named by path in
  `project.inlang/settings.json`, so neither the gate nor the Docker build fetches plugins from a CDN. A
  plugin that fails to load still reports "Successfully compiled", with no messages: the type check is
  what catches it.

**Why not stay on plain Vite.** Svelte 5 has no maintained router of its own; a hand-written one would
work, but layouts (one shell for the site, one for `/play`), per-route loading, server routes and a place
for accounts are what SvelteKit is. Its costs here are small: no SSR to keep working, and the engine
already loads lazily.

## 3. Routes

| Route | What it is | The engine | A reload |
|---|---|---|---|
| `/` | The landing: what this is, Play, Decks; your games to resume; the coverage numbers | no | the same |
| `/decks` | Your deck library and the presets; import a list; new deck | no | the same |
| `/decks/[id]` | The deck editor (4.2) | no | the same deck, as saved |
| `/play` | The games: resume one (a list), start one (the setup, 4.3), join a room | starts loading | the same |
| `/play/g/[id]` | A local game: hot seat, against the computer, or a replay | waits for it | that game at its last answer |
| `/play/room#<id>` | An online room: the lobby, then its game | waits for it | the room (its history is in IndexedDB) |
| `/play/watch` | Watch mode: the computer plays every seat, one game after another | waits for it | the last watched game, paused at its next decision |
| `/play/replay#r=…` | Opens a shared replay link: saves it as a game and goes to `/play/g/[id]` | waits for it | see "Replays" |
| `/coverage` | The coverage map (today's `#coverage`) | no | the same |
| `/settings` | Preferences: automations, view, animations, sound, the computer's speed | no | the same |

- **Secrets stay in the fragment.** A room's id is what lets anyone join it, so it stays where
  `multiplayer.md` §2 put it, in the fragment, which never reaches a server or its logs; a replay too (it
  holds every deck and answer). Paths carry only what may be logged: the route, a local game's id.
- **Loading the engine.** `/play`'s layout component (not a `load` function: principle 3) starts loading
  the engine when it is first shown; navigation never waits for it. The pages that play (`g`, `room`,
  `watch`, `replay`) wait for it and show its progress meanwhile.
- **Load reads only route parameters.** A game page's `load` reads `params.id`, nothing from the URL's
  query or fragment, so changing either doesn't reopen the game. The page reads them from `page.url`.
  The other side of this: a navigation that changes only the fragment (`/play/room#a` to `/play/room#b`)
  neither remounts the page nor runs `load` again, so the room page follows `page.url.hash` itself,
  leaving one room and joining the other.
- **In-game panels are not routes.** The log, the engine panel, the summary, help and the report dialog
  belong to the game page. Which one is open goes in the query (`?panel=log`), written with
  `goto(url, { shallow: true, replace: true })` (which leaves scroll and focus alone), so a reload keeps
  it and closing one is not a Back. (`page.state` is empty after a reload, so it can't hold this; and
  SvelteKit 3 deprecates `replaceState()` for this same `goto`.)
- **Replays.** Opening a replay link saves it as a game of mode "replay" with `source` set to the replay's
  hash, and replaces the URL with that game's; opening the same link again finds that game by `source`
  instead of copying it; if that game was deleted, it makes a new one. A replay never changes: "play on from
  here" makes a new game from its answers up to that point.
- **Old links** keep working: `/#replay=…`, `/#room=…` and `/#coverage` are redirected by the root layout
  in the browser, before the landing is drawn (the fragment never reaches the server).
- **Navigation.** One header on every page outside a game (Play, Decks, Coverage, Settings); a game
  takes the whole window, with a way back to `/play`. In a game of the previous build (under `/b/<id>/`,
  5.6) every way out leads to the current build's pages, not that build's.

**What lives across navigation.** The engine instance and an open room's connection live as long as the
tab: going from a game to `/decks` and back neither reinstantiates the wasm nor rejoins the room. A room
is left only by Leave, or by opening another room. (Instantiating the wasm and decoding the bundle are
what cost, not the download, which the HTTP cache keeps.)

## 4. Pages

### 4.1 The landing (`/`)

Small and fast: no engine, no catalogue. What this is in two lines; two big actions, Play and Decks;
"Continue" with the last few games (headers only, 5.2: mode, players, decks, turn, who must act, when);
a room you're in; the headline coverage numbers with a link to `/coverage`.

### 4.2 Decks (`/decks`, `/decks/[id]`)

**As built (2026-12-05).** The library (`routes/decks`) is a list, one row per deck (`DeckRow`): the art
that stands for it (its commander's, else its first creature's), its name and commanders, format and
colors, size, when it was edited, and a ⋯ menu (Open, Duplicate, Copy the list, Delete); the whole row
opens it. One grid for all rows (subgrid), so the columns line up; on a phone the facts go under the name.
Above it: search (a deck's name or a card in it), sort (last edited, name), **Import** and **New deck**.
Import is a shortcut: a dialog takes a list (the name second, optional) and the new deck opens in the
editor. The presets are listed below, read-only, with Copy.

The editor (`routes/decks/[id]`, `components/decks/DeckEditor.svelte`) is a page that scrolls as one:
- **Header:** the deck's art, its name edited in place, its format, the first problem found (or "No
  problems found"), its size, "Saved". The **Import / Export** menu: Edit as text (the list in a dialog,
  for those who prefer typing it), Copy the list, Download as text, Duplicate, Remove every card, Delete;
  a preset's: Make a copy, Copy the list, Download.
- **The add bar** (sticky): a search that shows only what matches, never the whole pool (whole name first,
  then names starting with the words typed; "4x bolt" adds four), filtered to the commanders' colors for
  the main deck (903.5c); **Main / Sideboard** says where a card goes. Then the view: **Stacks** (the
  default; a column per group, the cards overlapping to their title bars, Endstep's look), **Grid**, or
  **List** (rows with −/+, flowing into as many columns as fit); grouped by **mana value** (the default:
  lands, 0 … 4, 5+), **type**, **color** or **none**; a card-size slider. Kept per browser. Under 640 px
  Stacks shows as Grid.
- **The counts line:** creatures, spells, lands, the colored symbols; "Fill with basics" fills to 60 (100)
  in proportion to them.
- **The commanders** above the deck, in their slots. An empty slot offers the cards of the deck that can
  be one (903.3); a second slot appears only beside a commander with a partner ability, offering the
  cards that pair with it (702.124h–m: partner, the same partner—[text], partner with the other's name,
  choose a Background, Doctor's companion; `deckview.canPair`).
- **A card:** hover for its preview (a long press on a touch screen); on a mouse, − and + over it and a
  right click takes one out; a click (a tap) opens its sheet: the card large, −/count/+, To sideboard (or
  main deck), Commander, Remove. Copies show as a count at its title bar. Limits: 4 (1 with a commander),
  basics any number; exceptions are the engine's check.
- **The sideboard** comes last, apart. It saves as you edit (half a second after the last change, and on
  leaving).

The problems shown (`deckview.deckProblems`): the size (100 with a commander, 60 or more without),
cards not playable here, cards outside the commanders' colors, commanders that can't be together. The
engine's own check runs when a game starts. The piece still to come is the checker below.

**The deck checker** is a second, small wasm, `tcg_deck.wasm`, built from the engine's own deck rules: it
parses a list, checks it for its format and makes random decks. One implementation of those rules, used
by the editor, the library's tiles and the setup; the engine's check when a game starts stays (it is the
same code, so they can't disagree), and its message is shown there. The rules today read compiled card
definitions (`tcg-kernel/src/game.rs`, the Commander checks of 903.3 and 903.5, copy limits from
`deck-any-number` and `deck-up-to`), which come with the 8.4 MB bundle; the checker gets them from
`cards.json` instead (below), so those checks are rewritten to read a card's deck data rather than its
definition, in one place both builds use.

**The catalogue**, `cards.json`: every playable card's printed data (`PoolCard`: name, image, text, cost,
colors, types, P/T) and its deck data (copy limit, color identity, basic land types, can be a commander),
written by `tcg bundle` from the same compiled pool as `pool.bundle`, so the two can't disagree. Today
this is only known after the engine starts (the session's `pool` command). With the whole paper pool it
will be several MB, so only the editor and the setup load it; it is measured in phase 4, and split (deck
data apart from text) if that's too much.

### 4.3 Play (`/play`)

The engine starts loading as the page is shown (with its progress), while the player sets up.

- **Resume:** the game store's games, newest first, with their state (your turn, finished, a room
  waiting for a player, made with an earlier engine). Delete, export (a replay file or link).
- **New game, one screen for every mode.** A format (Constructed, Commander), then the seats: as many as
  the format allows, each with who plays it (a person at this screen, the computer, random moves, a
  friend online) and its deck, picked from the library as a tile (or a random deck, or a random legal
  Commander deck, from the checker). Pasting a list is "Import" in the deck picker, never a text area
  here. Advanced, folded: the seed, who starts. Start makes a game (5.2) in its click handler and goes to
  `/play/g/[id]`; a seat for a friend makes a room and goes to the lobby, where the friends' seats fill.
- **Join a room** by its link.
- Watch mode.

Until the engine's n-seat session (ROADMAP, online play phase A) the setup offers two seats; it is drawn
for n from the start.

### 4.4 A game (`/play/g/[id]`, `/play/room#<id>`)

Today's game screen, on the kit: the board, the panels, the decision, the dialogs. Section 7 says what
moves as it is and what changes. History mode (stepping through the game) stays a mode of the game page.

**Choices and the board.** Choices made on the board (targets, attackers, blockers, mana, and any choice
of permanents) stay on the board, with the decision box saying what is asked; the board stays live, hover
and zoom included. A choice that stands on its own (a number, a color, a name, a mode, yes or no, an order)
is a dialog, and even then the board can still be looked at: the dialog can be put aside, as today
(`ui.dialogHidden`), and a card in it zooms. The kit has both forms (6.2): the modal Dialog and the
non-modal Panel docked beside the board.

## 5. Data

### 5.1 Decks

```ts
interface Deck {
  id: string;            // a random UUID: decks from two devices or an account merge without clashes
  name: string;
  format: 'constructed' | 'commander';
  commanders: string[];  // card names, also counted in `cards` (a rule kept in lib/store/ only)
  cards: [name: string, count: number][];
  sideboard?: [name: string, count: number][];  // (2026-12-05) absent when empty; not sent to the engine
  created: number;
  updated: number;
  deleted?: number;      // a soft delete: only { id, updated, deleted } is kept, so a sync can't bring it back
  from?: string;         // the preset it was copied from
  check?: { build: string; problems: string[] };  // the checker's verdict, for that build; redone when
                         // the deck changes or the build is another
}
```

The text list stays the format for import, export and the engine (`Commander: Name`, a `Commander`
heading, `4 Shock` or `4x Shock` lines), read and written by the checker. A `Sideboard` heading starts
the sideboard (blank lines don't end it; another heading does), as does an `SB: 4 Shock` line; export
writes it last, under its heading. The engine gets the main deck and commanders only (`textOf`). Presets are decks in the code, never stored;
the user's are in IndexedDB.

### 5.2 Games

Two object stores: the header, small and read by every list, and the answers, which only grow.

```ts
interface Game {
  id: string;
  mode: 'hotseat' | 'computer' | 'watch' | 'replay' | 'room';
  created: number;
  updated: number;
  deleted?: number;
  seats: { who: 'local' | 'computer' | 'random' | 'remote'; name: string; deck?: string; deckText: string }[];
  seed: string;          // the engine's seed is a u64: a JS number loses it above 2^53
  build: string;         // the build (5.6) the game is played with
  answers: number;       // how many answers it has
  turn: number;
  pending?: number;      // the seat that must act; none when the game is over
  result?: string;
  summary: { turn: number; life: number[]; lines: string[] };  // kept up as it is played: what is shown
                         // of a game no build here can replay
  source?: string;       // mode 'replay': the hash of the replay it was opened from (indexed)
  room?: string;         // mode 'room': the room's id; its history is the room's own document
  kept?: true;           // mode 'watch': kept by the player, listed with the others
}
// answers: keyed [gameId, i]: { answer, hash? }, one small record per answer, written as it is made;
// `hash` is the state's hash (the session's `hash`) on the answer that starts a turn.
```

- `seats[].who` is `local` for every person at this screen (hot seat is several `local` seats); the one
  drawn at the bottom is the one deciding, as today. `deck` is the library deck it was picked from, if
  any, and may since have changed or gone: `deckText`, the list as it was when the game started, is what
  counts.
- **Writing.** Each answer is one `put` of its record and the header's counters, in one transaction, as the
  answer is made: no debounce, nothing left for `beforeunload`, and a write per answer that doesn't grow
  with the game. The replay text is put together only for an export or a bug report.
- **No fork, with or without locks.** Answer `i` is written only if the header says `answers === i`,
  checked in the same transaction that writes it; otherwise the write is refused and the page reloads the
  game. The tab lock (5.4) is for the player's sake; this check is what keeps a game from forking (a
  Web Lock is released asynchronously, and a computer player can answer in between).
- **Deleting** a game removes its answers and keeps the header as its tombstone (`deleted`).
- **Watch mode** keeps only its current game, not listed in "Resume" or "Continue": the next watched game
  replaces it. "Keep this game" sets `kept`; a kept watch game is listed, and opening it watches it again
  from where it was.
- **A game of another build.** A game is opened in its own build: the current one, or the previous one
  (5.6), where it plays on. A game whose build is neither is not replayed: answers are indices into lists
  of choices, so a changed engine wouldn't fail on them, it would play another game. It is listed as made
  with an earlier engine, its `summary` and decks shown, exportable, not playable. Nothing is deleted.
  (The turn hashes on the answers are checked on every replay all the same: a mismatch within one build is
  an engine bug, reported as one.)
- A room's game is the room's own Yjs document (`net/room.ts`, IndexedDB `tcg-room-<id>`); the game store
  keeps a header pointing at it so it is listed with the others.

**As built in phase 3** (2026-11-26; `lib/store/`: `db.ts`, `games.svelte.ts`, `saved.svelte.ts`):
- The header keeps `head`, the replay text before its `answers` line (seed and decks as the engine wrote
  them): a game is rebuilt from `head` and its answer records, exactly. The answers are the replay's
  tokens (`*` first for an automatic one).
- The answer list isn't only appended to: undo, redo and jumps make it shorter or different, and one click
  can add several answers (the automations run after it). So each write, after every answer, replaces what
  differs from the last write (the common start stays), guarded by the count last written (`expected`):
  `games.write(id, expected, from, records, patch)`. The guard is checked in the same transaction.
- On reopening, the state's hash after the last answer is compared with the header's (`hash`): a
  difference within one build is an engine bug, shown as one. The turn hashes on the answer records are
  written, not yet checked: they are for finding where two replays part.
- Until phase 5 keeps the previous build, a game of any other build is shown, not played.
- The session (`game.svelte.ts`) tells the store through two hooks, `onStart` (a new, watched or loaded
  game) and `onAnswer`; `openSaved` loads a saved game without telling it. Online play isn't saved here
  (its room is its own document); the header pointing at a room comes with the lobby (phase 5).

### 5.3 Settings

Per-browser preferences stay in `localStorage` (`lib/settings.svelte.ts`). The opponent moves out of the
settings into each game's seats.

### 5.4 Storage

IndexedDB through one module (`lib/store/`, on the `idb` library), the only one that knows it. Its comment
says the trap: a transaction commits by itself when the code awaits anything that isn't IndexedDB, so a
transaction never spans a fetch, an engine call or a timer.

- **Two builds share it** (5.6), so a schema change only ever adds (new stores, new indexes, new optional
  fields), never renames or removes; a build opens the database without asking for a version (an older
  build asking for its own lower one fails with `VersionError`) and touches only the stores it knows. The
  upgrade that adds a store is run by the build that needs it.
- **Other tabs** are told of every change (a `BroadcastChannel`), so two tabs show the same library. Its
  messages, like the settings in `localStorage`, carry a version, and a build ignores what it doesn't know.
- **One tab per game.** A game page takes a Web Lock (`navigator.locks.request('tcg-game-<id>',
  { ifAvailable: true }, …)`, as `net/room.ts` already does for rooms); a second tab opening the same game
  shows "open in another tab" with "Take over" (`steal: true`), and the first tab, losing the lock, stops
  and says so. A deck open in two editors works the same way.
- **Persistent storage** (`navigator.storage.persist()`, a prompt in some browsers) is asked when the
  first deck or game is saved, not on the first visit.

### 5.5 Accounts, later

The stores are interfaces (`DeckStore`, `GameStore`: list, get, put, remove, watch) with an IndexedDB
implementation. Accounts add a server one behind `/api` and sync between the two: UUIDs, `updated` and
soft deletes make the merge simple (the newest wins per deck; a game is written in one place at a time,
5.4). Nothing in the pages changes for it.

### 5.6 Builds

The server serves the current build at `/` and **one previous build** under `/b/<id>/`, nothing older.

- **A build is the engine.** Its id is the hash of `tcg_play.wasm` and `pool.bundle` together (a rules
  change in the wasm breaks replays as surely as a card change). A deploy that changes only the page (its
  code, its style) replaces the current page under the same id and moves nothing to "previous"; only a
  deploy that changes the engine makes the old current build the previous one. `Game.build`, the decks'
  `check.build` and `multiplayer.md` §3's build comparison at join are this id.
- **Built twice.** SvelteKit compiles its base path in (`kit.paths.base`), so a build made for `/` doesn't
  route under `/b/<id>/`. Each deploy builds the page twice from the same sources: for `/`, and with
  `base: '/b/<id>'`, which is kept to become the previous build at the next engine-changing deploy. The
  server mounts the two `handler.js`. Assets are content-hashed (2), so the two builds' files can't be
  mistaken for each other.
- **Rooms.** A room started on the previous build stays on it until its game ends; its next game starts on
  the current build. A peer joining learns the room's build from the room and, if it isn't the one it runs,
  reloads into that build's `/play/room#<id>` (or `/b/<id>/play/room#<id>`); if that build is gone, joining
  fails with a message that says so.
- **Local games** of the previous build are opened in it the same way and play on; a new game always starts
  on the current build. A game whose build is gone is shown, not played (5.2).
- **Shared storage.** Both builds use the same IndexedDB, `BroadcastChannel` and `localStorage`; 5.4 says
  how they stay compatible.

This replaces `multiplayer.md` §3's "the static host keeps old builds" (amended there); the rest of §3
(peers compare the build, the card database's hash and the golden game's hash at join) is unchanged.

## 6. The component kit

`src/lib/kit/`: every visual element of the app, each a component with its options documented above it.
A page may arrange kit components; it may not style its own controls. A dev-only route, `/dev/kit`,
shows every component in every state, in both themes and at phone width: that page is where a new
component is reviewed.

### 6.1 Style

Minimal. The cards' art is the color and the interest of the screen; everything around it is quiet.

- **Flat surfaces:** two or three levels (page, panel, raised), each a solid color. No gradients.
- **Lines before shadows:** a 1px line separates; a shadow marks only what floats over the page (a dialog,
  a menu, a dragged or zoomed card).
- **Color only with a meaning:** one accent for the main action; seat colors only for seats; the five
  colors of mana only for mana; red for danger and attacks. Every color is a token: no color value outside
  `kit/tokens.css`.
- **Type:** one typeface, a short scale; emphasis by weight, not by size and color at once.
- **Effects only where they tell you about the game:** the glow of what can be played, target and combat
  arrows, the blows, cards moving between zones. These are the game's feel and stay; decoration that says
  nothing goes. The board's table may be tinted by whose turn it is, flat.

These rules are reviewed on `/dev/kit` and in review, not checked by the gate.

### 6.2 Tokens and components

**Tokens** (`kit/tokens.css`): colors (surfaces, text, lines, the accent, states), seat colors for up to
eight seats, the five colors of mana, spacing, radii, type scale, shadows, layers (the board, panels,
popovers, dialogs, toasts) and motion (durations and easings, all scaled by the animation setting).

| Group | Components |
|---|---|
| Controls | Button (primary, secondary, quiet, danger; with an icon; busy), IconButton, Toggle, Checkbox, Segmented, Select, TextInput, NumberInput, Slider, SearchField, Field (a label, a hint, an error around any control) |
| Overlays | Dialog (modal: one stack for the whole app, Escape, focus kept inside; on a phone a bottom sheet, the same component), Panel (non-modal, docked beside the board, which stays live), Popover, Menu, Tooltip, Toast |
| Structure | AppHeader, Page (title, actions, content), Tabs, Drawer, List and ListRow, EmptyState, Progress (the engine loading) |
| Cards | CardImage (the image, the text when there's none, sizes, `use:zoomable`), CardGrid (a large gallery, windowed), CardRow, ManaCost, DeckTile, ColorPips, RuleChip |

Built in phase 2 (2026-11-26): the tokens, Button, IconButton, Checkbox (with its toggle form), Select,
TextInput (with its search form), NumberInput, TextArea, Field, Dialog, Panel, Toast; in phase 3: Page,
ListRow, EmptyState. The others come with the screens that need them. With the decks (2026-12-05):
**CardImage**, the only place a card is drawn (the board's `Card.svelte`, the choices, the sheets, the
previews and the deck screens all use it): the image, or the face drawn (name, type line, rules text with
symbols, sized by the card) where there's none or it fails; children laid over it; and its own large
preview (`kit/preview.ts`: the app provides `lib/zoom`'s once, in the root layout, which also mounts
`CardPreview`, so a card previews on any page; `preview={false}` where something else does). CardStack,
SegmentedControl, Menu (popover, anchored), SearchBox (a combobox whose results float under the field). With the table (§6.3,
2026-11-26): ManaSymbol, ManaCost and ManaPool (the SVGs in `static/icons/mana`; a symbol without a
file, {C} or {E}, is drawn as its letters), Icon, Avatar, ZoneButton, Splitter. The palette is neutral
grays with one blue accent (what you can do now), yellow for a choice, red for a target or an attack.

### 6.3 The table (as built, 2026-11-26)

The game screen on a wide window is `components/table/`: the whole window is the table.

- **Top bar** (`TopBar`): the turn and the phase bar on the left, the last event in the middle, Undo, Log
  and Menu on the right. Three grid columns, `minmax(max-content, 1fr) minmax(0, max-content)
  minmax(max-content, 1fr)`: the message is at the window's center while there is room, an opened phase
  pushes it right, and with no room it is cut short. No script measures anything.
- **Phase bar** (`PhaseBar`): the five phases (500.1); the current one opens to its steps, a hovered one
  too; a main phase is a solid pill; a dot marks an auto-pass stop (a step clicked toggles it).
- **Panes** (`Seat`): the opponents side by side across the top, you below, the hand and the ask bar at
  the bottom. Every border is a `Splitter`; the sizes are kept per browser (`lib/table.svelte.ts`, the
  opponents' shares per number of opponents). A pane is a size container: its cards are as tall as half
  its height allows and narrower when a row is full, so rows never wrap and nothing measures in script.
- **A player** (`PlayerHeader`): avatar, name and a second line (commander damage taken, poison, other
  counters; else the commander), mana pool, the zones as `ZoneButton`s (library, hand, graveyard, the
  player's exile, the command zone with its tax), life. An opponent's header is at the top of their
  pane, yours at the bottom of yours. Lands are the back row, the other permanents the one toward the
  middle; identical permanents pile with a count, the top three cards fanned a fifth of a card apart
  and the rest under them, so a pile of seventy tokens is four cards wide. What a pile is and how wide
  it is come from one place (`lib/pile.ts`) for drawing and for sizing the rows: when they disagreed,
  piled tokens were counted card by card and shrank the whole side to slivers.
- **Cards**: counters as a list on the art (an icon for +1/+1, −1/−1 and charge, the kind's name for
  others), loyalty as a badge in the corner, P/T, damage. What you can play is outlined in the accent;
  in the hand (fanned, overlapping only when it must) it is also raised. After the hand, as MTG Arena
  shows them (2026-11-30): up to ten cards you may play now from another zone (the top of your
  library, exile, a graveyard), see-through and dashed, each labelled with where it is and what lets
  you ("Exile · Gonti, Canny Acquisitor"; the session's `pending.from`, `lib/ghosts.ts`); played
  from there, not from the picker, which keeps the rest. A token shows Scryfall's art for
  a token with its name, type line, P/T and colors, when every such Scryfall token has one rules text
  (`cards/token-images.tsv`, `scripts/scryfall-token-images.py`); a token with no abilities, else, the
  art of a printing with no rules text (the `|vanilla` keys: a white 1/1 Soldier); otherwise its face
  is drawn, its name large where the art would be, sized by the card. An
  ability on the stack shows its source's art with an "Ability" tag.
- **The stack** (`StackPanel`): while not empty, a region of the board beside the players (a band under
  them on a narrow board; "The table's regions"), never over a card; the top large (what resolves
  first), the rest listed under it, each with its controller and targets, then the order priority goes
  round (117.3d).
- **Played** (`table/Played.svelte`, 2026-12-05): what came and went from the stack without the player
  seeing it there (nobody could respond, or they weren't asked: an opponent's Murder on their creature)
  is shown for a moment in the stack's place, as MTG Arena does: the card, who cast or activated it (or
  that it triggered), its targets as small cards (a destroyed target is gone from the board; one still
  there gets its arrow), then it fades (2.6 s, 0.8 s more for each after the first from one answer; held
  under the pointer; slower at a slower animation speed). From the engine's recent events
  (`log.rs` `recent`: `kind`, `name`, `who`, `targets`), kept as `game.played`; one still on the stack
  isn't repeated. An activated ability is named after its source (`play.rs` `apply`), never after the
  card that defines a keyword's ability ("keyword typecycling").
- **The ask bar** (`AskBar`), right of the hand: the question, its hint, then the answers, the main one on
  Space, and auto-pass to the end of the turn (or holding Space) or to your next turn; auto-pass stops
  for anything on the stack and any decision but priority. Its logic (`lib/ask.svelte.ts`) is shared
  with the phones' decision box. The hand row's floor holds a question and two rows of answers (from the
  control tokens), so the main answer is never out of sight; a longer question or list of options scrolls
  the bar as one region (the scroll policy). (Not `min-content`: measuring the content on every layout
  cost a third of the table's style recalculation; profiled 2026-11-28.)
- **Combat damage** (`lib/combat.ts`): each creature that dealt damage flies once. The path is a few
  legs (the wind-up, a charge at each thing it hit, the way home), each one plain curve (a gentle
  arc) travelled at an eased speed measured along the curve (Béziers reparametrized by arc length),
  so a charge speeds up evenly into its target and the way home slows evenly into its place. Each
  leg has one fixed angle the card turns to: lined up with the way from the leg's start to its end
  (leading with whichever end is the smaller turn, so no card turns more than a quarter turn: a
  tapped attacker stands up to attack, an upright blocker striking down stays upright), or how it
  lay on the way home; it turns fast as the leg begins and eases in, never chasing the curve. On
  top, its body on springs: it lifts (a shadow under it), stretches with speed, squashes while held
  against what it hit (a hit-stop; sparks fly, the target recoils, the table shakes) and lands with
  one soft bounce. Fights resolve before anything moves on, Arena-style: a blocker's flight is
  timed to meet its attacker (both land together, in the middle); when an exchange kills a creature,
  the loser dissolves where it struck (eased) while the winner holds there, and only then does the
  winner charge on (trample: to the player) or go home. The schedule (who strikes when, who waits)
  is computed once from the state, so the life totals still change on the impact. A card moving into place elsewhere settles with a slight overshoot (a spring as a CSS `linear()` easing); one that hit several things
  (trample past a blocker) strikes them in turn; two that fought meet in the middle. From a player it
  goes home the long way, out of the window through the edge beyond that player (the top for yours,
  the bottom for an opponent's) and back into its place from that side; from a creature, a short way
  back. A setting slows every animation down (Animation speed: half, a quarter, a tenth). `/dev/blows`
  plays combat scenarios on a mock table with the real code (two and four players: unblocked either way,
  blocker or attacker or both dying, chump blocks, a wall, trample over a blocker and not, a double
  block, deathtouch, first strike's two damage steps, alpha strikes either way) and tunes every timing
  and motion value of a blow (`tune` in `lib/combat.ts`): live, kept in the browser, applied to games on
  the dev server, and copied out as code for `TUNE_DEFAULTS`.
  Ghosts of cards (a blow, a card leaving the board) are the card itself, upright, turned by `rotate`
  when it was tapped, never its sideways bounding box.
  **In a real game the table moves on under a fight** (rows re-center when a creature dies, an attacker
  is tapped, a header changes): a flight lands where its card is now, lying as it lies now (tapped or
  not) and at its size now (`Landing`, measured from the card when the blows start, its own transitions
  finished), so the hand-over is seamless; the card makes no move of its own (the board's FLIP skips a
  creature that flies). Sizes come from layout boxes (`offsetWidth`), never from boxes on screen, which
  are wrong mid-turn. And the game waits for the blows: the computer's next answer and auto-pass wait
  until the last flight has landed (`game.holdFor`), so no new state arrives under a flight. Measured in
  live games: every flight ends within 2 px of its card, at its size and angle.
- **Declaring attackers and blockers** (`lib/declare.svelte.ts`, 2026-11-26), Arena's way: click a creature of
  yours, then what it attacks (a player's header or life, a planeswalker) or the attacker it blocks; a creature
  with one possible aim declares at once. The chosen creature is lifted and ringed, its aims ringed, a dashed
  arrow follows the pointer to the aim under it; a click elsewhere, the creature again or Escape puts it down.
  Each declaration answer carries its aim (`Option.to`: "pN", a planeswalker's or the blocked attacker's id),
  and each attacking object says whom it attacks (`attacks`, the kernel's `ObjectView::attacks`, 508.1b), so
  an attacker's arrow goes to its own defender in a game of any size. When confirming isn't offered yet (a
  creature must attack or block, 508.1d, 509.1c), the confirm button shows disabled and the hint says why.
- **Arrows**: from the source's edge (a dot) on an arc into the target's center, with a dark outline.
- The log and the settings open in a `Panel` (Log, Menu).

The data attributes the effects rely on are kept: `[data-board]` around the table (`#board` for
dragging), `[data-key]`/`[data-id]` on cards, `[data-zone]` on the zone buttons (`exile{seat}` and
`cmd{seat}` per player), `[data-life]` on life totals, `.handstrip` around the hand. The hand shows
the decider's at a shared screen (hot seat), yours otherwise.

The table is the game screen at every window size and on every device (§6.4); the phone shell
`components/mobile/` is gone (2026-11-26). Not yet: the history and watch bars (rows of the game's
grid now), the new-game dialog and the deck builder keep their old look until their phases.

**Class names.** Until `app.css` is gone (phase 6), its global classes (`.badge`, `.hint`, `.card`,
`.chip`, `.pip`, …) apply to any element with the same class, a kit component's included: a kit
component doesn't use them (ListRow's tag is `.tag`, not `.badge`, which `app.css` positions absolutely).

**Dialogs are the browser's `<dialog>`**, opened with `showModal()` when `Dialog` mounts: the page behind
is inert, focus stays inside and goes back where it was, dialogs stack in the top layer, and Escape is
the browser's `cancel` (it calls `onclose`; the owner unmounts the dialog). The backdrop closes it only
for a click that also started on it (a text selection dragged out doesn't). On a phone it is a bottom
sheet (`tall`: most of the screen; `full`: all of it) with a handle. The top layer is above any
`z-index`, so what must show over a dialog joins it as a manual popover (`kit/topLayer.ts`,
`use:topLayer`): the card zoom and the side preview, the error notice, the toasts. Raised again when
their parameter changes, the newest is on top. They take no pointer events, so the inert page behind
doesn't matter to them.

**Keyboard.** One registry of shortcuts (`kit/keys.svelte.ts`): each screen pushes a layer while it is
shown (`useKeys`); an open dialog pushes a modal one, and the keys of the layers under it wait. Keys typed
into a field aren't offered to layers unless a layer asks (a dialog's own `onkey` does, and decides).
It replaced `dialogOpen()`, `ui.choiceOpen` and the window listeners of `App.svelte` and the dialogs.
Help lists what the layers declare. (The layer list is a plain array, not state: layers are pushed from
effects, which must not come to depend on the list they change; only `blocked` is state.)

**Developers' pages** (`/dev/…`: the kit's showcase at `/dev/kit`, the blows at `/dev/blows`, window sizes at `/dev/sizes`, a made-up table at `/dev/table`) exist under `vite dev` only: a built
server answers 404 for them (`hooks.server.ts`; a page's own `load` couldn't, since without server
rendering the shell is sent before any `load` runs). Their labels are English, not messages (§11).
`/dev/kit?dialog=m` opens a dialog at once, for a link to a state or a screenshot.

**Phones.** Every kit component adapts to its container itself; the game page is one layout at every
size (§6.4), and the separate `components/mobile/` shell is gone.

**Developers' check of sizes:** `/dev/sizes` (§6.4).

### 6.4 The layout system (2026-11-26)

**Built** (2026-11-26), all of what follows: the game's grid (`components/table/Table.svelte`: the
table, a docked side panel beside all of it, the bar row, the engine area), the top bar dropping its
parts in order (the online bar a line of it), the panes' header beside or above by shape and one
wrapping line on a narrow pane, cards sized by their containers and `--card-ratio`, the hand and the
question wrapping by themselves, the opponents' row scrolling one per view with scroll markers shown
only while it scrolls (a `scroll-state` query), control heights from tokens (bigger for `pointer:
coarse`), anchored popovers for the card menu, the side preview, the rule chip and the coverage tips
(each with a CSS fallback), the motion layer (`#fx`, `lib/fx.ts`), the dialog body, panel, bars,
engine and `Page` as containers, the deck builder filling a `fill` dialog, `app.css` in a `legacy`
layer, `ui.compact` asking the pointer. The one width query left is the Dialog's. The hovered card's
zoom (`CardZoom.svelte`) keeps its placement in script: it is the game's motion (it rises out of the
card and glides between cards on springs), per principle 5. **Checked** on `/dev/sizes` with
`/dev/table` (below) for two to six seats, and with live games.

`/dev/table?seats=4&perms=6&lands=5&commander=1` renders the real table on a made-up state of up to six
seats, without the engine: the page can't start an n-player game yet (§7, item 7 of the roadmap), and
its layout is checked there.

How every screen sizes and places itself, at every window size and on every input. It replaces the
per-screen fixes: no screen gets a rule of its own for "small"; each part follows these. Written for the
current versions of Chrome, Edge, Firefox and Safari; a feature one of them lacks is used with the
fallback named next to it, never as the only way something works.

#### Principles

1. **Intrinsic first, then the container, never the device.** A thing is as big as its content needs,
   within what its container gives it. Where it must change shape, it asks its own container
   (`container-type`, container queries, `cqi`/`cqb` units), so a pane, a panel or a dialog adapts the same
   way whether the window is a phone, a split screen or a Commander table of five. The viewport is asked
   only by what is placed against the viewport (the top layer: dialogs, sheets, menus, toasts) and for
   what the device is, not how big it is: `pointer`, `hover`, `prefers-reduced-motion`,
   `prefers-contrast`, `display-mode`.
2. **One scale, fluid.** Space, type, control sizes and radii are tokens on one scale; the steps that
   should grow with the room are `clamp()`s of container units, so a bigger pane gets bigger type and
   cards without a breakpoint. No length in a component that isn't a token or derived from its container.
   Touch makes controls bigger by token (`@media (pointer: coarse)`), not by width.
3. **The card is the table's unit.** A card is a width and `aspect-ratio: 63 / 88`; everything on the table
   (piles, attachments, the stack, zone thumbnails, menus of cards) is sized in cards, and a card's width
   comes from the pane it is in.
4. **What floats is in the top layer.** Dialogs (`<dialog>`), menus and previews (the Popover API),
   toasts: placed by CSS anchor positioning with fallbacks (`position-try`), never clamped by script; no
   `z-index` contest outside the board.
5. **Motion explains change.** Layout changes animate by the platform (`@starting-style`, `transition-behavior:
   allow-discrete`, `interpolate-size: allow-keywords`, view transitions for a panel docking or a phase
   changing); the game's own motion (blows, cards between zones, FLIP) stays in script. All of it scales by
   the animation setting and stops for reduced motion.
6. **CSS in layers.** `@layer reset, tokens, kit, game, page`: an app rule never needs `!important` to beat
   a kit rule; `app.css`'s global classes (`.card`, `.badge`, …) are scoped to the game (`@scope`) until
   they become components.

#### The game screen

One grid, named areas, the window's size (`100dvh`, safe-area insets as padding):

```
"top   top"            the top bar
"board side"           the board; a docked panel (log, settings) when one is open
"hand  side"           your hand and the ask bar
"bar   bar"            history's or watching's bar, when open
```

(Amended 2026-11-28: the regions, their handles, the header, surfaces and scrolling are as in "The
table's regions" below; the bullets here that it replaces say so.)

- **The side area** is `auto`: closed, it is nothing; open, the panel docks there and the board gives it
  room (its cards shrink by their containers), so you can play with the log open. When the screen can't
  spare the width (the game's container under about two panels wide), the same panel opens as a bottom
  sheet instead: one component, two placements, chosen by a container query on the game grid.
- **The top bar** is a container. Its parts drop in order as it narrows, each by a container query on the
  bar: the last event goes first (it is in the log), then the phases collapse to the current phase and
  step, then the buttons to icons. Its height is its controls' height plus padding, never a number.
- **The board** holds the opponents' row and yours, split by handles (kept per browser, as shares). Each
  player's pane is a size container:
  - Its **shape** decides the player's header's form (replaced: "The table's regions", the strip and the
    line; it was a column beside the battlefield above `aspect-ratio > 3`, a wrapping header above it
    otherwise).
  - The **battlefield**'s two rows (lands at the back) each take half its height; a card's width is the
    smaller of what the row's height allows and the row's width over its cards; past a minimum card
    size, cards overlap instead of shrinking (as the hand does).
  - **Opponents** are a row of panes. When there isn't room for every opponent at a usable card size
    (a phone with three opponents), the row scrolls with snapping, one opponent per view
    (`scroll-snap`), with markers to jump between them (`::scroll-marker`; without it, the panes
    simply scroll).
- **The hand row** puts the hand and the ask bar side by side, split by a handle, while both have room
  for their floors, and the ask bar under the hand when not (amended: "The table's regions"). The hand's
  height is a share of the game's height (a handle, kept as a share).
- **The ask bar** is a container: its buttons share a line and wrap when they don't fit; key hints only
  with a fine pointer and hover (`@media (hover: hover) and (pointer: fine)`).
- **The stack** (replaced: below) was a panel floating at the board's edge, over the battlefield.
- **History's and watching's bars** are the grid's last row (never fixed over it); their controls share a
  line and scroll sideways when they must.

#### The table's regions (2026-11-28)

What each region of the game screen costs is what its content needs, and the player chooses the rest.
Zero overflow on `/dev/sizes` is the check that runs last, not the aim.

- **Every region is resizable.** Each boundary between two regions is a handle (`Splitter`): the
  opponents and you; one opponent and the next; the players and the stack; the board and the hand row;
  the hand and the ask bar; the table and the docked panel. A region is a grid track
  `minmax(FLOOR, SHARE fr)`. Its **floor** is what its content needs at least, written in CSS from tokens
  (a pane: its header's least and one row of cards; the stack: a card and its padding; the ask bar: its
  longest answer); the **share** is the player's, kept in this browser (`lib/table.svelte.ts`). A handle
  only moves shares: after a move, the two tracks' shares are read back from their laid-out sizes, so a
  handle dragged past a floor stops there and answers at once when dragged back. No region is limited by
  a number in script. The defaults are the layout the page starts with; a change of layout version
  starts from them again.
- **The player's header costs its content, not a band.** One component, two forms, chosen by the pane's
  shape where each costs less (a strip of 3.5rem costs its width, a line of about 2rem its height: the
  strip when the pane is more than twice as wide as tall) and only where it fits (13rem tall: the
  avatar, the life and five zones), `@container pane (aspect-ratio > 2) and (block-size >= 13rem)`:
  - the **strip**, at the pane's start edge, 3.5rem: the avatar (the seat's number or initial, a ring
    while deciding; the name, the commander and the marks in its tooltip and in the log), the life, one
    zone a line (bare: icon and count), the mana counted (each kind once with its count: two kinds a
    line), the marks (commander damage, poison) as short badges. With mana on a short pane it may
    scroll (the scroll policy);
  - the **line**, at the pane's outer edge (an opponent's top, yours the bottom, next to your hand): a
    dot while deciding, the name and its second line (cut short to 4.5rem before anything moves; no
    avatar, which would repeat the name), the life, the zones bare, the mana counted. It never scrolls:
    what doesn't fit wraps to a second line, the mana first. One line from about 20rem of pane.
  The panes' floors follow from it: a pane 5rem tall (a line and a row of small cards), an opponent
  18rem wide.
- **The primitives** (kit): `Split` (regions and handles: tracks `minmax(var(--floor-<id>), share fr)`,
  the shares read back from the laid-out sizes; a parent turns it with `--split-axis`), `Scroller`, and
  `cssValue` (a value a container query decides, such as `--split-axis` or the header's form, followed
  by script without measuring content). `ZoneButton` has a `bare` variant, `ManaPool` a `counts` one.
- **What layout must never measure** (profiled 2026-11-28, watch mode, 30s: the redesign took the
  style recalculation from 0.4s to 13.5s and frames over 50ms from 0 to 101). The cards are sized by their
  containers, so anything that makes the browser lay a container out at a trial size restyles every card
  under it. Hence: no `auto` grid track around the table's content: a Split declares both axes (its
  regions along one, `minmax(0, 1fr)` across: the implicit cross track measured every card, then
  stretched them), a region or a wrapper of one thing is a block whose content takes its whole definite
  height (never a grid to stretch a child); no floor is `min-content` (it measured the hand row each
  time); and nothing over the board uses `:has()` (the header's form is decided by the pane, `--ph-axis`
  from Seat, not by `.in:has(.ph.strip)`, which re-checked the pane on every card's class change). The
  commit gate measures it (`scripts/check.sh page`, against `scripts/page-baseline.txt`). The profile and
  how to repeat it: `docs/reports/2026-11-28-table-performance.md`.
- **The stack** is a region of the board, never over it: a column at the board's end edge beside the
  players, or on a narrow board (under 36rem) a band under them; resizable like the others (its own
  handle and share). It is always there (empty, it says so): a spell cast never moves the battlefields.
- **One surface.** Every region of the board (the panes, the stack, the headers) is `--surface-1`; the
  boundaries are the handles' lines (`--line`). No gap of another color shows between regions.
- **One scroll policy.** Every region of the game screen that scrolls (the stack, the opponents' row, the
  ask bar, the watch bar, the log, a docked panel) uses the kit's scroller: a thin scrollbar in a gutter of its
  own, never over the content, and its edge fading where more content continues (a scroll-driven
  animation of its own scroll, `scroll(self)`: a region that doesn't scroll has no active timeline and no
  fade; without the feature, the bar alone). No region hides its scrollbar. A region whose content can
  outgrow it (the header's strip on a very short pane) scrolls the same way rather than being cut off.

#### Phones (2026-11-28)

Measured on `/dev/table` (two players), what didn't change as the game went on took most of a phone:
at 360×640, the top bar 45px, an online line 25px, two headers 52px each, the stack's band 64px, the ask
bar 164px: about 460px of 640, the board's cards 13–29px wide, the hand's 32px. Held sideways (844×390)
each player's pane had 80px. The rule: what is always the same costs a line at most; what needs reading
or a decision gets the room when it's there; everything given back goes to the cards.

- **Online is a dot, not a line.** The room's state is a dot on the top bar's room button (connected,
  someone away); the bar under the top bar exists only when there is something to do (someone
  disconnected, the room out of step), on every screen (`OnlineBar.svelte`, `TopBar.svelte`).
- **A header is one line.** In the line form (§ above) the second line (the commander's name, what the
  computer is doing: in the tooltip and the ask bar) goes on a narrow pane, the marks become the strip's
  short badges, and the line doesn't wrap: the name is cut short. Only the mana, while there is some,
  may take a second line. About 2rem (`PlayerHeader.svelte`, `@container pane (inline-size < 30rem)`).
- **Your header under your hand**, on a phone held upright (`--me-header: foot`, `@container game
  (inline-size < 36rem)`, read by `Table.svelte` with `cssValue`): your pane is all battlefield, and
  your zones are with your hand: the hand, your line, then the question at the thumb's edge.
- **The stack's band is one line**: its count, the top object as a thumbnail (a long press shows it,
  §"What floats") with its name and what it targets, then the rest as thumbnails. Always there (2.25rem):
  its default share is nothing past its floor (the band's own shares, `boardY`); a handle enlarges it.
- **The ask bar is a line and its answers.** On a narrow row: the question on one line, its explanation
  only when the question isn't the usual one (priority's "nothing to play, pass" goes; a choice's says
  what to choose), the answers in one row; a key's name (`Space`) never on touch. Its default share is
  nothing past its floor (`handrowY`); the floor is the question's line and one row of answers.
- **Sideways (a short game, under 30rem tall)**: the ask bar beside the hand is the question's line and
  one row of answers too, so the hand row is about 6rem, and the board takes the rest.
- Measured after building (the same states): at 360×640, the ask bar 164 → 72px, the stack's band 64 →
  36px, the hand's cards 32 → 59px wide, your pane all battlefield (90 → 159px), an opponent's 69 → 102px
  (a header line is 34px; 52px while there is mana to show); with four players the opponents' lands
  are no longer squeezed. Sideways (844×390) the hand row 180 → 112px, the panes 80 → 105–124px. Open:
  sideways a pane still spends its header's line (the strip needs 13rem of height, a sideways pane has
  about 7).

#### What floats

- **Menus** (a card's actions, a zone's cards): popovers anchored to what opened them, placed below or
  above and flipped to stay on screen (`position-area`, `position-try-fallbacks: flip-block,
  flip-inline`); light dismiss by the platform. Fallback without anchor positioning: today's script.
- **The card zoom** follows the same anchoring to the hovered card (beside it, flipping sides), hover
  intent by the platform where it exists (`interestfor`), the current hover script otherwise. On touch:
  a tap opens the card sheet; a long press (380 ms, the finger still) shows the zoom, leaning toward the
  finger as it moves over the card, until it lifts (`lib/zoom.ts`: the tap after it is swallowed, the
  page doesn't scroll meanwhile, a hand card doesn't start a drag). Right-click never opens the engine
  panel: while it is open, it inspects the card there.
- **Dialogs** are `<dialog>` with `closedby`; centered on a wide viewport, a bottom sheet on a narrow one
  (the viewport is their container), opening and closing animated with `@starting-style`. Their content
  is a container, so a choice of cards lays its cards out by the dialog's size (`auto-fill` grids).
- **Toasts** and the banner: manual popovers, stacked by the platform. A rule's hover card in the log
  and the coverage page's tips are anchored popovers too (today: absolutely placed, and placed by script
  with numbers of their own).

#### The game's motion layer

What the animations draw over the table (ghosts of cards, a blow's flyer and sparks, floating numbers,
the targeting arrows, a dragged card) shares one layer of the game screen, a fixed box the size of the
viewport (`dvh`) with its own stacking order inside, instead of today's thirteen `z-index` values from 20
to 60 spread over the files. It sits over the game and under the top layer, so a dialog always covers
it. The engine panel and the online bar stop being fixed overlays: the engine panel is an area of the
game grid (under the hand, the board giving it room, as the side panel does), the online bar a part of
the top bar.

#### What it removes

Measured on 2026-11-26: the phone breakpoint `(max-width: 760px), (max-height: 520px)` written in 19
places (and `ui.compact` in script), two other widths (640, 720), the card's size in eight places and its
ratio written three ways, control heights of 28 to 44 px in a dozen variants, bar heights (44, 64, an
offset of 60 that was meant to match 64), `--chrome`, panel widths of 290 to 400 px in CSS and their
copies in script (306, 400), `100vh` beside `dvh`, the JS that clamps menus, previews and tips into the
window, and `bind:clientWidth` used only to size a chart (an SVG with a `viewBox` scales by itself).
`ui.compact` stays only where behaviour, not layout, differs (a tap opens the card sheet), and asks the
pointer, not the width.

#### Pages outside the game

The `Page` component: a centered column (`max-inline-size` in `ch`, padding from the safe area), lists
and galleries as `auto-fill` grids of `minmax(min(100%, …), 1fr)`, headers whose actions wrap under the
title by themselves. The setup, decks and coverage pages use only this.

#### The kit's part

Controls take their height from `--control-h` (bigger with a coarse pointer), their width from their
content; an icon-only button is square (`aspect-ratio: 1`). A group of controls wraps; a toolbar that must
stay one line scrolls (`overflow-x: auto`, snap). Every kit component is a container where its content
reflows (a panel's body, a dialog's body, a list row), so it lays out the same wherever it is placed.

#### How it is checked

`/dev/sizes` shows a page at many window sizes at once (each frame is its own viewport): every size from
a small phone upright and sideways to an ultrawide, a two-player game and, once the page can start one,
a four-player one, with "Find overflow" listing anything outside the window, cut off by a parent, or
squeezed. A layout change is looked at there, at full scale, before it is committed.

### 6.5 Choices (2026-11-27)

**A choice is made where its subject is.** One rule for every decision, so the hand and the battlefield
behave one way whatever asks:

| The decision is about | Made | How |
|---|---|---|
| Cards on the table: permanents, the stack, the command zone, your own hand (a discard, a sacrifice, a cost, the mulligan's bottom, proliferate…) | On the table | What can be chosen is ringed (`pick`), in a hand the rest dims; a click (a tap) chooses or unchooses: chosen cards are lifted and ringed in the text color (`chosen`), with their place in the order on a badge for an arrangement (401.4), a check mark otherwise. The decision box shows the question, "2 of 3 chosen", Clear and Confirm (Space). One card, in no order, is chosen by the click itself, as a target is. |
| A yes or no about cards on the table (keep this hand, exert it) | In the decision box | Its answers as buttons, the usual one the main button (Space); the cards it is about outlined (`about`). |
| Cards the table doesn't show (a library searched or looked at, a graveyard, exile, a revealed hand) | The choice dialog | As before (`ChoiceDialog`). |
| No cards: modes, the order of triggers, a number, a color, a name, counters | The choice dialog | As before. |

The engine's view decides which (`tcg-play`'s `select_json` and `about_on_table`): a choice of objects all
on the table comes as `pending.select` (how many, whether fewer may be chosen, the order's place, the
prompt) with no dialog `frame`; a yes or no about such objects as `pending.about`. The page gathers a
choice and sends it as one sequence of answers (`lib/select.svelte.ts`, which the dialog's choices of cards
use too), so it is one step to undo. Checked by `tcg-play`'s `choices_of_table_cards_are_made_on_the_table`
(the mulligan, a discard of two, Brainstorm's two cards put back in order) and in the browser.

**What chance decides is shown on the table** (`lib/fx.ts` `chance`): who chance picked to choose who goes
first (103.1: a ring jumps between the players' life totals and settles on them, then a banner), a die
roll (706: the die tumbles out of the roller's life total to the board's middle, its numbers flickering,
and lands on the result with a caption), a coin flip (705: the same, the coin landing on won or lost).
The view sends them as `chance`, the events since the page's last answer; the game waits for them as for
the blows. `/dev/chance` plays each on a mock table.

## 7. What moves as it is, and what changes

**As it is** (moved under `src/lib/play/`, restyled with tokens only): the engine bridge (`engine.ts`),
the session (`game.svelte.ts`), online play (`net/`), the computer (`ai.ts`), the animations (`animate.ts`,
`combat.ts`, `drag.ts`, `flight.ts`, `fx.ts`, `zoom.ts`), the board (`Board`, `BoardHalf`, `Permanents`,
`Card`, `HandStrip`, `Middle`, `Arrows`, `CommandZone`, `CardZoom`), `Log`, `TurnPanel`, `EnginePanel`,
`LifeChart`.

**Changes in the session** (its interface otherwise kept):
- `init()` loads the engine only; it no longer reads `sessionStorage` or the URL. The route gives it a
  game (`open(game, answers)`), and the session writes each answer to the game store as it is made, with
  the state's hash on the answer that starts a turn and the header's `summary` (5.2).
- `newGame(seed, deck0, deck1)` takes a setup with a list of seats; `aiSeat` becomes the seats' `who`;
  `top`/`bottom` become "this seat" and "the others, in turn order"; `Seat` is a number. (ROADMAP,
  online play phases A and D.)
- **The replay format** (`crates/tcg-play/src/replay.rs`, `tcg-replay 1`) has exactly two decks
  (`deck0`, `deck1`) and no card database hash (the kernel's own `Replay` has one, and refuses a replay
  made with another database). With n seats it needs a version 2 anyway: a list of seats, the card
  database's hash and the build id. The page's exports and the game store's replay text use it. Engine
  work, with online play's phase A.
- `randomDeck()` moves to the checker (4.2).

**Rebuilt on the kit:** `ChoiceDialog` (split into one component per kind of choice, each on Dialog or
Panel, 4.4), `Decision`, `Picker`, `PlayerPanel` (and the phone `PlayerBar`, as its compact form),
`Overlays` (the card menu as a kit Menu, errors as Toasts), `HistoryBar`, `WatchBar`, `OnlineBar`,
`Summary`, `Report`, `Help`, `Settings` (a page, and the same form in a game's panel), `Online` (the
lobby).

**Replaced by pages:** `NewGame` (the setup on `/play`), `DeckBuilder` (`/decks/[id]`), `CommanderPick`
(part of the editor), `Coverage` (`/coverage`, rebuilt on the kit; its data stays `coverage.json`),
`mobile/MobileShell` and `mobile/Sheet` (the compact layout and the kit's Dialog).

## 8. Inventory of today's page

Everything the page does on 2026-11-26, so nothing is lost on the way. Each row: where it goes.

| Today | Does | Goes to |
|---|---|---|
| `App.svelte` | the three-column game screen, FLIP around every state change, the game-over summary, keyboard | the game page's layout; keyboard to the registry |
| `NewGame` | two deck text areas, presets and saved decks, random, random Commander, edit, seed, who plays Player 2, online | `/play` setup (4.3) |
| `DeckBuilder` | gallery with search and filters, curve and colors, basic lands, save in this browser | `/decks/[id]` (4.2) |
| `CommanderPick` | the commander chosen from the list or the pool | the editor |
| `Online`, `OnlineBar` | the lobby (name, deck, link, QR code, who's here, start); who's connected, trouble | `/play/room#<id>` |
| `Settings` | automations, stops, flip, animations, zoom, rewinds, view, the computer's delay, game buttons | `/settings` and a game panel; the opponent to the seats |
| `Decision` | the decision box: prompt, buttons, who decides; report | rebuilt on the kit |
| `ChoiceDialog` | every effect's choice (cards, yes/no, number, color, name, mode, order, counters); put aside to look at the board | one component per kind, on Dialog or Panel (4.4) |
| `Picker` | cards the board doesn't show (library top, graveyard, exile) | rebuilt on the kit |
| `Overlays` | the card menu, side preview, banner, errors | Menu, CardZoom, Toast |
| `PlayerPanel`, `mobile/PlayerBar` | life, library, hand, graveyard, mana pool, counters, badges, the computer's intent, commander damage | one component, two forms |
| `TurnPanel` | whose turn, priority, the phase track and its stops | as it is |
| `Log` | grouped log, rule chips, rewind on click, hover lights objects | as it is |
| `EnginePanel` | the debugger: timeline, continuation stack, events, inspector | as it is |
| `HistoryBar`, `WatchBar` | replay transport; watch mode's bar | rebuilt on the kit |
| `Summary`, `LifeChart` | the game in numbers; life over time | rebuilt; the chart as it is |
| `Report` | a bug report with the replay, sent to `/api/report` or downloaded | rebuilt on Dialog; `+server.ts` (2) |
| `Help` | shortcuts and how-to | rebuilt; reads the registry |
| `Coverage` | the coverage map | `/coverage` |
| board components | see section 7 | as they are |
| `mobile/MobileShell`, `Sheet`, `CardSheet` | the phone layout, bottom sheets, a card up close with its actions | compact layout; Dialog; `CardSheet` rebuilt on Dialog |
| `lib/share.ts` | replay links in the fragment | `/play/replay` |
| `lib/decks.svelte.ts` | deck text parsing; saved decks in `localStorage` | the checker (4.2); the store (5.1), with a one-time import of `tcg-decks` |
| `sessionStorage` `tcg-replay` | the one game a reload keeps | the game store (5.2), imported once |
| `window.tcg` | the hook tests drive | kept, set when the engine starts |

## 9. Phases

The phases, each with what makes it done, are in `docs/ROADMAP.md` ("The simulator as a web app"). Each
ends with the gate green and the simulator as playable as before it.

## 10. Later, and open

- **Offline** (a later phase, after the decks and the setup): a service worker caching the page, the
  wasm files, the bundle and `cards.json` by their hashed names, so `/play` works without a connection.
  Card images too, only if their host sends CORS headers: a cached response without them (opaque) is
  counted against the storage quota at a padded size of several MB each in Chrome. Until then card images
  are the browser's HTTP cache's (URLs from the bundle, `pool.image`).
- Accounts (5.5).
- **Playing on across engine changes.** Today a game whose build is gone is shown, not played (5.2). To
  replay some of those safely, the turn hashes would have to cover a canonical projection of the game
  (zones and their objects by card and characteristics, life, counters, turn and step, priority, the
  random generator's position) instead of the whole encoded state: `Game::state_hash`
  (`tcg-kernel/src/game.rs`) encodes everything, so any change to the state's layout changes it, even
  when the game replays the same. That projection would be a contract kept stable across engine
  versions; not designed yet.

## 11. Languages

Only the infrastructure now: the page is written so that translating it later is adding message files,
not touching components. English is the only language, and the fallback for any message another
language will lack. Translating (other languages, a locale setting, material for translators, the
engine's text) is later (below).

**The library: Paraglide JS** (inlang; SvelteKit's `sv add paraglide`), set up in phase 1. Messages are
compiled into typed functions (`m.deck_count({ count })`), so a missing or misspelled key is a type error
the gate's `svelte-check` already catches, and a page bundles only the messages it uses. Its message
format, plurals included, is to be checked against its current documentation then. Its locale strategy
is set explicitly, without `url` or `cookie` (for instance `['localStorage', 'preferredLanguage',
'baseLocale']`): its defaults and `sv add paraglide` can put the locale in the URL, and here it never is.

What every screen built or rebuilt does from then on:
- **Its words are messages** in `web/messages/en.json`, named for what they say (`deck_delete_confirm`,
  not `dialog2_text`). The kit has no words of its own but its fixed ones (a dialog's Close), which are
  messages too. Screens moved as they are keep their English until they are rebuilt.
- **Whole sentences with named placeholders,** never strings joined in code; plurals as the message's
  plural forms, never `n === 1 ? … : …`; numbers and dates through `Intl` with the locale; no text inside
  images or icons.
- **Layout that tolerates longer words** (kit components wrap or truncate with a tooltip), and CSS
  logical properties (`margin-inline-start`, not `margin-left`).

**Later.** Other languages (`web/messages/<locale>.json`, made by giving the English pack to a language
model, with a note per key on where it is shown and a glossary asking for each language's official Magic
terms); the locale chosen in the settings or from the browser, never in the URL; the session's own
English (prompts, option labels, the log, errors, made in `crates/tcg-play/src/view.rs`) as message ids
with arguments. Card names, Oracle text and the rules stay English.
