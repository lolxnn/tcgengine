# Online play for friends: peers with the same engine and the same history

Status: design, 2026-11-25; nothing is built yet. The order of work is in `docs/ROADMAP.md`.

**Scope.** A group of friends playing (Commander first). Information is hidden by the UI only: every
browser has every deck, the seed and the whole history. Play against untrusted opponents is a later,
separate step, with the engine on a server (section 9).

## 1. Shape

- Every browser runs the engine (wasm) and applies the same ordered history of commands.
- **There is no host.** Every peer has the deck lists and the history, and any of them can bring
  another up to date.
- **The room leader** is the player who made the room. They arrange seats, set options and press
  Start; after that they are an ordinary player. If they leave the lobby, the next to have joined
  takes over.
- **WebRTC data channels, full mesh** (6 connections for four players), STUN first, TURN later: one
  `iceServers` list in configuration.
- **Gossip.** A peer forwards what a neighbour lacks, so two players who can't connect directly
  still play together through a third.
- **The relay** introduces the browsers of a room to each other. It holds no game data, no accounts
  and no history; a room is only a name while someone is in it.
- Four seats on the board first, up to six in the protocol, seats as data everywhere (the engine is
  n-player).

## 2. Identity and rooms

- A secret UUID and a username in local storage. The others see a public id derived from the UUID:
  publishing the UUID itself would let anyone take the seat.
- A room is a random id in the link's fragment: `/b/<build>/#room=<id>`.
- Reclaiming a seat proves the UUID to one peer. That trusts the peer. There are no signatures.

## 3. The same client

The link names the build, so everyone who opens it loads the same files; the static host keeps old
builds. At join, peers compare:

1. the build;
2. the card database's hash (the card compiler uses hash maps, so equal sources aren't enough);
3. the golden game's hash, **computed in each browser**: a browser that computes differently is
   found before the game.

Any difference blocks Start and names the player.

## 4. The history

Entry 0 is `start {build, db_hash, seed, seats, decks, options}`. Each later one is

    entry {epoch, n, author, body, prev, state_hash}

`prev` is the hash of the chain up to entry `n - 1`, and `state_hash` the engine's state hash after
the entry. The chain identifies a history: two peers with the same chain hash at `n` have the same
first `n` entries.

Bodies:

| Body | Written by |
|---|---|
| `respond {decision, option}` | the decider of the pending decision |
| `concede {seat}` | anyone |
| `rewind {to}` | anyone |

**Answers have one writer.** Only the decider can answer, so within an epoch at most one peer can
write each answer, and answers alone never conflict.

**`concede` and `rewind` can be written by anyone, at any time** (for now: section 6), so they can
race an answer or each other. They start a **new epoch**: a branch whose first entry they are, from
the writer's head (`concede`) or from entry `to` (`rewind`), with the writer's highest known epoch
plus one.

**Which branch is current:** the greatest `(epoch, author's public id)`. It is the same at every peer
whatever order messages arrive in. An entry of a losing branch isn't applied; its writer is told
("your answer was undone by Ann's rewind").

**Nothing is erased.** The history is a tree: the branches that lost, and what a rewind left, are
kept and can be returned to by another rewind.

| Received | Do |
|---|---|
| the next entry of the current branch, author allowed | apply, compare `state_hash` |
| an entry already held | ignore |
| an entry of a branch that wins over the current one | get what is missing of it, go back to the fork, replay |
| an entry of a losing branch | keep it, don't apply it |
| an entry whose predecessor is missing | ask for it |
| an answer not by the decider, or one the engine refuses | refuse it and report |
| a different answer at a position already answered, same epoch | section 7: a double writer |

**A split network.** Answers alone don't diverge: the side with the decider goes on, the other waits.
If both sides write `concede` or `rewind`, they diverge; when they meet, the winning branch becomes
current everywhere, the page says so, and the other is kept.

## 5. Reconnecting

1. Ask **everyone** for `head {epoch, author, n, chain, state_hash}`.
2. Ask **one** peer, of the winning branch and the furthest ahead, for the entries missing. The
   others give their chain hash at their own `n`.
3. Compare the chains, replay, compare `state_hash`.
4. All agree: rejoin. A peer only behind agrees, since its chain is a prefix.
5. Otherwise freeze, show who differs and from where, and offer a rewind to the last common entry.

The peer's own saved history means that usually only its tail is sent. Measured 2026-11-25, natively,
in random games: 4,000 answers of a two-seat game are about 14 KB; replaying 3,500–6,000 answers of a
four-seat game took 0.4–1.5 s; the state hash takes 0.04 ms, so it goes with every entry.

A peer answers nothing until it has synchronized.

## 6. Permissions

For now everything is allowed: any player may rewind to any entry and concede for any seat, with no
vote and no clock. Every entry passes one function, `allowed(body, author, state)`, which today
refuses only an answer by someone who isn't the decider. Restrictions (consent to rewinds, votes to
drop a player, clocks) are added there, and nowhere else.

## 7. Safety nets

| Failure | Net |
|---|---|
| **Desync** (a state hash differs) | Freeze; save the history; rebuild from it. If it still differs, show the first entry that does, and offer a rewind |
| **Double writer** (two tabs, or a reload that answers again) | A tab lock; an entry is saved before it is sent; a peer synchronizes before answering. If it still happens, peers freeze, and a rewind (a new epoch) settles it |
| **Reload, crash** | The history in IndexedDB after each entry; rejoin by replay |
| **Engine panic** | Reload the engine and replay. If the same entry panics again, rewind before it; save a report with the history |
| **Lost, repeated, reordered messages** | Entries are identified by `(epoch, author, n, chain)`; repeats are ignored, gaps are asked for |
| **A player gone** | The game waits for them; anyone may concede for them |
| **Automation** | Auto-pass and auto-pay run in the decider's browser and travel as ordinary answers. No peer runs them for another seat |

Known limits: anyone can read hidden cards with developer tools; peers see each other's IP addresses,
and the STUN server's operator sees theirs.

## 8. Where it lives

- `tcg-net` (a crate, no I/O): entries, the branch rule, synchronization, `allowed`. Compiled into the
  same wasm as the engine, so the gate tests the code the browsers run, over a simulated network.
- `tcg-play`: the n-seat session.
- `web/`: WebRTC, the relay's client, the lobby, the board.
- The relay: a small program apart from the engine.

## 9. Toward a server

The page reads the game through one interface, `GameSource` (the view, submitting a command, what
changed). A server that runs the engine and sends views is another implementation of it and replaces
the replicated history. Before that, the engine must stop identifying hidden cards: today an object's
id and key follow deck-list order and survive shuffling (measured 2026-11-25: with the deck list
known, all 140 cards of 20 opening hands were named), and the PRNG isn't cryptographic.
