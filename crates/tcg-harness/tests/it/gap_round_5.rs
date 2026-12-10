//! Gap round 5 (phase 2): umbra armor, squad, devour, miracle and what is done as a card is drawn,
//! hexproof from a quality, mana that doesn't empty (firebending), rad counters.

use tcg_harness::{Driver, P0, P1, Spec, scenario_with_n};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(&format!("{COMMON}\n{src}"), &prelude).unwrap()
}

/// Why this source is refused.
fn refused(src: &str) -> String {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let errors = tcg_lang::compile_source(src, &prelude).expect_err("refused");
    errors.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join("\n")
}

const COMMON: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Goblin" (cost {0}) (types creature) (subtypes goblin) (pt 1 1))
(card "Test Rock" (cost {0}) (types artifact) (activated (cost (tap)) (add-mana you {C})))
"#;

fn three(src: &str, p0: Spec, p1: Spec, p2: Spec) -> Driver {
    scenario_with_n(cards(src), vec![p0, p1, p2], Options::default())
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn view(d: &Driver) -> View {
    d.game.view(Audience::Omniscient)
}

fn name_of(d: &Driver, o: &ObjectView) -> String {
    o.card.and_then(|c| d.game.db().get(c)).map(|c| c.name.clone()).unwrap_or_default()
}

/// The permanents named `name` that `p` controls.
fn controls(d: &Driver, p: PlayerId, name: &str) -> Vec<ObjectView> {
    view(d).battlefield.iter().filter(|o| o.controller == p && name_of(d, o) == name).cloned().collect()
}

fn hand(d: &Driver, p: PlayerId) -> usize {
    view(d).players[p.0 as usize].hand.len()
}

fn life(d: &Driver, p: PlayerId) -> i64 {
    view(d).players[p.0 as usize].life
}

fn at_priority(g: &Game) -> bool {
    g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

fn settled(g: &Game) -> bool {
    g.stack_len() == 0 && at_priority(g)
}

/// Answer: the preferred responses when legal, else pass, yes, done, the least, a payment, or the first.
fn step(d: &mut Driver, prefer: &[Response]) {
    let l = legal(d);
    if let Some(r) = prefer.iter().find(|r| l.contains(r)) {
        return d.answer(r.clone());
    }
    let r = match d.pending() {
        DecisionKind::Priority => Response::Pass,
        DecisionKind::Declare(_) if l.contains(&Response::Done) => Response::Done,
        DecisionKind::ChooseObject { can_stop: true, .. } => Response::Done,
        DecisionKind::YesNo { .. } => Response::Bool(true),
        DecisionKind::ChooseNumber { min, .. } => Response::Number(min),
        DecisionKind::ManaAbilities => {
            let owed = d.game.paying().map_or(0, |(g, c)| g + c.iter().sum::<u32>());
            let pool: u32 = d.game.pool(d.decider()).iter().sum();
            let m = l.iter().find(|r| matches!(r, Response::ActivateMana { .. })).cloned();
            m.filter(|_| pool < owed).unwrap_or(Response::Done)
        }
        DecisionKind::Pay { .. } => l
            .iter()
            .find(|r| matches!(r, Response::PayPart(_)))
            .or_else(|| l.iter().find(|r| matches!(r, Response::Spend(_))))
            .cloned()
            .unwrap_or(Response::Cancel),
        _ => l[0].clone(),
    };
    d.answer(r);
}

fn run(d: &mut Driver, prefer: &[Response], mut stop: impl FnMut(&Game) -> bool) {
    for _ in 0..5_000 {
        if d.game.pending().is_none() || stop(&d.game) {
            return;
        }
        step(d, prefer);
    }
    panic!("run never stopped at {:?}", d.game.pending());
}

/// Begin to cast a card of P0's hand.
fn begin(d: &mut Driver, name: &str) {
    let v = view(d);
    let o = v.players[0].hand.iter().find(|o| name_of(d, o) == name).expect("in hand").id;
    assert!(legal(d).contains(&Response::Cast(o)), "{name} can't be cast");
    d.answer(Response::Cast(o));
}

/// Cast a card of P0's hand and let the stack resolve.
fn cast(d: &mut Driver, name: &str, prefer: &[Response]) {
    begin(d, name);
    run(d, prefer, settled);
}

fn tgt(o: ObjectId) -> Response {
    Response::Target(TargetChoice::Object(o))
}

fn graveyard(d: &Driver, p: PlayerId) -> Vec<String> {
    view(d).players[p.0 as usize].graveyard.iter().map(|o| name_of(d, o)).collect()
}

// ---------------------------------------------------------------------------------------------
// Umbra armor (702.89)

const UMBRA: &str = r#"
(card "Test Umbra" (cost {0}) (types enchantment) (subtypes aura) (enchant creature)
  (static (affect (enchanted) (modify-pt 1 1)))
  (keyword umbra-armor))
(card "Test Blast" (cost {0}) (types instant) (spell (target t (permanents creature)) (damage this 3 t)))
(card "Test Murder" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t :no-regenerate)))
(card "Test Wrath" (cost {0}) (types sorcery) (spell (destroy (permanents creature))))
(card "Test Edict" (cost {0}) (types instant) (spell (target t (permanents creature)) (sacrifice t)))
"#;

/// A Bear with one Umbra on it, and `spell` in hand.
fn umbra(spell: &str, umbras: usize) -> (Driver, ObjectId) {
    let mut hand = vec!["Test Umbra"; umbras];
    hand.push(spell);
    let mut d = three(
        UMBRA,
        Spec { battlefield: vec!["Test Bear"], hand, ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    let bear = controls(&d, P0, "Test Bear")[0].id;
    for _ in 0..umbras {
        cast(&mut d, "Test Umbra", &[tgt(bear)]);
    }
    assert_eq!(controls(&d, P0, "Test Umbra").len(), umbras);
    (d, bear)
}

/// Lethal damage would destroy it: instead all damage marked on it is removed and the Aura is destroyed. The
/// creature is the same object, untapped.
/// CR: 702.89a, 704.5g
#[test]
fn umbra_armor_saves_from_lethal_damage() {
    let (mut d, bear) = umbra("Test Blast", 1);
    cast(&mut d, "Test Blast", &[tgt(bear)]);
    let b = &controls(&d, P0, "Test Bear")[0];
    assert_eq!((b.id, b.damage, b.tapped), (bear, 0, false));
    assert!(graveyard(&d, P0).contains(&"Test Umbra".to_string()));
}

/// It isn't regeneration: a destruction that can't be regenerated is replaced too, and one among others.
/// CR: 702.89a, 701.19c
#[test]
fn umbra_armor_replaces_every_destruction() {
    for spell in ["Test Murder", "Test Wrath"] {
        let (mut d, bear) = umbra(spell, 1);
        cast(&mut d, spell, &[tgt(bear)]);
        assert_eq!(controls(&d, P0, "Test Bear").iter().map(|o| o.id).collect::<Vec<_>>(), [bear], "{spell}");
        assert!(controls(&d, P0, "Test Umbra").is_empty(), "{spell}");
    }
}

/// With two, one is used up: the first replacement leaves no destruction for the other.
/// CR: 616.1f, 702.89a
#[test]
fn one_of_two_umbras_is_destroyed() {
    let (mut d, bear) = umbra("Test Murder", 2);
    cast(&mut d, "Test Murder", &[tgt(bear)]);
    assert_eq!(controls(&d, P0, "Test Bear").len(), 1);
    assert_eq!(controls(&d, P0, "Test Umbra").len(), 1);
}

/// A sacrifice isn't a destruction.
/// CR: 701.21a
#[test]
fn umbra_armor_doesnt_stop_a_sacrifice() {
    let (mut d, bear) = umbra("Test Edict", 1);
    cast(&mut d, "Test Edict", &[tgt(bear)]);
    assert!(controls(&d, P0, "Test Bear").is_empty());
}

// ---------------------------------------------------------------------------------------------
// Squad (702.157)

const SQUAD: &str = r#"
(card "Test Trooper" (cost {1}) (types creature) (pt 1 1) (keyword squad (cost {1})))
(card "Test Rat" (cost {0}) (types creature) (pt 1 1)
  (keyword squad (cost (exile-from _ (cards-in you graveyard) :count 2))))
"#;

/// The most times the squad cost is offered, as the card is cast.
fn squad_offer(d: &mut Driver) -> u32 {
    run(d, &[], |g| {
        g.pending()
            .is_some_and(|p| matches!(&p.kind, DecisionKind::ChooseNumber { reason: Reason::OptionalCost(_), .. }))
    });
    let DecisionKind::ChooseNumber { max, .. } = d.pending() else { panic!("no squad cost offered") };
    max
}

/// Paid twice, two token copies; the tokens weren't cast, so they make none.
/// CR: 702.157a
#[test]
fn squad_makes_a_copy_for_each_time_it_was_paid() {
    let mut d = three(
        SQUAD,
        Spec { battlefield: vec!["Test Rock"; 4], hand: vec!["Test Trooper"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    begin(&mut d, "Test Trooper");
    squad_offer(&mut d);
    d.answer(Response::Number(2));
    run(&mut d, &[], settled);
    let troopers = controls(&d, P0, "Test Trooper");
    assert_eq!((troopers.len(), troopers.iter().filter(|o| o.token).count()), (3, 2));
    assert_eq!(controls(&d, P0, "Test Rock").iter().filter(|o| o.tapped).count(), 3, "{{1}} and twice {{1}}");
}

/// Not paid: nothing.
/// CR: 702.157a
#[test]
fn squad_unpaid_makes_nothing() {
    let mut d = three(
        SQUAD,
        Spec { battlefield: vec!["Test Rock"; 4], hand: vec!["Test Trooper"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    cast(&mut d, "Test Trooper", &[]);
    assert_eq!(controls(&d, P0, "Test Trooper").len(), 1);
}

/// A squad cost of cards: five of them pay it twice at most, each time with other cards.
/// CR: 702.157a, 118.3
#[test]
fn squad_paid_with_cards_is_offered_as_often_as_they_last() {
    let mut d = three(
        SQUAD,
        Spec { graveyard: vec!["Test Bear"; 5], hand: vec!["Test Rat"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    begin(&mut d, "Test Rat");
    assert_eq!(squad_offer(&mut d), 2);
    d.answer(Response::Number(2));
    run(&mut d, &[], settled);
    assert_eq!(controls(&d, P0, "Test Rat").len(), 3);
    assert_eq!(graveyard(&d, P0).len(), 1, "four exiled");
}

// ---------------------------------------------------------------------------------------------
// Devour (702.82)

const DEVOUR: &str = r#"
(card "Test Devourer" (cost {0}) (types creature) (pt 1 1) (keyword devour creature 2)
  (triggered (enters _ (is this)) (gain-life you (* 10 (count (devoured this)))))
  (triggered (enters _ (is this))
    (gain-life you (sum-over o (devoured this) (count (when (was o (subtype goblin)) you))))))
"#;

/// Two creatures sacrificed as it enters: four counters as it enters, and it knows what it devoured as they
/// last existed.
/// CR: 702.82a, 702.82b, 614.12a
#[test]
fn devour_counts_and_remembers_what_was_sacrificed() {
    let mut d = three(
        DEVOUR,
        Spec {
            battlefield: vec!["Test Bear", "Test Bear", "Test Goblin"],
            hand: vec!["Test Devourer"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
        Spec::default(),
    );
    let eaten = [controls(&d, P0, "Test Bear")[0].id, controls(&d, P0, "Test Goblin")[0].id];
    let before = life(&d, P0);
    cast(&mut d, "Test Devourer", &eaten.map(Response::Object));
    let devourer = &controls(&d, P0, "Test Devourer")[0];
    assert_eq!(devourer.counters, [("+1/+1".to_string(), 4)]);
    assert_eq!(controls(&d, P0, "Test Bear").len(), 1);
    assert_eq!(life(&d, P0) - before, 21, "two devoured, one of them a Goblin");
}

/// "Any number" may be none.
/// CR: 702.82a, 107.1c
#[test]
fn devour_nothing() {
    let mut d = three(
        DEVOUR,
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Devourer"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    let before = life(&d, P0);
    cast(&mut d, "Test Devourer", &[]);
    assert!(controls(&d, P0, "Test Devourer")[0].counters.is_empty());
    assert_eq!((controls(&d, P0, "Test Bear").len(), life(&d, P0)), (1, before));
}

// ---------------------------------------------------------------------------------------------
// Miracle (702.94), and what is done as a card is drawn (603.11)

const MIRACLE: &str = r#"
(card "Test Miracle" (cost {9}) (types sorcery) (spell (gain-life you 5)) (keyword miracle (cost {0})))
(card "Test Plainsong" (cost {9}) (types sorcery) (spell (gain-life you 5)))
(card "Test Giver" (cost {0}) (types enchantment)
  (static (affect (cards-in you hand (not land)) (add-ability (keyword miracle (cost {0}))))))
(card "Test Seer" (cost {0}) (types enchantment)
  (triggered (draws you :card (c any)) :nth 1 :as-it-happens
    (reveal c)
    (if (holds c creature) (reflexive (gain-life you 3)))))
(card "Test Gift" (cost {0}) (types instant) (spell (target p (players)) (draw p 3)))
"#;

/// 103.5: the cards P1 holds before any draw.
const OPENING: usize = 7;

/// P0 has P1 draw three cards, their first this turn. The cards P1 had drawn at each question they were
/// asked, every answer being `yes`.
fn gift(p1: Spec, yes: bool) -> (Driver, Vec<usize>) {
    let mut d = three(MIRACLE, Spec { hand: vec!["Test Gift"], ..Spec::default() }, p1, Spec::default());
    begin(&mut d, "Test Gift");
    let mut asked = Vec::new();
    for _ in 0..500 {
        if settled(&d.game) {
            return (d, asked);
        }
        if matches!(d.pending(), DecisionKind::YesNo { .. }) {
            assert_eq!(d.decider(), P1);
            asked.push(hand(&d, P1) - OPENING);
            d.answer(Response::Bool(yes));
        } else {
            step(&mut d, &[Response::Target(TargetChoice::Player(P1))]);
        }
    }
    panic!("the spell never resolved");
}

/// The first card drawn may be revealed before the second is drawn, then cast for its miracle cost; the other
/// two aren't the first.
/// CR: 702.94a, 121.2, 603.11
#[test]
fn miracle_is_offered_for_the_first_card_before_the_next_is_drawn() {
    let (d, asked) = gift(Spec { library: Some(vec!["Test Miracle"; 20]), ..Spec::default() }, true);
    assert_eq!(asked, [1, 3], "revealed with one card drawn; cast once the spell has resolved");
    assert_eq!((hand(&d, P1) - OPENING, life(&d, P1)), (2, 25));
}

/// "You may": kept hidden, nothing triggers.
/// CR: 702.94a
#[test]
fn miracle_declined() {
    let (d, asked) = gift(Spec { library: Some(vec!["Test Miracle"; 20]), ..Spec::default() }, false);
    assert_eq!((asked.len(), hand(&d, P1) - OPENING, life(&d, P1)), (1, 3, 20));
}

/// Miracle given to the cards in a hand by a permanent works on the card as it is drawn.
/// CR: 702.94a, 611.3a
#[test]
fn miracle_given_to_cards_in_hand() {
    let giver = |library| Spec { battlefield: vec!["Test Giver"], library: Some(vec![library; 20]), ..Spec::default() };
    let (d, asked) = gift(giver("Test Plainsong"), true);
    assert_eq!((asked.as_slice(), life(&d, P1)), ([1, 3].as_slice(), 25));
    // (A land isn't given it.)
    let (d, asked) = gift(giver("Plains"), true);
    assert_eq!((asked.len(), hand(&d, P1) - OPENING), (0, 3));
}

/// "Reveal the first card you draw each turn. Whenever you reveal a creature card this way, …": once, for the
/// first card only.
/// CR: 603.11, 603.12
#[test]
fn the_first_card_drawn_is_revealed() {
    let seer = |library| Spec { battlefield: vec!["Test Seer"], library: Some(vec![library; 20]), ..Spec::default() };
    let (d, _) = gift(seer("Test Bear"), true);
    assert_eq!(life(&d, P1), 23);
    let (d, _) = gift(seer("Plains"), true);
    assert_eq!(life(&d, P1), 20);
}

// ---------------------------------------------------------------------------------------------
// Hexproof from [quality] (702.11)

const HEXPROOF: &str = r#"
(card "Test Knight" (cost {0}) (types creature) (colors white) (pt 2 9) (keyword hexproof-from (color black)))
(card "Test Black" (cost {0}) (types instant) (colors black) (spell (target t (permanents creature)) (damage this 1 t)))
(card "Test White" (cost {0}) (types instant) (colors white) (spell (target t (permanents creature)) (damage this 1 t)))
(card "Test Witch" (cost {0}) (types creature) (colors black) (pt 1 1)
  (activated (cost) (target t (permanents creature)) (damage this 1 t)))
(card "Test Strip" (cost {0}) (types sorcery) (colors white)
  (spell (effect :end-of-turn (affect (permanents (has hexproof)) (lose-ability hexproof)))))
(card "Test Choice" (cost {0}) (types enchantment)
  (static (replace (enters _ (is this)) (as-enters (choose-color c :by you) (remember c))))
  (static (affect (permanents (and creature (controlled-by you))) (add-ability (keyword hexproof-from (color-is (chosen)))))))
(card "Test Mirror" (cost {0}) (types enchantment)
  (static (affect (permanents creature) (add-ability (keyword hexproof-from (shares-color-with it))))))
(card "Test Veil" (cost {0}) (types enchantment)
  (static (affect you (hexproof (color black)))))
(card "Test Drain" (cost {0}) (types instant) (colors black) (spell (target p (players)) (lose-life p 1)))
"#;

/// The permanents among `ids` that `spell`, cast by P0, may target.
fn targets(d: &mut Driver, spell: &str) -> Vec<TargetChoice> {
    let v = view(d);
    let card = v.players[0].hand.iter().find(|o| name_of(d, o) == spell).expect("in hand").id;
    if !legal(d).contains(&Response::Cast(card)) {
        return Vec::new();
    }
    d.answer(Response::Cast(card));
    let out: Vec<TargetChoice> =
        legal(d).into_iter().filter_map(|r| if let Response::Target(t) = r { Some(t) } else { None }).collect();
    let pick = out[0];
    run(d, &[Response::Target(pick)], settled);
    out
}

/// Black spells and abilities of black sources an opponent controls can't target it; others can, and so can
/// its controller's.
/// CR: 702.11d
#[test]
fn hexproof_from_black() {
    let mut d = three(
        HEXPROOF,
        Spec {
            battlefield: vec!["Test Knight", "Test Witch"],
            hand: vec!["Test Black", "Test White"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Test Knight"], ..Spec::default() },
        Spec::default(),
    );
    let (mine, theirs) = (controls(&d, P0, "Test Knight")[0].id, controls(&d, P1, "Test Knight")[0].id);
    let black = targets(&mut d, "Test Black");
    assert!(black.contains(&TargetChoice::Object(mine)) && !black.contains(&TargetChoice::Object(theirs)));
    assert!(targets(&mut d, "Test White").contains(&TargetChoice::Object(theirs)));
    let witch = controls(&d, P0, "Test Witch")[0].id;
    let r = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == witch));
    d.answer(r.expect("the Witch's ability"));
    let l = legal(&d);
    assert!(l.contains(&tgt(mine)) && !l.contains(&tgt(theirs)));
}

/// "Hexproof from [quality]" is a hexproof ability: what has hexproof has it, what loses hexproof loses it.
/// CR: 702.11e
#[test]
fn losing_hexproof_loses_hexproof_from() {
    let mut d = three(
        HEXPROOF,
        Spec { hand: vec!["Test Strip", "Test Black"], ..Spec::default() },
        Spec { battlefield: vec!["Test Knight"], ..Spec::default() },
        Spec::default(),
    );
    let knight = controls(&d, P1, "Test Knight")[0].id;
    assert!(targets_none(&d, "Test Black"));
    cast(&mut d, "Test Strip", &[]);
    assert_eq!(targets(&mut d, "Test Black"), [TargetChoice::Object(knight)]);
}

/// Whether P0 can't begin to cast it: no legal target.
fn targets_none(d: &Driver, spell: &str) -> bool {
    let v = view(d);
    let card = v.players[0].hand.iter().find(|o| name_of(d, o) == spell).expect("in hand").id;
    !legal(d).contains(&Response::Cast(card))
}

/// "Hexproof from the chosen color": the color is the granting permanent's choice, not read on the creature.
/// CR: 702.11d, 607.2d
#[test]
fn hexproof_from_the_chosen_color() {
    let mut d = three(
        HEXPROOF,
        Spec { hand: vec!["Test Choice"], battlefield: vec!["Test Bear"], ..Spec::default() },
        Spec { hand: vec!["Test White", "Test Black"], ..Spec::default() },
        Spec::default(),
    );
    cast(&mut d, "Test Choice", &[]); // (The first color: white.)
    d.answer(Response::Pass);
    assert_eq!(d.decider(), P1);
    let castable = |name: &str| {
        let card = view(&d).players[1].hand.iter().find(|o| name_of(&d, o) == name).expect("in hand").id;
        legal(&d).contains(&Response::Cast(card))
    };
    assert_eq!((castable("Test White"), castable("Test Black")), (false, true));
}

/// "Hexproof from each of its colors": each creature's own.
/// CR: 702.11d, 702.11g
#[test]
fn hexproof_from_each_of_its_colors() {
    let mut d = three(
        HEXPROOF,
        Spec { hand: vec!["Test White", "Test Black"], battlefield: vec!["Test Mirror"], ..Spec::default() },
        Spec { battlefield: vec!["Test Witch", "Test Knight"], ..Spec::default() },
        Spec::default(),
    );
    let (witch, knight) = (controls(&d, P1, "Test Witch")[0].id, controls(&d, P1, "Test Knight")[0].id);
    // The Knight is white and, of its own, hexproof from black.
    assert!(targets(&mut d, "Test White") == [TargetChoice::Object(witch)]);
    assert!(targets_none(&d, "Test Black"));
    assert!(controls(&d, P1, "Test Knight")[0].id == knight);
}

/// A player with hexproof from black: their opponents' black spells can't target them.
/// CR: 702.11c, 702.11d
#[test]
fn a_player_with_hexproof_from() {
    let mut d = three(
        HEXPROOF,
        Spec { hand: vec!["Test Drain"], battlefield: vec!["Test Veil"], ..Spec::default() },
        Spec { battlefield: vec!["Test Veil"], ..Spec::default() },
        Spec::default(),
    );
    assert_eq!(targets(&mut d, "Test Drain"), [TargetChoice::Player(P0), TargetChoice::Player(PlayerId(2))]);
}

/// The keyword's predicate is read among the keyword's own bindings, so it can't name another object.
/// CR: 702.11d
#[test]
fn a_keywords_predicate_names_nothing_else() {
    let e = refused(
        r#"(card "Test Card" (cost {0}) (types enchantment)
          (static (affect (permanents creature) (add-ability (keyword hexproof-from (shares-color-with this))))))"#,
    );
    assert!(e.contains("read as the keyword's own"), "{e}");
}

// ---------------------------------------------------------------------------------------------
// Mana that doesn't empty (exceptions to 106.4), firebending (702.189)

const MANA: &str = r#"
(card "Test Surge" (cost {0}) (types sorcery)
  (spell (add-mana you {R}) (add-mana you {R}{R} :until end-of-turn)))
(card "Test Bender" (cost {0}) (types creature) (pt 1 1) (keyword haste) (keyword firebending 2))
(card "Test Locus" (cost {0}) (types enchantment) (static (affect you (keep-mana green))))
(card "Test Well" (cost {0}) (types enchantment) (static (affect (players) (keep-mana))))
(card "Test Bloom" (cost {0}) (types sorcery) (spell (add-mana you {R}{G}{G})))
(card "Test Spark" (cost {R}) (types instant) (spell (gain-life you 1)))
"#;

/// P0's mana at the first priority of each step until the next turn's upkeep.
fn mana_by_step(d: &mut Driver, color: usize) -> Vec<(Step, u32)> {
    let turn = d.game.turn_number();
    let mut out = Vec::new();
    run(d, &[], |g| {
        if let Some(s) = g.step()
            && at_priority(g)
            && out.last().is_none_or(|l: &(Step, u32)| l.0 != s)
        {
            out.push((s, g.pool(P0)[color]));
        }
        g.turn_number() > turn && g.step() == Some(Step::Upkeep)
    });
    out
}

/// "Until end of turn, you don't lose this mana": the rest of the pool empties, this stays through the phases
/// and is gone in the next turn.
/// CR: 106.4, 500.5, 514.2
#[test]
fn mana_that_lasts_until_end_of_turn() {
    let mut d = three(MANA, Spec { hand: vec!["Test Surge"], ..Spec::default() }, Spec::default(), Spec::default());
    cast(&mut d, "Test Surge", &[]);
    let by_step = mana_by_step(&mut d, 3);
    assert_eq!(by_step.first(), Some(&(Step::PrecombatMain, 3)));
    assert_eq!(by_step.last(), Some(&(Step::Upkeep, 0)));
    assert!(by_step.iter().any(|s| s.0 == Step::End));
    assert!(by_step[1..by_step.len() - 1].iter().all(|s| s.1 == 2), "{by_step:?}");
}

/// The payer chooses whether the mana that lasts or the other pays.
/// CR: 601.2h, 106.4
#[test]
fn which_mana_pays_is_the_players_choice() {
    let mut d = three(
        MANA,
        Spec { hand: vec!["Test Surge", "Test Spark"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    cast(&mut d, "Test Surge", &[]);
    begin(&mut d, "Test Spark");
    run(&mut d, &[Response::Done], |g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Pay { .. })));
    let spend = legal(&d).iter().filter(|r| matches!(r, Response::Spend(_))).count();
    assert_eq!(spend, 2);
    run(&mut d, &[Response::Spend(6)], settled);
    assert!(mana_by_step(&mut d, 3).contains(&(Step::End, 2)), "the first unit, which doesn't last, paid");
}

/// Firebending 2: {R}{R} as it attacks, kept through the combat phase and lost as that ends.
/// CR: 702.189a, 500.5a
#[test]
fn firebending_mana_lasts_until_end_of_combat() {
    let mut d = three(MANA, Spec { hand: vec!["Test Bender"], ..Spec::default() }, Spec::default(), Spec::default());
    cast(&mut d, "Test Bender", &[]);
    let bender = controls(&d, P0, "Test Bender")[0].id;
    run(&mut d, &[], |g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(_))));
    let attack = legal(&d).into_iter().find(|r| *r != Response::Done).expect("it can attack");
    d.answer(attack);
    run(&mut d, &[], |g| g.step() == Some(Step::DeclareAttackers) && settled(g));
    assert!(controls(&d, P0, "Test Bender")[0].id == bender && d.game.pool(P0)[3] == 2);
    let by_step = mana_by_step(&mut d, 3);
    for (step, n) in by_step {
        let combat =
            matches!(step, Step::DeclareAttackers | Step::DeclareBlockers | Step::CombatDamage | Step::EndOfCombat);
        assert_eq!(n, if combat { 2 } else { 0 }, "{step:?}");
    }
}

/// "You don't lose unspent green mana": it stays from turn to turn, other mana doesn't; without a color, all of
/// it, each player's.
/// CR: 106.4, 500.5
#[test]
fn unspent_mana_is_kept() {
    for (permanent, red) in [("Test Locus", 0), ("Test Well", 1)] {
        let mut d = three(
            MANA,
            Spec { hand: vec!["Test Bloom"], battlefield: vec![permanent], ..Spec::default() },
            Spec::default(),
            Spec::default(),
        );
        cast(&mut d, "Test Bloom", &[]);
        run(&mut d, &[], |g| g.turn_number() == 2 && g.step() == Some(Step::End));
        assert_eq!((d.game.pool(P0)[4], d.game.pool(P0)[3]), (2, red), "{permanent}");
    }
}

// ---------------------------------------------------------------------------------------------
// Rad counters (729)

const RAD: &str = r#"
(card "Test Fallout" (cost {0}) (types sorcery) (spell (put-counters (players) rad 3)))
(card "Test Cure" (cost {0}) (types instant) (spell (remove-counters you rad 99)))
(card "Test Ghoul" (cost {0}) (types creature) (pt 1 1)
  (triggered (performs _ (not land) :action mill) (put-counters this +1/+1 1)))
"#;

fn rads(d: &Driver, p: PlayerId) -> u32 {
    view(d).players[p.0 as usize].counters.iter().find(|c| c.0 == "rad").map_or(0, |c| c.1)
}

/// Each player's own precombat main phase: they mill as many cards as their rad counters, and lose 1 life and a
/// counter for each nonland card.
/// CR: 122.1i, 729.1
#[test]
fn rad_counters_mill_and_burn() {
    let mut d = three(
        RAD,
        Spec { hand: vec!["Test Fallout"], battlefield: vec!["Test Ghoul"], ..Spec::default() },
        Spec { library: Some(vec!["Test Bear"; 20]), ..Spec::default() },
        Spec { library: Some(vec!["Plains"; 20]), ..Spec::default() },
    );
    cast(&mut d, "Test Fallout", &[]);
    assert_eq!([P0, P1, PlayerId(2)].map(|p| (rads(&d, p), life(&d, p))), [(3, 20); 3], "not the phase they came in");
    run(&mut d, &[], |g| g.active_player() == P1 && g.step() == Some(Step::PrecombatMain) && at_priority(g));
    assert_eq!(d.game.stack_len(), 1, "a triggered ability, on the stack");
    run(&mut d, &[], settled);
    assert_eq!((rads(&d, P1), life(&d, P1), graveyard(&d, P1).len()), (0, 17, 3));
    assert_eq!(controls(&d, P0, "Test Ghoul")[0].counters, [("+1/+1".to_string(), 3)], "once for each card milled");
    run(&mut d, &[], |g| g.active_player() == PlayerId(2) && g.step() == Some(Step::PrecombatMain) && settled(g));
    assert_eq!((rads(&d, PlayerId(2)), life(&d, PlayerId(2)), graveyard(&d, PlayerId(2)).len()), (3, 20, 3), "lands");
}

/// Counters removed from a player are gone: nothing triggers.
/// CR: 122.1, 729.1
#[test]
fn rad_counters_removed() {
    let mut d = three(
        RAD,
        Spec { hand: vec!["Test Fallout", "Test Cure"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    cast(&mut d, "Test Fallout", &[]);
    cast(&mut d, "Test Cure", &[]);
    assert_eq!((rads(&d, P0), rads(&d, P1)), (0, 3));
    run(&mut d, &[], |g| g.turn_number() == 4 && g.step() == Some(Step::PrecombatMain) && at_priority(g));
    assert_eq!((d.game.stack_len(), life(&d, P0)), (0, 20));
}

/// The options nothing would read are refused.
/// CR: 603.11, 113.6, 701.19c
#[test]
fn unread_options_are_refused() {
    let card = |a: &str| format!(r#"(card "Test Card" (cost {{0}}) (types creature) (pt 1 1) {a})"#);
    for (ability, why) in [
        ("(triggered (dies _ (is this)) :as-it-happens (draw you 1))", "only on `draws`"),
        ("(triggered (draws you) :zone hand (draw you 1))", "in a hand only"),
        ("(static (replace (draws you :card (_ creature)) (instead (gain-life you 1))))", "no card yet"),
        ("(triggered (destroyed _ (is this) :regeneration) (draw you 1))", "read only by `replace`"),
    ] {
        let e = refused(&card(ability));
        assert!(e.contains(why), "{ability}: {e}");
    }
}
