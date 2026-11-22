# The Commander variant (903): design

*2026-11-20. The owner: "commander is central to the project". This is the design for building it
as a setup option of the engine, in phases, each with tests, CR notes and the gate, as M1 did.*

## 1. What it is and isn't

Commander is a **variant** (903), not a card construct. It changes how a game is set up and adds
a few rules:
- the command zone at the start of the game;
- casting from it, with commander tax;
- the choice to return a commander there;
- 40 life;
- losing to 21 combat damage from one commander.

The cards then need a small vocabulary on top ("your commander", "color identity", "eminence",
"partner"). In the corpus:

| Text | Cards |
|---|---:|
| mentions "commander" | 285 |
| partner (any variant) | 129 |
| "command zone" | 49 |
| "choose a Background" | 32 |
| lieutenant | 16 |
| "color identity" | 9 |
| eminence | 6 |

The engine stays a rules engine: decks are data a host provides. Like the other multiplayer
options (800–806), Commander is **setup data**, `Options.commander`, off by default. Every existing
game, test and recorded hash is unchanged.

## 2. Setup

- `Options.commander: Option<CommanderOptions>`:
  - `starting_life` (40, 903.7);
  - `commander_damage` (21, 903.10a; `None` for Brawl, 903.12h);
  - `check_decks` (deck construction, §4). Tests and scenarios use small decks with it off.
- `PlayerSetup.commanders: Vec<CardId>`, one or two (partner, 702.124). They are taken out of the
  deck: the deck is the other 99 (or 98).
- **903.6:** at the start of the game each commander is put face up into the command zone, before
  the library is shuffled (103.3). **903.7:** life is set to `starting_life`.
- A new `SetupError::Commander(String)` for an illegal designation or deck.

## 3. In the game

1. **Which objects are commanders.** The designation belongs to the card (903.3), so it follows the
   physical card across zones. The kernel already has that identity: `Object.instance`, constant
   across zone changes. The state keeps `commanders: Vec<(instance, owner)>`. It is encoded only
   when the option is on, so existing hashes stay.
2. **The command zone must stop being "everything works here".**
   - Today every object in the command zone has its triggered and static abilities functioning,
     because only emblems lived there (`triggers.rs` listeners, `chars.rs` projection).
   - After the change: in the command zone only emblems' abilities function (114.4), and
     abilities that say so (113.6: eminence, "if this card is in your command zone").
   - This is a change to existing behaviour, so it comes first, with a test.
3. **Casting from the command zone (903.8).**
   - A commander its owner may cast from the command zone gets a cast way with an additional cost
     of {2} for each earlier cast from there. The count is kept per commander (702.124d: partners
     count separately).
   - It uses the existing cast-way machinery (additional cost, like kicker's).
   - It follows normal timing: a creature at sorcery speed, unless it has flash.
4. **Returning to the command zone (903.9).**
   - **903.9b**, a replacement effect: a commander that would be put into its owner's hand or
     library may go to the command zone instead. The owner chooses. It may apply more than once to
     the same event, an exception to 614.5.
   - **903.9a / 704.6d**, a state-based action: a commander put into a graveyard or exile since the
     last check may be put into the command zone. The owner chooses, as part of the state-based
     action step.
   - Both choices are decisions of the owner (`YesNo`, with a new `Reason::CommandZone`).
5. **Commander damage (903.10a / 704.6c).**
   - Combat damage dealt by a commander to a player is accumulated per (commander, player). It is
     kept across zone changes, because it is per card.
   - At 21 or more the player loses, by a state-based action. Partners count separately
     (702.124d).
6. **Multiplayer defaults (903.2):** free-for-all, attacking multiple players (already the default
   `AttackOption`).

## 4. Deck construction (903.5, 702.124)

With `check_decks` on, `Game::new` validates each player:
- exactly 100 cards, commanders included (903.5a);
- singleton by English name, except basic lands and cards that say otherwise ("A deck can have any
  number of cards named …", 201.3 interchangeable names: 903.5b);
- each card's color identity within the commanders' combined identity (903.5c, 702.124c);
- basic land types' mana within it (903.5d);
- the commander: legendary and a creature, a Vehicle, or a Spacecraft with P/T, or a card that says
  it can be your commander (903.3, 903.3a);
- two commanders only with a matching partner ability (702.124f-m): partner, "partner—[text]" (the
  same text), "partner with [name]" (each other's), "choose a Background" with a Background,
  Doctor's companion with a Time Lord Doctor.

**Color identity (903.4)** is computed from a card's definition, by the kernel:
- the mana symbols in its mana cost and in its abilities' costs and mana-producing effects;
- its color indicator or defined colors;
- its back face, Adventure and halves (903.4d-e);
- hybrid symbols count both colors.

Reminder text has no IR, so it is ignored for free (903.4c).

## 5. Card vocabulary (after the variant works)

- **Predicates and expressions:**
  - `(commander)`: is a commander (903.3d);
  - `(your-commanders P)`: P's commanders in any zone (903.3e);
  - `(color-identity X)`: the identity as a set of colors (903.4a, fixed at the start of the game);
  - `(commander-cast-count …)` (903.8).
- **Abilities from the command zone:** `:zone command` on triggered and static abilities (eminence,
  113.6). The trigger gate's zone list then includes the command zone.
- **Keywords:** `partner`, `partner-with` (it also has a "when this enters, target player may
  search for [name]" trigger), `partner—[text]` (one keyword with a parameter), `choose-a-background`,
  `doctors-companion`. All but the partner-with trigger only matter for deck construction (§4).
- **Lieutenant** is an ability word: "as long as you control your commander". It composes from
  `(your-commanders you)` once that exists.
- **Commander ninjutsu (702.49d)** is ninjutsu from the command zone. It waits for ninjutsu.

## 6. Phases

| Phase | Content | Tests |
|---|---|---|
| C0 | the command zone only lets emblems' (and "functions from here") abilities work | a creature card put there has no static or triggered abilities working |
| C1 | `Options.commander`, commanders to the command zone, 40 life, casting with tax, 903.9a/b choices, commander damage | a two-player and a four-player game; tax counts per commander; partners count separately; 21 damage over two combats |
| C2 | color identity, deck construction checks, partner variants | legal and illegal decks; hybrid, back face, adventure identities |
| C3 | the card vocabulary; convert the commander cards in the corpus | per construct, as M1 |
| C4 | random-game coverage: a Commander random setup (4 players, 100-card singleton decks from the pool), added to the gate's random games | the gate |

**Not in scope:** Brawl's 60-card and mulligan differences (903.12, a later option) and Commander
Draft (903.13, a host concern). Their rules hooks are the same options.

## 7. Decisions for the owner

1. **Deck checks in the engine** (`check_decks`), or only in hosts? Recommended: in the engine, so
   any host gets legal games. It is behind the flag so scenarios stay small.
2. **The 903.9 choices as decisions** of the owner every time, or a standing preference ("always
   to the command zone")? Recommended: decisions, which is exact. A host can answer them
   automatically.
3. **C4: Commander random games in the gate.** They would be the strongest check of the variant,
   but they add to the gate's time. Recommended: a few (for example 10) four-player games.

## 8. Status (2026-11-20, updated 2026-11-22)

Built, each with tests, CR notes and the gate (commits e275feb to 0136aa0):
- **C0:** the command zone lets only emblems' abilities, and those marked `:zone command`, function.
- **C1:** the variant's rules (903.6–903.10), with the owner choosing each 903.9 return.
- **C2:** color identity (903.4) and the deck checks (903.5) in the engine, behind `check_decks`.
- **C4:** 10 random Commander games, two and four players, in the gate.
- **C3, vocabulary:**
  - `(commander)`, `(commanders-of P)`, `(commander-casts P)`, `(one-of-identity P)`;
  - eminence through `:zone command`;
  - partner, partner—[text], partner with [name], choose a Background, Doctor's companion;
  - seven cards: Command Tower, Arcane Signet, Commander's Insignia, Angelic Field Marshal,
    Bastion Protector, Arahbo, Roar of the World. Also two test-only partner cards.

**C3, the census:** done after this was written (census slices c1–c6, commits c85dcd9 to 7142851;
reviews in `cards/census/review-c*.md`). Commander ninjutsu is covered by ninjutsu, which is built.

Still open (2026-11-22; tracked in `cards/gaps.tsv` and `docs/ROADMAP.md`):
- `prose/commander-designation`, `prose/commander-color-identity`,
  `prose/commander-tax-alternative-payment`;
- **Brawl and Commander Draft** as options.

Recorded bounds:
- **Random decks:** Commander random games use random 99-card decks without deck checks (the pool
  can't build singleton decks of every identity yet), and rarely kill a commander.
- **Identity:** a choice among fewer than five colors counts its colors.
- **Names:** a split card's name is one string for name comparisons (709.4a).
