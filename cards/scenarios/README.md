# Card scenarios

Small scripted games with exact expected results, one file per batch of cards. They are a
check of the card files from outside: the author sees the Oracle text (`cards/raw`), the rulings
(`cards/rulings`) and the rules (`cargo cr`), and **not** the `.card` files. Each expectation is derived
before the scenario is run. The gate runs every file (`scenarios::card_scenarios_pass`); while writing:

    ./target/release/tcg xmage --file cards/scenarios/FILE.sx --show      [--only NAME]

(`TCG_XMAGE_TRACE=1` prints every decision and its answer, `TCG_XMAGE_LOG=1` the event log.)

The format is that of the translated XMage tests (`target/xmage/tests.sx`, for examples;
`crates/tcg-harness/src/xmage.rs`, `fn run` and `fn parse_assert`, for what is read):

    ; Skullclamp: Whenever equipped creature dies, draw two cards.
    (test "Skullclamp: draws when the equipped creature dies"
      (player A (hand …) (battlefield …) (graveyard …) (library …))   ; library: the last is on top
      (player B …)
      (action 1 precombat-main A activate "Equip" ("Memnite"))         ; also cast, land, attack, block, wait
      (choice A yes)                                                     ; answers, in the order asked
      (target A "Memnite")                                               ; targets of triggered abilities
      (assert hand A - 2)          ; "-": any card; also life, permanents, graveyard, exile, pt, counters, …
      (stop 1 end))

- Players are `A` to `H`, in turn order (A starts): a test has as many as the last one it names, at
  least two; one named without a `(player …)` form starts with nothing (`(player C)` gives it the
  default library). `attack "Card"` attacks the next player in turn order; `attack "Card" C` a
  player, `attack "Card" (planeswalker "Name")` a planeswalker. `cant-attack "Card"` (at
  declare-attackers) fails if that creature is offered as an attacker.
  `cant-attack "Card" C` (or `(planeswalker "Name")`) fails only if it is offered against that
  defender (508.1c).
- An action scheduled after `stop` fails the test: it would never happen, so it tests nothing.
- **Commander** (903): `(player A (commander "Name") …)` puts the card (two: partners) in A's command
  zone and makes the game a Commander game: 40 life, casting from the command zone with tax,
  commander damage (decks aren't checked). `cast "Name"` casts it from there.
- Other actions: `turn-face-up "Card"` turns the face-down permanent that is that card face up
  (116.2b; XMage's `activate "{2}{W}{W}: Turn this face-down permanent face up."` works too);
  `cast "Card using Morph"` (or `using Disguise`) casts it face down; `check "Cast Card" no` fails
  if the card could be cast then (`yes`: if it couldn't); `activate "{1}, {T}, Sacrifice"` picks the
  ability with that cost (or start of it) among several.

Answers (`choice`) are queued per player and spent in the order asked; `tcg xmage --show` prints a
failing scenario's decisions (`asked: turn step player label -> answer`) and every answer never used.

    (choice A "Grizzly Bears")           ; an object, a card name, a color, a creature type, an option
    (choice A "Memnite" "Ornithopter")   ; several answers, in order
    (choice A done)                      ; stop an "up to" choice
    (choice A 3)                         ; a number: X, an amount, a mode (1-based), an index
    (choice A (player C))                ; a player chosen (not targeted), or attacked by a creature
    (choice A (planeswalker "Name"))     ;   put onto the battlefield attacking (508.4)
    (choice A yes)                       ; a "may"; unscripted, the answer is yes

- **State every pick.** An optional choice of objects nobody scripted stops (`Done`): a search finds
  nothing, a "you may cast" casts nothing, an "up to one" target is left unchosen (script it with
  the cast's targets or `(target A "Name")`). Cards put on top of a library in any order (401.4) keep
  their order unless scripted. (The translated XMage tests keep XMage's defaults: the first object,
  and a target picked for them.)
- A scripted name that isn't offered is not spent: to show that a card can't be chosen, script only
  that name and assert that nothing was found (the "… isn't offered" scenarios).

Assertions on who was asked, the result and the library (`label`: the decision's purpose or reason in
kebab case, `sacrifice`, `discard`, `put-into-battlefield`, `reveal`, `order-top`, `player`, `attacking`,
`may`, `choose`, …; a question is a run of decisions with the same player and label, so a sacrifice of
two is one):

    (assert asked B sacrifice)            ; B was asked at least once; (assert asked B sacrifice 2): twice
    (assert asked-order sacrifice A B C)  ; who was asked, in order (101.4: APNAP)
    (assert player-counters B poison 3)   ; counters on a player (122.1f; energy 107.14)
    (assert won A) (assert lost B) (assert draw)   ; 104.2a, 104.3, 104.4a; 800.4a
    (assert library A "Forest" 2)         ; how many of a card in the library
    (assert library-at A 1 "Swamp")       ; the card at a position: 1 the top, -1 the bottom
    (assert monarch B) (assert monarch none)   ; who is the monarch (726)
    (assert day-night night)              ; day, night or neither (732.1)
    (assert command A "Name" 1)           ; cards A owns in the command zone ("-": any)
    (assert commander-damage B "Name" 21) ; combat damage that commander dealt B this game (903.10a)

All of them also work inside `(check …)`. `runner-forms.sx` and `runner-2-forms.sx` have one case
of each.

- The name starts with the card's name. Each scenario tests one sentence of the text, or a ruling.
- Prefer cases where a plausible wrong card would differ: "up to", "another", "you may", whose
  creature, which zone, a target that became illegal, zero of something, the second one this turn.
- A failing scenario is judged by the rules: the card, the engine, the runner or the scenario is
  wrong. Only a scenario that is itself wrong is changed, and the reason is said; one the runner
  can't express is left out, and reported.
