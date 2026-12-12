//! Auto-pay, tested; and a diagnostic: for every spell offered at priority in random games, start it
//! on a copy, answer its choices, and let auto-pay pay. Where auto-pay stops, a search of every way to
//! pay from where the payment began says whether the cost could be paid at all (auto-pay's fault) or
//! not (the engine offered what can't be paid). `AUDIT_SEEDS=N` games (40); `AUDIT_SHOW=Name,Name`
//! prints the steps of those cards' failed payments.
//!   cargo nextest run --release -p tcg-play --run-ignored only auto_audit --no-capture

use super::*;
use tcg_harness::{Spec, scenario_with};
use tcg_kernel::{DecisionKind, Response};

/// Cast `spell` from P0's hand on these lands, auto-pay paying: whether it was cast.
fn auto_pays(lands: Vec<&'static str>, spell: &'static str) -> bool {
    auto_pays_against(lands, Vec::new(), spell)
}

/// `auto_pays`, the opponent controlling `theirs`.
fn auto_pays_against(lands: Vec<&'static str>, theirs: Vec<&'static str>, spell: &'static str) -> bool {
    let src = r#"
(card "Test Gruul" (cost {2}{R}) (types artifact))
(card "Test Three" (cost {3}) (types artifact))
(card "Test Mercy" (cost {W}{W}) (types artifact))
(card "Test Blue" (cost {U}) (types artifact))
(card "Test Legend" (cost {W}) (supertypes legendary) (types artifact))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let d = scenario_with(
        cards,
        Spec { battlefield: lands, hand: vec![spell], ..Spec::default() },
        Spec { battlefield: theirs, ..Spec::default() },
    );
    let o = d.find(tcg_harness::P0, spell, false);
    let g = &d.game;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    assert!(legal.contains(&Response::Cast(o)), "{spell} is offered");
    matches!(try_cast(g, &Response::Cast(o)), End::Cast)
}

/// Paying greedily, one step ahead, auto-pay abandoned payable spells: it spent on a filter's {1}
/// the {R} the spell needed with a {G} at hand (Heated Debate, Viridescent Bog), spent on Talon
/// Gates' {1} the {W} the spell needed. It now plans the whole payment. Crystal Vein, though, pays
/// {3} only by being sacrificed for {C}{C}: a sacrifice is the player's decision (the owner,
/// 2026-11-29), so that spell isn't auto-castable, and auto-pay taps nothing for it.
/// CR: 601.2g, 601.2h, 605.3a
#[test]
fn auto_pay_finds_the_way_that_pays() {
    assert!(auto_pays(vec!["Mountain", "Forest", "Viridescent Bog"], "Test Gruul"));
    assert!(!auto_pays(vec!["Crystal Vein", "Swamp"], "Test Three"));
    assert!(auto_pays(vec!["Plains", "Talon Gates of Madara", "Swamp"], "Test Mercy"));
}

/// Restricted mana (106.6): Delighted Halfling's "one mana of any color, spend only to cast a
/// legendary spell", made before casting, pays a legendary spell's {W} (the owner's report: it
/// didn't seem to work). Auto-pay itself never taps a creature (`probe`): that is the player's.
/// CR: 106.6
#[test]
fn auto_pay_spends_restricted_mana() {
    let src = r#"(card "Test Legend" (cost {W}) (supertypes legendary) (types artifact))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let mut d = scenario_with(
        cards,
        Spec { battlefield: vec!["Delighted Halfling"], hand: vec!["Test Legend"], ..Spec::default() },
        Spec::default(),
    );
    let halfling = d.find(tcg_harness::P0, "Delighted Halfling", true);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let colored = legal
        .iter()
        .filter(|r| matches!(r, Response::ActivateMana { source, .. } if *source == halfling))
        .nth(1)
        .cloned()
        .expect("the colored ability is offered");
    d.answer(colored);
    assert!(matches!(d.pending(), DecisionKind::ChooseNumber { .. }), "a color: {:?}", d.pending());
    d.answer(Response::Number(0));
    assert_eq!(d.game.mana_units(tcg_harness::P0), vec![(0, true, Some(halfling))], "a restricted {{W}} in the pool");
    let o = d.find(tcg_harness::P0, "Test Legend", false);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(legal.contains(&Response::Cast(o)), "the legend is offered");
    assert!(matches!(try_cast(&d.game, &Response::Cast(o)), End::Cast), "auto-pay spends the {{W}}");
}

/// The same legend cast first, the Halfling untapped: auto-pay leaves the creature to the player,
/// who taps it for the restricted {W} while paying (601.2g) and spends it on the legend.
/// CR: 106.6, 601.2g
#[test]
fn restricted_mana_made_while_paying() {
    let src = r#"(card "Test Legend" (cost {W}) (supertypes legendary) (types artifact))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let d = scenario_with(
        cards,
        Spec { battlefield: vec!["Delighted Halfling"], hand: vec!["Test Legend"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(tcg_harness::P0, "Test Legend", false);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(legal.contains(&Response::Cast(o)), "the legend is offered");
    let end = try_cast(&d.game, &Response::Cast(o));
    assert!(matches!(end, End::PlayerPays(_)), "the player taps the Halfling: {end:?}");
}

/// Auto-pay doesn't rule over the player's intentions (the owner, 2026-11-29): a mana ability that
/// does more than tap its source (damage, life, a sacrifice, a creature tapped) is the player's to
/// use. Shivan Reef's {C} is free and pays {3} with two Mountains; its {U} deals 1 damage to you,
/// so a {U} spell with only the Reef isn't auto-castable (the player taps it); Crystal Vein's
/// {C}{C} needs its sacrifice (above).
/// CR: 605.1a, 106.12
#[test]
fn auto_pay_leaves_sources_with_a_price_to_the_player() {
    assert!(auto_pays(vec!["Shivan Reef", "Mountain", "Mountain"], "Test Three"));
    assert!(!auto_pays(vec!["Shivan Reef"], "Test Blue"));
    assert!(auto_pays(vec!["Shivan Reef", "Island"], "Test Blue"));
}

/// Nykthos, Shrine to Nyx's color is chosen as it resolves, and the amount depends on it (the devotion
/// to that color): the colors aren't alike for generic mana. With devotion to red 4, three Mountains
/// pay {5} only through Nykthos for red ({2} for {R}{R}{R}{R}, and a Mountain): the plan tried one color
/// for generic mana, white, which made nothing.
/// CR: 700.5, 605.3a
#[test]
fn auto_pay_chooses_nykthos_color_by_what_it_makes() {
    let src = r#"
(card "Test Devotee" (cost {R}{R}{R}{R}) (types enchantment))
(card "Test Five" (cost {5}) (types artifact))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let d = scenario_with(
        cards,
        Spec {
            battlefield: vec!["Nykthos, Shrine to Nyx", "Mountain", "Mountain", "Mountain", "Test Devotee"],
            hand: vec!["Test Five"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(tcg_harness::P0, "Test Five", false);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(legal.contains(&Response::Cast(o)), "offered");
    assert!(matches!(try_cast(&d.game, &Response::Cast(o)), End::Cast), "auto-pay finds Nykthos for red");
}

// ---- The review of 2026-11-29 (an independent reviewer's findings, each proved here) ----

const REVIEW_CARDS: &str = r#"
(card "Test Blue" (cost {U}) (types artifact))
(card "Test Green" (cost {G}) (types artifact))
(card "Test GG1" (cost {1}{G}) (types artifact))
(card "Test Three" (cost {3}) (types artifact))
(card "Test CC" (cost {C}{C}) (types artifact))
(card "Test OnlyPhy" (cost {B/P}) (types artifact))
(card "Test Phy" (cost {1}{B/P}) (types artifact))
(card "Test White Dev" (cost {W}{W}{W}) (types enchantment))
(card "Test Crafter" (types land)
  (activated (cost (tap)) (add-mana you {C} :only (not (and spell (cast-from hand) (owned-by you))))))
(card "Test Filter" (types land) (activated (cost {1} (tap)) (add-mana you {G})))
(card "Test One" (cost {G}) (types artifact))
(card "Test GS" (cost {G}{S}) (types artifact))
(card "Test UU" (cost {U}{U}) (types artifact))
(card "Test SS" (cost {1}{S}{S}) (types artifact))
(card "Test Divide" (types land) (activated (cost {1} (tap)) (add-mana you {R}{W})))
(card "Test Tribal" (types land) (activated (cost (tap)) (add-mana you {R} :only (and spell creature))))
(card "Test R2" (cost {2}{R}) (types artifact))"#;

fn review_scenario(mine: Vec<&'static str>, hand: Vec<&'static str>) -> tcg_harness::Driver {
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(REVIEW_CARDS, &prelude).unwrap();
    scenario_with(cards, Spec { battlefield: mine, hand, ..Spec::default() }, Spec::default())
}

/// Casts `spell` and lets auto-pay pay: the names of the permanents it tapped, and whether the cost
/// is paid (false: auto-pay stopped, the rest is the player's).
fn auto_paid(d: &tcg_harness::Driver, spell: &str) -> (Vec<String>, bool) {
    let o = d.find(tcg_harness::P0, spell, false);
    let mut h = d.game.clone();
    let id = h.pending().unwrap().id;
    h.respond(id, Response::Cast(o)).unwrap();
    let mut st = auto::PayState::default();
    for _ in 0..100 {
        if h.paying().is_none() {
            break;
        }
        let Some(i) = auto::auto_pay_step(&h, &mut st) else { break };
        let mut legal = Vec::new();
        h.legal(&mut legal);
        let id = h.pending().unwrap().id;
        h.respond(id, legal[i].clone()).unwrap();
    }
    let v = h.view(Audience::Omniscient);
    let mut tapped: Vec<String> =
        v.battlefield.iter().filter(|x| x.tapped).filter_map(|x| h.chars(x.id).map(|c| c.name.clone())).collect();
    tapped.sort();
    (tapped, h.paying().is_none())
}

fn castable(d: &tcg_harness::Driver, spell: &str) -> bool {
    auto::auto_castable_within(&d.game, &Response::Cast(d.find(tcg_harness::P0, spell, false)), auto::PLAN_BUDGET)
        == Some(true)
}

/// 107.4f: with a Phyrexian symbol, auto-pay tapped every source it may use (stopping was refused
/// until all were tapped): {B/P} with five lands tapped all five; it taps the Swamp. Without a source
/// of the color, it pays the rest and leaves the life to the player, and the spell isn't auto-castable.
/// CR: 107.4f, 601.2g
#[test]
fn a_phyrexian_symbol_taps_only_what_pays() {
    let d = review_scenario(vec!["Swamp", "Plains", "Plains", "Forest", "Island"], vec!["Test OnlyPhy"]);
    assert_eq!(auto_paid(&d, "Test OnlyPhy"), (vec!["Swamp".to_string()], true));
    let d = review_scenario(vec!["Plains", "Plains", "Swamp"], vec!["Test Phy"]);
    assert_eq!(auto_paid(&d, "Test Phy"), (vec!["Plains".to_string(), "Swamp".to_string()], true));
    let d = review_scenario(vec!["Plains", "Plains", "Plains"], vec!["Test Phy"]);
    assert_eq!(
        auto_paid(&d, "Test Phy"),
        (vec!["Plains".to_string()], false),
        "{{1}} paid, the life left to the player"
    );
    assert!(!castable(&d, "Test Phy"), "not auto-castable: the life is the player's choice");
}

/// 107.4e: a hybrid symbol stays listed once mana is spent on it (the kernel matches the symbols with
/// the mana), so a plan whose mana was all paid, the cost's discard left to the player, never counted
/// as paid: the planner tried every order of tapping and gave up (a retraced {3}{R/W}{R/W} sorcery,
/// 4,085 answers of the engine in a session). It pays the mana and leaves the discard.
/// CR: 107.4e, 601.2h
#[test]
fn a_hybrid_cost_with_a_choice_left_is_paid() {
    let src = r#"(card "Test RW Discard" (cost {1}{R/W}) (types artifact)
  (additional-cost (cost (discard _ (cards-in you hand) :count 1))))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let d = scenario_with(
        cards,
        Spec {
            battlefield: vec!["Mountain", "Plains", "Swamp", "Island"],
            hand: vec!["Test RW Discard", "Forest", "Forest"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let (tapped, paid) = auto_paid(&d, "Test RW Discard");
    assert_eq!(tapped.len(), 2, "the mana is paid: {tapped:?}");
    assert!(tapped.iter().any(|n| n == "Mountain" || n == "Plains"), "{{R/W}} paid with red or white: {tapped:?}");
    assert!(!paid, "the discard is the player's");
}

/// A filter's probe counted the mana of the land tapped for its own {1} as the filter's: one filter
/// read as two {G}, {G}{G} with no other green source passed every bound, and the plan searched every
/// order of tapping the other lands ({5}{G}{G}: 4,229 answers of the engine in a session).
/// The probe now reads the filter's {G} as one mana.
/// CR: 605.3a, 601.2g
#[test]
fn a_filter_makes_its_own_mana_only() {
    let d = review_scenario(vec!["Test Filter", "Island", "Swamp"], vec!["Test GG1"]);
    let filter = d.find(tcg_harness::P0, "Test Filter", true);
    let mut h = d.game.clone();
    let id = h.pending().unwrap().id;
    h.respond(id, Response::Cast(d.find(tcg_harness::P0, "Test GG1", false))).unwrap();
    let mut legal = Vec::new();
    h.legal(&mut legal);
    let r = legal
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == filter))
        .expect("the filter is offered");
    let (made, amount, _) = auto::probe(&h, &r);
    assert_eq!((made, amount), (vec![4], Some(1)), "one {{G}}");
}

/// A mana ability whose own cost asks for mana skipped the price check: auto-pay sacrificed Chromatic
/// Star ({1}, {T}, Sacrifice) and tapped Viridian Acolyte, a creature ({1}, {T}). Both are the
/// player's to use.
/// CR: 605.3a
#[test]
fn a_filter_with_a_price_is_the_players() {
    for source in ["Chromatic Star", "Viridian Acolyte"] {
        let d = review_scenario(vec![source, "Plains"], vec!["Test Blue"]);
        assert!(!castable(&d, "Test Blue"), "{source}");
        assert_eq!(auto_paid(&d, "Test Blue"), (Vec::new(), false), "{source}: nothing tapped");
    }
}

/// Flexible sources stay untapped: a land with basic land types makes each color by its own ability
/// (305.6), and tied with a basic: Breeding Pool and Tropical Island were tapped before a Forest.
/// CR: 305.6
#[test]
fn a_dual_land_is_kept_for_later() {
    for dual in ["Breeding Pool", "Tropical Island", "Simic Guildgate"] {
        let d = review_scenario(vec![dual, "Forest"], vec!["Test Green"]);
        assert_eq!(auto_paid(&d, "Test Green"), (vec!["Forest".to_string()], true), "{dual}");
    }
    let d = review_scenario(vec!["Breeding Pool", "Island", "Forest"], vec!["Test GG1"]);
    assert_eq!(auto_paid(&d, "Test GG1"), (vec!["Forest".to_string(), "Island".to_string()], true));
}

/// Nyx Lotus chooses its color as it resolves: the probe took the question for the payment's own and
/// saw nothing added, so auto-pay never used it.
/// CR: 605.3b, 700.5
#[test]
fn nyx_lotus_is_used() {
    let d = review_scenario(vec!["Nyx Lotus", "Test White Dev"], vec!["Test Three"]);
    assert!(castable(&d, "Test Three"));
    assert_eq!(auto_paid(&d, "Test Three"), (vec!["Nyx Lotus".to_string()], true));
}

/// 107.4c: {C} symbols take colorless mana; with {W} floating (the player tapped a Plains first),
/// {C}{C} read as "1 spare" and no Wastes was tapped.
/// CR: 107.4c
#[test]
fn a_colorless_symbol_isnt_paid_by_a_color() {
    let mut d = review_scenario(vec!["Plains", "Wastes", "Wastes"], vec!["Test CC"]);
    let plains = d.find(tcg_harness::P0, "Plains", true);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let tap = legal.iter().find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == plains)).cloned();
    let id = d.game.pending().unwrap().id;
    d.game.respond(id, tap.expect("the Plains at priority")).unwrap();
    assert!(castable(&d, "Test CC"));
    assert!(auto_paid(&d, "Test CC").1);
}

/// {S} is paid only with mana from a snow source: {G}{S} with a Snow-Covered Forest and a Forest is
/// castable and auto-paid (both tapped); with two Forests it isn't offered at all; {1}{S}{S} needs
/// two snow sources whatever the third is.
/// CR: 107.4h, 106.3
#[test]
fn snow_mana_pays_snow_symbols() {
    let d = review_scenario(vec!["Snow-Covered Forest", "Forest"], vec!["Test GS"]);
    assert!(castable(&d, "Test GS"));
    assert_eq!(auto_paid(&d, "Test GS"), (vec!["Forest".to_string(), "Snow-Covered Forest".to_string()], true));
    let d = review_scenario(vec!["Forest", "Forest"], vec!["Test GS"]);
    let o = d.find(tcg_harness::P0, "Test GS", false);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(!legal.contains(&Response::Cast(o)), "{{G}}{{S}} offered without a snow source");
    let d = review_scenario(vec!["Snow-Covered Island", "Snow-Covered Forest", "Plains"], vec!["Test SS"]);
    let o = d.find(tcg_harness::P0, "Test SS", false);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(legal.contains(&Response::Cast(o)), "{{1}}{{S}}{{S}} not offered with two snow sources");
    assert!(castable(&d, "Test SS"), "auto-paid: {:?}", auto_paid(&d, "Test SS"));
    assert!(auto_paid(&d, "Test SS").1);
    let d = review_scenario(vec!["Snow-Covered Island", "Plains", "Plains"], vec!["Test SS"]);
    let o = d.find(tcg_harness::P0, "Test SS", false);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(!legal.contains(&Response::Cast(o)), "{{1}}{{S}}{{S}} offered with one snow source");
}

/// A filter that adds fixed mixed mana ("{1}, {T}: Add {G}{W}", Sungrass Prairie) makes one green and one
/// white, not two of either: with a Swamp to pay its {1} and a Mountain, {W/U}{W/U} (Skyward Spider) has
/// one white and isn't offered (it was: the auto-pay audit, 2026-12-01); with a Plains for the Mountain,
/// it is, and auto-pay pays it.
/// CR: 106.1, 601.2g, 605.1a
#[test]
fn a_filters_fixed_mixed_mana_is_its_units() {
    for (third, offered) in [("Mountain", false), ("Plains", true)] {
        let d = review_scenario(vec!["Sungrass Prairie", "Swamp", third, "Grizzly Bears"], vec!["Skyward Spider"]);
        let o = d.find(tcg_harness::P0, "Skyward Spider", false);
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        assert_eq!(legal.contains(&Response::Cast(o)), offered, "{third}");
        if offered {
            assert!(auto_paid(&d, "Skyward Spider").1, "auto-paid with a {third}");
        }
    }
}

/// Mana added only inside an `if` is read as the branch taken now: Thriving Heath with no color chosen
/// makes {W} alone, so with Simic Growth Chamber and Meticulous Archive {2}{G}{G} (Gaea's Embrace) has
/// one green and isn't offered (it was: the source read as unknown, the auto-pay audit's seed 5);
/// with a Forest for the Heath, it is.
/// CR: 106.1, 601.2g
#[test]
fn mana_in_a_branch_is_the_branch_taken() {
    for (third, offered) in [("Thriving Heath", false), ("Forest", true)] {
        let d = review_scenario(
            vec!["Simic Growth Chamber", "Meticulous Archive", third, "Grizzly Bears"],
            vec!["Gaea's Embrace"],
        );
        let o = d.find(tcg_harness::P0, "Gaea's Embrace", false);
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        assert_eq!(legal.contains(&Response::Cast(o)), offered, "{third}");
    }
}

/// A land that adds {U}{R} makes one blue and one red, not two of either: with Izzet Boilerworks alone
/// {U}{U} isn't offered (it was: "two units of blue or red" paid it, and no payment did, the auto-pay
/// audit's Mindbreak Trap); with an Island too, it is, and auto-pay pays it.
/// CR: 106.1, 601.2g
#[test]
fn fixed_mixed_mana_is_its_units() {
    for (lands, offered) in [(vec!["Izzet Boilerworks"], false), (vec!["Izzet Boilerworks", "Island"], true)] {
        let d = review_scenario(lands.clone(), vec!["Test UU"]);
        let o = d.find(tcg_harness::P0, "Test UU", false);
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        assert_eq!(legal.contains(&Response::Cast(o)), offered, "{lands:?}");
        if offered {
            assert!(auto_paid(&d, "Test UU").1);
        }
    }
}

/// A filter ("{1}, {T}: Add {R}{W}") nets one mana: its {1} is paid from another source. With one
/// Wastes the two make {R}{W}, and {2}{R} isn't offered; with a second Wastes it is, and auto-pay
/// pays it. Mana that may pay only for creature spells (106.6), floating or from an untapped land,
/// pays neither the spell nor the filter's {1} (an ability's cost, not a creature spell): with it
/// and one Wastes, {2}{R} isn't offered either (it was: the auto-pay audit's Big Score, seed 0).
/// CR: 106.6, 601.2g, 605.3a
#[test]
fn a_filter_nets_what_it_makes_less_its_cost() {
    let offered = |d: &tcg_harness::Driver| {
        let o = d.find(tcg_harness::P0, "Test R2", false);
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        legal.contains(&Response::Cast(o))
    };
    let d = review_scenario(vec!["Test Divide", "Wastes"], vec!["Test R2"]);
    assert!(!offered(&d), "one Wastes and the filter make two");
    let d = review_scenario(vec!["Test Divide", "Wastes", "Wastes"], vec!["Test R2"]);
    assert!(offered(&d), "two Wastes and the filter make three");
    assert!(castable(&d, "Test R2"));
    assert!(auto_paid(&d, "Test R2").1, "auto-paid: {:?}", auto_paid(&d, "Test R2"));
    let mut d = review_scenario(vec!["Test Divide", "Wastes", "Test Tribal"], vec!["Test R2"]);
    assert!(!offered(&d), "an untapped land whose mana pays only creature spells");
    let tribal = d.find(tcg_harness::P0, "Test Tribal", true);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let tap = legal.iter().find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == tribal)).cloned();
    let id = d.game.pending().unwrap().id;
    d.game.respond(id, tap.expect("the land at priority")).unwrap();
    assert!(!offered(&d), "its mana floating");
}

/// Paid by hand in the worst order, {G}{S} still completes: the Snow-Covered Forest's green spent
/// first isn't taken for the {G} (the symbols are matched, not paid colored first), so the Forest's
/// green pays it and the snow green the {S}.
/// CR: 107.4h, 601.2h
#[test]
fn snow_symbols_are_matched_whatever_the_order() {
    let mut d = review_scenario(vec!["Snow-Covered Forest", "Forest"], vec!["Test GS"]);
    let o = d.find(tcg_harness::P0, "Test GS", false);
    let snowy = d.find(tcg_harness::P0, "Snow-Covered Forest", true);
    let plain = d.find(tcg_harness::P0, "Forest", true);
    let respond = |d: &mut tcg_harness::Driver, r: Response| {
        let id = d.game.pending().unwrap().id;
        d.game.respond(id, r).unwrap();
    };
    respond(&mut d, Response::Cast(o));
    // 601.2g: the mana abilities first, both lands; then the mana is spent (601.2h).
    for land in [snowy, plain] {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        let tap = legal.iter().find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == land)).cloned();
        respond(&mut d, tap.expect("the land's mana ability while paying"));
    }
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    if legal.contains(&Response::Done) {
        respond(&mut d, Response::Done);
    }
    // The two greens are two choices (their sources differ); the snow one first.
    let units = d.game.mana_units(tcg_harness::P0);
    let first = units.iter().position(|u| u.2 == Some(snowy)).expect("the snow green");
    for _ in 0..2 {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        let pick = legal
            .iter()
            .find(|r| matches!(r, Response::Spend(s) if usize::from(*s) == 6 + first))
            .or_else(|| legal.iter().find(|r| matches!(r, Response::Spend(_))))
            .cloned();
        respond(&mut d, pick.unwrap_or_else(|| panic!("a green to spend: {legal:?}")));
    }
    assert!(d.game.paying().is_none(), "the cost is paid");
}

/// What a source makes is judged where it is probed: the Crafter's {C} can't pay a spell from a hand
/// but pays the filter's {1} (106.6); probed once for the spell and reused inside the filter's own
/// payment, it was "nothing", and no plan was found.
/// CR: 106.6, 605.3a
#[test]
fn a_source_is_judged_where_it_pays() {
    let d = review_scenario(vec!["Test Crafter", "Test Filter"], vec!["Test One"]);
    assert!(castable(&d, "Test One"));
    assert!(auto_paid(&d, "Test One").1);
}

/// Exotic Orchard makes a color the opponent's lands could make, and auto-pay takes the one the cost
/// needs (an Island and a Forest: {U}, not the first offered).
/// CR: 106.7
#[test]
fn auto_pay_taps_exotic_orchard_for_the_color_needed() {
    assert!(auto_pays_against(vec!["Exotic Orchard"], vec!["Island"], "Test Blue"));
    assert!(auto_pays_against(vec!["Exotic Orchard"], vec!["Forest", "Island"], "Test Blue"));
}

/// Restricted mana the spell can spend is mana at hand: with a land whose {G} only pays for creature
/// spells and two Mountains, a {1}{G} creature taps the land and one Mountain. Auto-pay read the pool
/// without restricted mana, found {G} still missing after the land, and its search tapped both
/// Mountains (Cavern of Souls, XMage's testBouncedCreatureNotCountered: the Bear couldn't be cast again).
/// CR: 106.6, 601.2g
#[test]
fn auto_pay_counts_restricted_mana_the_spell_can_spend() {
    let src = r#"
(card "Test Creature Land" (types land)
  (activated (cost (tap)) (add-mana you {G} :only (and spell creature))))
(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let d = scenario_with(
        cards,
        Spec {
            battlefield: vec!["Mountain", "Mountain", "Test Creature Land"],
            hand: vec!["Test Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(tcg_harness::P0, "Test Bear", false);
    let mut h = d.game.clone();
    let id = h.pending().unwrap().id;
    h.respond(id, Response::Cast(o)).unwrap();
    let mut st = auto::PayState::default();
    for _ in 0..50 {
        if at_priority(&h) {
            break;
        }
        let p = h.pending().unwrap().clone();
        let mut legal = Vec::new();
        h.legal(&mut legal);
        let j = auto::auto_pay_step(&h, &mut st).expect("auto-pay knows what to do");
        h.respond(p.id, legal[j].clone()).unwrap();
    }
    assert_eq!(h.stack_len(), 1, "Test Bear is cast");
    let v = h.view(tcg_kernel::Audience::Omniscient);
    let untapped: Vec<String> =
        v.battlefield.iter().filter(|x| !x.tapped).filter_map(|x| h.chars(x.id).map(|c| c.name.clone())).collect();
    assert_eq!(untapped, vec!["Mountain".to_string()], "one Mountain is left untapped");
}

/// A cost the sources auto-pay may use can't cover is given up at once: {4}{G}{G} with one free {G}
/// source, the other {G} sources with a price (the player's) and two filters making {W}{U}. A filter
/// was probed as "any color, any amount", so the Hall's-condition bound never cut, and the plan proved
/// the payment hopeless position by position (2026-12-02, a session's turn 12: 2,926 positions, 5,587
/// answers of the engine, past `ANSWER_WORK`). The probe now pays the filter's own cost on the copy
/// and sees what it adds.
/// CR: 605.3a, 601.2g
#[test]
fn a_cost_the_free_sources_cant_cover_is_given_up_at_once() {
    let src = r#"
(card "Test Priced Green" (types land) (activated (cost (tap) (pay-life 3)) (add-mana you {G})))
(card "Test Filter WU" (types artifact) (activated (cost {1} (tap)) (add-mana you {W}{U})))
(card "Test Big Green" (cost {4}{G}{G}) (types creature) (pt 7 7))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let mut mine = vec!["Test Priced Green"; 6];
    mine.extend(["Test Filter WU", "Test Filter WU", "Forest", "Plains", "Island", "Wastes", "Wastes"]);
    let d = scenario_with(
        cards,
        Spec { battlefield: mine, hand: vec!["Test Big Green"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(tcg_harness::P0, "Test Big Green", false);
    let mut h = d.game.clone();
    let id = h.pending().unwrap().id;
    h.respond(id, Response::Cast(o)).unwrap();
    assert!(h.paying().is_some(), "the payment is asked");
    let work = tcg_kernel::stats::RESPOND.get();
    assert!(matches!(auto::plan_payment_within(&h, auto::PLAN_BUDGET), auto::Plan::None), "no plan without a price");
    let work = tcg_kernel::stats::RESPOND.get() - work;
    assert!(work <= 100, "given up within a small bound: {work} answers of the engine");
    // The player can pay it (the priced lands): it stays offered, and isn't auto-castable.
    assert!(!castable(&d, "Test Big Green"));
}

/// A filter whose color is chosen as it resolves ("{2}, {T}: Choose a color. Add mana of that color
/// equal to your devotion to it") is probed color by color, its own cost paid on the copy: it makes
/// only the colors it has devotion to. Probed as "any color, any amount", it made every Hall's-condition
/// bound pass and every owed color look made, and the plan proved {3}{R}{R} hopeless (or found the one
/// way) position by position (2026-12-03, a session's turn 15: 1,976 positions, 3,580 answers of the
/// engine, past `ANSWER_WORK`). Here: 474 positions, 1,055 answers with the old probe; 1 and 43 now.
/// CR: 605.3a, 700.5, 601.2g
#[test]
fn a_filter_choosing_its_color_is_probed_by_color() {
    let src = r#"
(card "Test Shrine" (types land)
  (activated (cost {2} (tap))
    (choose-color c :by you)
    (if (= c 1) (add-mana you (color-mana 1) :times (devotion you blue)))
    (if (= c 3) (add-mana you (color-mana 3) :times (devotion you red)))))
(card "Test Blue Devotee" (cost {U}) (types enchantment))
(card "Test Priced Red" (types land) (activated (cost (tap) (pay-life 3)) (add-mana you {R})))
(card "Test Red Five" (cost {3}{R}{R}) (types creature) (pt 5 5))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let mut mine = vec!["Test Shrine", "Test Blue Devotee", "Test Priced Red", "Mountain", "Wastes", "Wastes"];
    mine.extend(["Plains"; 5]);
    let d = scenario_with(
        cards,
        Spec { battlefield: mine, hand: vec!["Test Red Five"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(tcg_harness::P0, "Test Red Five", false);
    let mut h = d.game.clone();
    let id = h.pending().unwrap().id;
    h.respond(id, Response::Cast(o)).unwrap();
    assert!(h.paying().is_some(), "the payment is asked");
    let work = tcg_kernel::stats::RESPOND.get();
    assert!(
        matches!(auto::plan_payment_within(&h, auto::PLAN_BUDGET), auto::Plan::None),
        "one free {{R}} source: no plan without a price"
    );
    let work = tcg_kernel::stats::RESPOND.get() - work;
    assert!(work <= 100, "given up within a small bound: {work} answers of the engine");
    // The player can pay it (the priced land): it stays offered, and isn't auto-castable.
    assert!(!castable(&d, "Test Red Five"));
}

#[derive(Debug)]
enum End {
    /// Auto-castable: auto-pay's plan paid it.
    Cast,
    /// No plan by auto-pay's moves, but the player can pay it with a choice of their own (life for
    /// a Phyrexian symbol, …): not auto-castable, castable.
    PlayerPays(String),
    /// Auto-pay stopped with a plan, or every way was tried by auto-pay's moves and the judge found
    /// one: auto-pay's fault.
    PayableButStuck(String),
    /// No way to pay exists: offered, but it can't be cast.
    Unpayable(String),
    /// The plan ran out of budget: auto-pay doesn't know (must not happen).
    Unknown(String),
    /// No plan (proved: every way by auto-pay's moves was tried), and the judge ran out of budget
    /// deciding whether the player's own choices could pay it: not auto-castable either way.
    NoPlanUndecided(String),
    /// Rolled back by the engine before paying (no target, …).
    RolledBack,
}

fn kind(g: &Game) -> String {
    g.pending().map(|p| format!("{:?}", p.kind).chars().take(90).collect()).unwrap_or_default()
}

/// Back at priority: the cast finished (the stack grew) or was undone.
fn at_priority(g: &Game) -> bool {
    g.paying().is_none() && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority) | None)
}

/// Any sequence of answers (never Cancel) that finishes the payment, within `budget` positions;
/// positions proved hopeless are kept (`hopeless`), as the plan does.
fn payable(
    g: &Game,
    stack: usize,
    budget: &mut u32,
    hopeless: &mut std::collections::HashSet<(tcg_base::Hash128, String)>,
) -> Option<bool> {
    if at_priority(g) {
        return Some(g.stack_len() > stack);
    }
    let key =
        (g.state_hash(), format!("{:?}|{:?}|{:?}", g.payments(), g.paying_hybrid(), g.pending().map(|p| &p.kind)));
    if hopeless.contains(&key) {
        return Some(false);
    }
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    let p = g.pending()?;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    let mut unknown = false;
    for r in legal.into_iter().filter(|r| *r != Response::Cancel) {
        let mut h = g.clone();
        if h.respond(p.id, r).is_err() {
            continue;
        }
        match payable(&h, stack, budget, hopeless) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => unknown = true,
        }
    }
    if unknown {
        return None;
    }
    hopeless.insert(key);
    Some(false)
}

fn try_cast(g: &Game, r: &Response) -> End {
    let mut h = g.clone();
    let stack = h.stack_len();
    let id = h.pending().unwrap().id;
    let mut trace: Vec<String> = Vec::new();
    let show = std::env::var("AUDIT_SHOW").is_ok_and(
        |n| matches!(r, Response::Cast(o) if g.chars(*o).is_some_and(|c| n.split(',').any(|x| x == c.name))),
    );
    if h.respond(id, r.clone()).is_err() {
        return End::RolledBack;
    }
    // Where the payment began: the search starts there, not where auto-pay stopped (by then it may
    // have spent what was needed).
    let mut began: Option<Game> = None;
    // As `Session::auto_pay`: one plan for the payment, followed.
    let mut st = auto::PayState::default();
    for _ in 0..400 {
        if at_priority(&h) {
            return if h.stack_len() > stack { End::Cast } else { End::RolledBack };
        }
        let p = h.pending().unwrap().clone();
        let mut legal = Vec::new();
        h.legal(&mut legal);
        trace.push(format!(
            "  {:?} paying {:?} pool {:?}\n    legal {:?}",
            p.kind,
            h.paying(),
            h.pool(p.decider),
            legal
        ));
        let pick = if h.paying().is_some() {
            if began.is_none() {
                began = Some(h.clone());
            }
            match auto::auto_pay_step(&h, &mut st) {
                Some(j) => j,
                None => {
                    let k = kind(&h);
                    if st.failed == Some(true) {
                        return End::Unknown(format!("plan gave up: {k}"));
                    }
                    // Auto-pay paid all the mana: what's left is Phyrexian life, the player's choice
                    // (no mana in the plan could pay it, 107.4f).
                    if auto::only_life_left(&h) {
                        return End::PlayerPays(format!("{k} (Phyrexian life)"));
                    }
                    // A part of the cost with a choice (which two cards to discard, which permanent to
                    // sacrifice), whether or not the mana is paid yet, or the mana paid and only such
                    // parts left: the player's.
                    let choosing = matches!(&h.pending().map(|q| q.kind.clone()),
                        Some(DecisionKind::ChooseObject { reason: Reason::Cost, from, remaining, can_stop })
                            if *can_stop || from.len() as u32 > *remaining);
                    if auto::paid(&h) || choosing {
                        return End::PlayerPays(format!("{k} (a choice in the cost)"));
                    }
                    let mut budget = 20000;
                    let mut hopeless = Default::default();
                    return match payable(began.as_ref().unwrap_or(&h), stack, &mut budget, &mut hopeless) {
                        // Every way by auto-pay's moves was tried: what pays is a choice of the player's.
                        Some(true) if st.failed == Some(false) => End::PlayerPays(k),
                        Some(true) => {
                            if show {
                                println!("{}", trace.join("\n"));
                            }
                            End::PayableButStuck(k)
                        }
                        Some(false) => {
                            if show {
                                println!("{}", trace.join("\n"));
                            }
                            End::Unpayable(k)
                        }
                        None if st.failed == Some(false) => End::NoPlanUndecided(k),
                        None => End::Unknown(k),
                    };
                }
            }
        } else {
            // Targets, modes, X: the first real answer.
            match legal.iter().position(|r| *r != Response::Cancel && *r != Response::Pass) {
                Some(j) => j,
                None => return End::RolledBack,
            }
        };
        if h.respond(p.id, legal[pick].clone()).is_err() {
            return End::RolledBack;
        }
    }
    End::Unknown("loop".into())
}

/// What the audit found: offered casts by how they ended.
#[derive(Debug, Default)]
struct Counts {
    cast: u32,
    rolled: u32,
    player: u32,
    undecided: u32,
    stuck: u32,
    unpay: u32,
    unknown: u32,
}

/// The diagnostic, all 40 games (or `AUDIT_SEEDS`), with every case printed.
#[test]
#[ignore]
fn auto_audit() {
    let seeds: u64 = std::env::var("AUDIT_SEEDS").ok().and_then(|x| x.parse().ok()).unwrap_or(40);
    let (c, examples) = audit(seeds);
    for e in &examples {
        println!("{e}");
    }
    println!(
        "offered casts: {} cast, {} rolled back, {} player pays, {} no plan (judge undecided), {} auto-pay stuck (payable), {} unpayable, {} unknown",
        c.cast, c.rolled, c.player, c.undecided, c.stuck, c.unpay, c.unknown
    );
}

/// Auto-pay works (the owner's target, 2026-11-29): in 10 random games, every spell auto-pay can
/// pay with its own moves it pays, it always knows (a plan is found, or none is proved), and no spell
/// is offered that no payment covers (the offer check, cast/mana.rs: 85 such offers with Nykthos
/// out, read as any amount). A count, not a time: it holds under any load.
/// CR: 601.2g, 601.2h, 605.3a, 106.6
#[test]
fn auto_pay_pays_what_it_can() {
    let (c, examples) = audit(10);
    let shown = examples.join("\n");
    assert_eq!(c.stuck, 0, "payable spells auto-pay left stuck:\n{shown}");
    assert_eq!(c.unknown, 0, "plans that ran out of budget:\n{shown}");
    assert_eq!(c.unpay, 0, "offered spells no payment covers:\n{shown}");
}

fn audit(seeds: u64) -> (Counts, Vec<String>) {
    let mut s = Session::new(Pool::from_bundle(&bundle(&tcg_harness::repo_root())).expect("pool"));
    let (mut cast, mut stuck, mut unpay, mut unknown, mut rolled, mut player, mut undecided) = (0, 0, 0, 0, 0, 0, 0);
    let mut examples: Vec<String> = Vec::new();
    for seed in 0..seeds {
        // (The JSON string read back: `\"` too, for a card named with quotes.)
        let deck = |s: &mut Session, k: u64| {
            let r = s.command(&format!("random-deck {k}"));
            let start = r.find("\"deck\":\"").unwrap() + 8;
            r[start..r.len() - 2].replace("\\n", "\n").replace("\\\"", "\"")
        };
        let (d0, d1) = (deck(&mut s, seed * 2 + 1), deck(&mut s, seed * 2 + 2));
        s.command(&format!("new {seed}\n{d0}\n---\n{d1}"));
        for _ in 0..600 {
            let Ok(g) = s.game() else { break };
            let Some(p) = g.pending() else { break };
            if matches!(p.kind, DecisionKind::Priority) {
                let mut legal = Vec::new();
                g.legal(&mut legal);
                for r in legal.iter().filter(|r| matches!(r, Response::Cast(_))) {
                    let Response::Cast(o) = r else { continue };
                    let name = g.chars(*o).map(|c| c.name.clone()).unwrap_or_default();
                    let pool = g.pool(p.decider);
                    let end = try_cast(g, r);
                    let note = |what: &str, k: &str| {
                        let mine: Vec<String> = g
                            .battlefield()
                            .iter()
                            .filter(|o| {
                                g.view(Audience::Omniscient)
                                    .battlefield
                                    .iter()
                                    .any(|v| v.id == **o && v.controller == p.decider)
                            })
                            .map(|o| {
                                let t = if g
                                    .view(Audience::Omniscient)
                                    .battlefield
                                    .iter()
                                    .any(|v| v.id == *o && v.tapped)
                                {
                                    "*"
                                } else {
                                    ""
                                };
                                format!("{}{t}", g.chars(*o).map(|c| c.name.clone()).unwrap_or_default())
                            })
                            .collect();
                        // The others' permanents too: theirs can change what mana does (Contamination).
                        let theirs: Vec<String> = g
                            .view(Audience::Omniscient)
                            .battlefield
                            .iter()
                            .filter(|v| v.controller != p.decider)
                            .filter_map(|v| g.chars(v.id).map(|c| c.name.clone()))
                            .collect();
                        format!(
                            "seed {seed} turn {} {what}: {name} (pool {pool:?}) at {k} | {} || theirs: {}",
                            g.turn_number(),
                            mine.join(", "),
                            theirs.join(", ")
                        )
                    };
                    match &end {
                        End::Cast => cast += 1,
                        End::RolledBack => rolled += 1,
                        End::PlayerPays(k) => {
                            player += 1;
                            examples.push(note("player pays (not auto-castable)", k));
                        }
                        End::NoPlanUndecided(k) => {
                            undecided += 1;
                            examples.push(note("no plan, judge undecided", k));
                        }
                        End::PayableButStuck(k) => {
                            stuck += 1;
                            examples.push(note("AUTO-PAY STUCK, payable", k));
                        }
                        End::Unpayable(k) => {
                            unpay += 1;
                            examples.push(note("OFFERED, UNPAYABLE", k));
                        }
                        End::Unknown(k) => {
                            unknown += 1;
                            examples.push(note("stuck, search gave up", k));
                        }
                    }
                }
            }
            let r = s.command("agent 1");
            if r.contains("\"error\"") {
                break;
            }
        }
    }
    examples.sort_by(|a, b| a.split(": ").nth(1).cmp(&b.split(": ").nth(1)));
    (Counts { cast, rolled, player, undecided, stuck, unpay, unknown }, examples)
}
