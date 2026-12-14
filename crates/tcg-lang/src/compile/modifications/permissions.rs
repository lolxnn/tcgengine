//! Modifications (arch: language.ir.families): Rules on objects: casting, costs, protection and what can be done to them.

use super::*;

/// The list forms of this subfamily (see `modification`); `None`: not one of them.
pub(super) fn modification_permissions(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<Mod>, Error> {
    mod_kit!(head, x, l => num, types, words);
    Ok(Some(match head {
        //: (no-mana-cost)
        //: A copy's exception only (`copy-of :except`, `create-token-copy :except`): it has no mana cost, so its
        //: mana value is 0 (707.9b, 202.3a; embalm, eternalize). In an `affect` it is refused.
        "no-mana-cost" => Mod::NoManaCost,
        //: (spells-have PRED (keyword NAME ARG…))
        //: Players, in a static ability: "[PRED] spells you cast have [keyword]" (convoke, improvise, affinity,
        //: replicate …). The spells they control on the stack matching PRED have the keyword (layer 6), and a card
        //: is judged with it as the spell it would become before it is cast: whether it can be cast and paid for,
        //: its total cost and its optional costs (601.2f, 702.51a). In ARG…, `it` is the spell ("the replicate
        //: cost is equal to its mana cost": `(mana-cost-of it)`). Not in an effect: its spells would be fixed as
        //: it begins (611.2c).
        "spells-have" => {
            let (p, a) = match l {
                [_, p, a] => (p, a),
                _ => return err(x, "(spells-have PRED (keyword NAME ARG…))"),
            };
            if cx.it != Some(Ty::Player) {
                return err(x, "`spells-have` is a rule on players: (affect PLAYERS (spells-have PRED (keyword …)))");
            }
            let spells = pred(p, cx)?;
            let k = list(a, "(keyword NAME ARG…)")?;
            if a.head() != Some("keyword") {
                return err(a, "(spells-have PRED (keyword NAME ARG…)): a keyword");
            }
            let name = atom(k.get(1).unwrap_or(a), "keyword")?;
            if !cx.prelude.is_keyword(name) {
                return err(a, format!("unknown keyword `{name}`"));
            }
            let want = cx.prelude.keyword_params(name);
            if want.len() != k.len() - 2 {
                return err(a, format!("keyword `{name}` takes {} argument(s)", want.len()));
            }
            // (`it`, in the arguments, is the spell.)
            let saved = cx.it.replace(Ty::Object);
            let args =
                k[2..].iter().zip(want).map(|(e, t)| super::keyword_arg(e, t, cx)).collect::<Result<Vec<_>, _>>();
            cx.it = saved;
            Mod::SpellsHave(spells, Box::new(Ability::Keyword(name.to_string(), args?)))
        }
        //: (untaps-during-others-untap-steps)
        //: Objects: these permanents untap during each other player's untap step too, with that player's
        //: (502.3).
        "untaps-during-others-untap-steps" => Mod::UntapsDuringOthersUntapSteps,
        //: (may-play [:free | :lands])
        //: Objects (cards): the controller of the effect may play them from the zone they are in, casting them
        //: (601.3) or playing them as lands (116.2a), at the usual times and for the usual costs, as any face
        //: (712.8b, 709.3, 716.3). The permission ends when the card changes zones (400.7). `:free`: "without
        //: paying its mana cost": a spell cast this way costs {0} instead, with no other alternative cost
        //: (118.9a), so neither bestowed nor face down. `:lands`: only as lands ("you may play lands from your
        //: graveyard", 305.1). A set of cards in a library, the command zone, or another player's hand or
        //: graveyard is refused: playing is offered from your hand and graveyard and from exile (601.3).
        "may-play" => match l {
            [_] => Mod::MayPlay,
            [_, f] if f.atom() == Some(":lands") => Mod::MayPlayLand,
            [_, f] if f.atom() == Some(":free") => Mod::MayPlayFree,
            _ => return err(x, "(may-play [:free | :lands])"),
        },
        //: (cant-have-counters [KIND])
        //: Objects or players: counters can't be put on them (122.1); with KIND, only counters of that kind.
        "cant-have-counters" => {
            Mod::CantHaveCounters(l.get(1).map(|k| atom(k, "a counter kind").map(str::to_string)).transpose()?)
        }
        //: (spend-only-from PRED)
        //: Objects (spells): only mana whose source (106.3) is a permanent matching PRED can be spent to cast
        //: them. In a card's own static ability, not an effect.
        "spend-only-from" => {
            let p = l.get(1).ok_or_else(|| Error { message: "(spend-only-from PRED)".into(), span: x.span() })?;
            Mod::SpendOnlyFrom(super::predicates::source_pred(p, pred(p, cx)?)?)
        }
        //: (toxic-value N)
        //: Objects: a toxic ability's N (702.164a): combat damage a creature deals to a player also gives that
        //: player poison counters equal to the sum of its toxic values (702.164b-c). The keyword `toxic` is
        //: this.
        "toxic-value" => {
            let n = l.get(1).ok_or_else(|| Error { message: "(toxic-value N)".into(), span: x.span() })?;
            let (e, t) = expr(n, cx)?;
            expect(n, t, &[Ty::Int], "a number")?;
            Mod::Toxic(e)
        }
        //: (cant-activate [:non-mana])
        //: Objects: their activated abilities can't be activated; players: they can't activate abilities
        //: (602.5). `:non-mana` leaves mana abilities out of the prohibition.
        "cant-activate" => Mod::CantActivate { non_mana: l.get(1).and_then(Sx::atom) == Some(":non-mana") },
        //: (hexproof [PRED])
        //: Objects or players: they can't be the target of spells or abilities controlled by an opponent of the
        //: object's controller (702.11b), or of the player (702.11c). With PRED, "hexproof from [quality]": only
        //: of spells matching PRED and of abilities whose source matches it (702.11d). On objects write the
        //: keyword, `(keyword hexproof)`, `(keyword hexproof-from PRED)`: it is what "has hexproof" and "loses
        //: hexproof" find (702.11e).
        "hexproof" => match l.get(1) {
            Some(q) => Mod::HexproofFrom(pred(q, cx)?),
            None => Mod::Hexproof,
        },
        //: (indestructible)
        //: Objects: they can't be destroyed, and lethal damage doesn't destroy them (702.12b).
        "indestructible" => Mod::Indestructible,
        //: (cant-be-regenerated)
        //: Objects: they can't be regenerated: a regeneration shield isn't applied to their destruction
        //: (701.19c).
        "cant-be-regenerated" => Mod::CantBeRegenerated,
        //: (cant-be-countered)
        //: Objects (spells and abilities on the stack): they can't be countered (101.2). A spell's own ability
        //: saying so functions on the stack (113.6g): write it in a `(static :zone stack …)`.
        "cant-be-countered" => Mod::CantBeCountered,
        //: (cant-be-countered-by PRED)
        //: Objects (spells and abilities on the stack): they can't be countered by a spell, or by an ability of
        //: a source, matching PRED (101.2).
        //: (cant-be-targeted-by PRED)
        //: Objects: they can't be the target of a spell, or of an ability of a source, matching PRED (101.2);
        //: `(cant-be-targeted-by any)` is shroud (702.18a). `controlled-by` in PRED reads the controller of the
        //: spell or ability (113.8), not of its source ("spells or abilities your opponents control"). On players
        //: too: they can't be the target of such a spell or ability (`cant-be-countered-by` is for spells only).
        "cant-be-countered-by" | "cant-be-targeted-by" => {
            let p = pred(l.get(1).ok_or_else(|| Error { message: format!("({head} PRED)"), span: x.span() })?, cx)?;
            if head == "cant-be-countered-by" { Mod::CantBeCounteredBy(p) } else { Mod::CantBeTargetedBy(p) }
        }
        //: (landwalk SUBTYPE)
        //: Objects: these attackers can't be blocked as long as the defending player controls a land with that
        //: subtype (702.14c), a land type (205.3i; `urzas` for Urza's).
        "landwalk" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(landwalk SUBTYPE)".into(), span: x.span() })?;
            let s = atom(a, "subtype")?.to_lowercase();
            // 702.14c: a land type (a word that is none would match no land).
            if !tcg_ir::LAND_TYPES.contains(&s.as_str()) {
                return err(a, format!("`{s}` is no land type (205.3i, 702.14c)"));
            }
            Mod::Landwalk(s)
        }
        //: (protection PRED)
        //: Objects: protection from what matches PRED (702.16a): they can't be targeted (702.16b), enchanted or
        //: equipped (702.16c) by it, or blocked by it (702.16f), and its damage to them is prevented (702.16e).
        //: On players only `(protection any)` compiles: it is `(protection-from-everything)` (702.16j).
        "protection" => {
            let q = pred(l.get(1).ok_or_else(|| Error { message: "(protection PRED)".into(), span: x.span() })?, cx)?;
            // 702.16: a player's protection is enforced only from everything (702.16j); from a
            // quality it would compile and do nothing (Seht's Tiger, census r3).
            if cx.it == Some(Ty::Player) && q != Pred::Any {
                return err(
                    x,
                    "a player's protection from a quality isn't implemented yet (CR 702.16): only (protection any)",
                );
            }
            // 702.16j: a player's protection from everything (the kernel reads a player's that way).
            if cx.it == Some(Ty::Player) {
                return Ok(Some(Mod::ProtectionFromEverything));
            }
            Mod::Protection(q)
        }
        //: (may-cast :from ZONE [:cost (cost …)] [:additional (cost …)] [:exile] [:as NAME] [:once] [:once-each-turn] [:as-spell PRED] [:transformed])
        //: Objects (cards): the controller of the effect may cast them from ZONE, a hand, a graveyard or exile
        //: (601.3; others are refused, as for `may-play`'s set; the top of a library is `cast-from-top`). With `:cost`, only by
        //: paying it rather than the mana cost (118.9); `:exile` exiles the spell cast this way instead of
        //: putting it anywhere else (flashback, 702.34a); `:as` names that cost for `(cast-via NAME)`. From
        //: exile, unnamed and without `:exile`, it offers every face of the card (712.8b, 716.3, 719.3).
        //: `:once`: one spell ("you may cast a creature spell from your graveyard this turn"): the effect ends as
        //: a card it covers is cast with it. Its set is read as it's used (611.2c). `:as` without `:cost` names
        //: the permission itself ("you may cast this card from your graveyard. If you do, …"), whatever is paid.
        //: `:additional`: a cost paid as well as the mana cost, or whatever is paid instead of it ("by discarding a
        //: card as an additional cost to cast it", 118.8, 601.2f: retrace, jump-start). From a graveyard, a
        //: permission without `:cost`, `:exile` or `:as` that a card gives itself ("you may cast this card")
        //: covers every face it could be cast as; otherwise its front face or its halves only. `:once` is used up
        //: only by a spell cast the way it allows, when no permission without `:once` would allow it too (601.3).
        //: `:once-each-turn`: one spell each turn, for the permission's source ("once each turn, you may cast …";
        //: "once during each of your turns" adds the static's `:if (your-turn)`, 601.3): used up by a spell cast
        //: with it when no other permission would allow that spell. `:as-spell PRED`: "you may cast [PRED] spells from
        //: …" (an Aura or Equipment spell, a creature spell): each way the card could be cast (a face, face down, an
        //: alternative cost) is allowed when the spell it would become matches PRED (601.3e: the back face of a modal
        //: double-faced card, an Adventure, a face-down creature spell); the set is then the cards it may cover,
        //: `(cards-in you graveyard)`. Not with `:as`. `:transformed`: "cast it transformed" (712.8a): a double-faced
        //: card is put on the stack back face up, judged by that face alone (712.8c) with its front face's mana
        //: value (202.3b), and the permanent it becomes enters back face up (712.10: disturb, 702.146a-b). Only
        //: with `:cost`: a nonmodal back face has no mana cost to pay (118.6).
        "may-cast" => {
            let (_, named) = args(&l[1..], &["exile", "once", "once-each-turn", "transformed"]);
            let once = named.contains_key("once");
            let each_turn = named.contains_key("once-each-turn");
            let transformed = named.contains_key("transformed");
            if once && each_turn {
                return err(x, ":once with :once-each-turn: write one");
            }
            if transformed && !named.contains_key("cost") {
                return err(x, ":transformed needs :cost: a back face has no mana cost to pay (118.6)");
            }
            if transformed && (once || named.contains_key("as-spell")) {
                return err(x, ":transformed with :once or :as-spell isn't supported");
            }
            let label =
                named.get("as").copied().flatten().map(|a| atom(a, "a cost name").map(str::to_string)).transpose()?;
            let from = zone(
                named
                    .get("from")
                    .copied()
                    .flatten()
                    .ok_or_else(|| Error { message: ":from ZONE".into(), span: x.span() })?,
            )?;
            let cost = match named.get("cost").copied().flatten() {
                Some(c) => Some(cost(c, cx)?),
                None => None,
            };
            let additional = match named.get("additional").copied().flatten() {
                Some(c) => Some(self::cost(c, cx)?),
                None => None,
            };
            let exile = named.contains_key("exile");
            let as_spell = match named.get("as-spell").copied().flatten() {
                Some(q) => Some(pred(q, cx)?),
                None => None,
            };
            match label {
                Some(_) if once => return err(x, ":once with :as isn't supported"),
                Some(_) if as_spell.is_some() => return err(x, ":as-spell with :as isn't supported"),
                Some(label) => Mod::MayCastNamed { from, cost, exile, label, additional, each_turn, transformed },
                None => Mod::MayCast { from, cost, exile, once, additional, each_turn, as_spell, transformed },
            }
        }
        //: (optional-cost (cost …) :as NAME [:opponent] [:repeatable])
        //: Objects (spells): an additional cost their controller may pay as they cast them (118.8, 601.2b:
        //: buyback, 702.27a); paid, `(cast-via NAME)` holds for the spell. Write it in a `(static :zone stack
        //: (affect this …))`: anywhere else it is refused (601.2b). `:opponent`: an opponent is chosen too (702.174a), read by `cost-opponent`.
        //: `:repeatable`: it may be paid any number of times (squad, 702.157a), read by `times-paid`.
        "optional-cost" => {
            let c = l
                .get(1)
                .ok_or_else(|| Error { message: "(optional-cost (cost …) :as NAME)".into(), span: x.span() })?;
            let (_, named) = args(&l[2..], &["opponent", "repeatable"]);
            let opponent = named.contains_key("opponent");
            let repeatable = named.contains_key("repeatable");
            // (The number announced is which opponent, or how many times.)
            if opponent && repeatable {
                return err(x, ":opponent with :repeatable isn't supported");
            }
            let label = named
                .get("as")
                .copied()
                .flatten()
                .ok_or_else(|| Error { message: "(optional-cost (cost …) :as NAME)".into(), span: x.span() })?;
            Mod::OptionalCost {
                cost: cost(c, cx)?,
                label: atom(label, "a cost name")?.to_string(),
                opponent,
                repeatable,
            }
        }
        _ => return Ok(None),
    }))
}
