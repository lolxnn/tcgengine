//! K9 missing pieces built in order of the cards they unblock (docs/ROADMAP.md, "How work is
//! ordered"), continued from `k9_pieces.rs`: each test is the piece's conformance check.

use tcg_harness::{Driver, P0, Spec};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn named(d: &Driver, name: &str) -> Option<ObjectId> {
    d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
}

fn activatable(d: &Driver, source: ObjectId) -> bool {
    legal(d).iter().any(|r| matches!(r, Response::Activate { source: s, .. } if *s == source))
}

fn counters(d: &Driver, o: ObjectId, kind: &str) -> u32 {
    d.game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .find(|x| x.id == o)
        .map_or(0, |x| x.counters.iter().filter(|(k, _)| k == kind).map(|(_, n)| *n).sum())
}

// ---- Snow mana ({S}) -------------------------------------------------------------------------

fn snow_lands(snow: usize, plain: usize) -> Vec<&'static str> {
    let mut v = vec!["Chillerpillar"];
    v.extend(std::iter::repeat_n("Snow-Covered Island", snow));
    v.extend(std::iter::repeat_n("Island", plain));
    v
}

/// {S} is paid only with mana from a snow source, of any type; generic mana takes the rest:
/// Chillerpillar's {4}{S}{S} needs two snow lands among six, and is paid with them (whichever
/// mana is spent first), and then it is monstrous: two +1/+1 counters, flying.
/// CR: 107.4h, 106.3, 701.37a
#[test]
fn snow_symbols_take_mana_from_snow_sources() {
    for (snow, plain, offered) in [(2, 4, true), (1, 5, false), (6, 0, true), (2, 3, false)] {
        let d = tcg_harness::scenario_with(
            vec![],
            Spec { battlefield: snow_lands(snow, plain), ..Spec::default() },
            Spec::default(),
        );
        let c = named(&d, "Chillerpillar").unwrap();
        assert_eq!(activatable(&d, c), offered, "{snow} snow lands and {plain} Islands");
    }
    let mut d =
        tcg_harness::scenario_with(vec![], Spec { battlefield: snow_lands(2, 4), ..Spec::default() }, Spec::default());
    let c = named(&d, "Chillerpillar").unwrap();
    d.activate(c);
    d.pay(vec![]);
    assert!(d.game.paying().is_none(), "paid");
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(counters(&d, c, "+1/+1"), 2);
    assert!(d.game.chars(c).unwrap().has("flying"));
}

/// Cumulative upkeep {S}: each age counter asks one more {S}. With a snow land the first upkeep is
/// paid and the enchantment stays; with only an Island it can't be, and it is sacrificed.
/// CR: 702.24a, 107.4h
#[test]
fn cumulative_upkeep_in_snow_mana() {
    let src = r#"(card "Test Cold" (cost {0}) (types enchantment) (keyword cumulative-upkeep {S}))
(card "Test Blue Cold" (cost {0}) (types enchantment) (keyword cumulative-upkeep {U}))"#;
    for (card, land, stays) in
        [("Test Blue Cold", "Island", true), ("Test Cold", "Snow-Covered Island", true), ("Test Cold", "Island", false)]
    {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec![land], hand: vec![card], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, card, &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        // Through P0's next upkeep (turn 3), paying what is asked when it can be paid.
        for _ in 0..3000 {
            let Some(p) = d.game.pending() else { break };
            if d.game.turn_number() >= 4 {
                break;
            }
            let l = legal(&d);
            let r = match &p.kind {
                DecisionKind::Priority => Response::Pass,
                DecisionKind::YesNo { .. } => Response::Bool(l.contains(&Response::Bool(true))),
                _ => l
                    .iter()
                    .find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_)))
                    .or_else(|| l.iter().find(|r| matches!(r, Response::ActivateMana { .. })))
                    .cloned()
                    .unwrap_or_else(|| l[0].clone()),
            };
            d.answer(r);
        }
        assert_eq!(named(&d, card).is_some(), stays, "{card} with {land}");
        if stays {
            assert_eq!(counters(&d, named(&d, card).unwrap(), "age"), 1);
        }
        let _ = P0;
    }
}
