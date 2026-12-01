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
- An action scheduled after `stop` fails the test: it would never happen, so it tests nothing.

- The name starts with the card's name. Each scenario tests one sentence of the text, or a ruling.
- Prefer cases where a plausible wrong card would differ: "up to", "another", "you may", whose
  creature, which zone, a target that became illegal, zero of something, the second one this turn.
- A failing scenario is judged by the rules: the card, the engine, the runner or the scenario is
  wrong. Only a scenario that is itself wrong is changed, and the reason is said; one the runner
  can't express is left out, and reported.
