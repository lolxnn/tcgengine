//! Modifications (ir-v2 §8): what a continuous effect does to the objects it affects, and colors.

use super::*;

/// The stated color "colorless": no color bit (it overrides the mana cost's colors).
pub(super) const COLORLESS: ColorIndex = 5;

pub(super) fn colors(items: &[Sx]) -> Result<Vec<ColorIndex>, Error> {
    items
        .iter()
        .map(|c| match atom(c, "color")? {
            "white" | "W" => Ok(0),
            "blue" | "U" => Ok(1),
            "black" | "B" => Ok(2),
            "red" | "R" => Ok(3),
            "green" | "G" => Ok(4),
            // 105.2c: colorless, a stated color that is no color (devoid, 702.114a).
            "colorless" => Ok(COLORLESS),
            _ => err(c, "a color: white blue black red green"),
        })
        .collect()
}

/// ir-v2 §8.2, §8.4
pub(super) fn modification(x: &Sx, cx: &mut Cx) -> Result<Mod, Error> {
    let l = list(x, "a modification")?;
    let head = x.head().unwrap_or("");
    let num = |i: usize, cx: &mut Cx| -> Result<Expr, Error> {
        let a = l.get(i).ok_or_else(|| Error { message: format!("({head} P T)"), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, &[Ty::Int], "a number")?;
        Ok(e)
    };
    let types = |items: &[Sx]| -> Result<Vec<CardType>, Error> {
        items
            .iter()
            .map(|t| {
                CardType::parse(atom(t, "card type")?)
                    .ok_or_else(|| Error { message: "unknown card type".into(), span: t.span() })
            })
            .collect()
    };
    let words = |items: &[Sx]| -> Result<Vec<String>, Error> {
        items.iter().map(|t| atom(t, "subtype").map(str::to_lowercase)).collect()
    };
    Ok(match head {
        "copy-of" => {
            let a = l
                .get(1)
                .ok_or_else(|| Error { message: "(copy-of OBJECT [:except MOD…])".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object], "an object")?;
            let except = match l.get(2).and_then(Sx::atom) {
                Some(":except") => l[3..].iter().map(|m| modification(m, cx)).collect::<Result<Vec<_>, _>>()?,
                _ => Vec::new(),
            };
            // 707.9b: the exceptions the copy effect applies; any other was once compiled and
            // silently dropped (Voq's menace, found by XMage).
            for (m, src) in except.iter().zip(l.get(3..).unwrap_or(&[])) {
                let ok = match m {
                    Mod::AddSubtypes(_) | Mod::AddTypes(_) | Mod::RemoveSupertypes(_) | Mod::GrantOwn(_) => true,
                    Mod::SetBasePt(Expr::Int(_), Expr::Int(_)) => true,
                    Mod::AddAbility(a) => match a.as_ref() {
                        Ability::Keyword(_, es) => es
                            .iter()
                            .all(|e| matches!(e, Expr::Int(_) | Expr::Mana(_) | Expr::PredLit(_) | Expr::CostLit(_))),
                        _ => false,
                    },
                    _ => false,
                };
                if !ok {
                    return err(src, "this exception isn't supported by copy-of (707.9b)");
                }
            }
            Mod::CopyOf(e, except)
        }
        "grant-own" => {
            let n =
                atom(l.get(1).ok_or_else(|| Error { message: "(grant-own NAME)".into(), span: x.span() })?, "name")?;
            Mod::GrantOwn(
                *cx.hidden
                    .get(n)
                    .ok_or_else(|| Error { message: format!("no hidden ability `{n}`"), span: x.span() })?,
            )
        }
        "control" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(control PLAYER)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player], "a player")?;
            Mod::Control(e)
        }
        "set-types" => Mod::SetTypes(types(&l[1..])?),
        "add-types" => Mod::AddTypes(types(&l[1..])?),
        "all-creature-types" => Mod::AllCreatureTypes,
        "no-creature-types" => Mod::NoCreatureTypes,
        "remove-supertypes" => Mod::RemoveSupertypes(
            l[1..]
                .iter()
                .map(|t| {
                    Supertype::parse(atom(t, "supertype")?)
                        .ok_or_else(|| Error { message: "unknown supertype".into(), span: t.span() })
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        "set-subtypes" => Mod::SetSubtypes(words(&l[1..])?),
        "add-subtypes" => Mod::AddSubtypes(words(&l[1..])?),
        "set-colors" => Mod::SetColors(colors(&l[1..])?),
        "add-colors" => Mod::AddColors(colors(&l[1..])?),
        "add-ability" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(add-ability ABILITY)".into(), span: x.span() })?;
            if a.head() == Some("keyword") {
                // A keyword with its arguments, evaluated in this scope.
                let k = list(a, "(keyword NAME ARG…)")?;
                let name = atom(k.get(1).unwrap_or(a), "keyword")?;
                if !cx.prelude.is_keyword(name) {
                    return err(a, format!("unknown keyword `{name}`"));
                }
                let want = cx.prelude.keyword_params(name);
                if want.len() != k.len() - 2 {
                    return err(a, format!("keyword `{name}` takes {} argument(s)", want.len()));
                }
                let mut args = Vec::new();
                for (e, t) in k[2..].iter().zip(want) {
                    args.push(super::keyword_arg(e, t, cx)?);
                }
                Mod::AddAbility(Box::new(Ability::Keyword(name.to_string(), args)))
            } else {
                // An inline quoted ability: hoisted into a definition of this card, closed
                // over `granter` (this effect's source) and every binding in scope, which
                // become its parameters (docs/architectures/granting-abilities.md).
                let mut params: Vec<(String, Ty)> = vec![("granter".to_string(), Ty::Object)];
                let mut args: Vec<Expr> = vec![Expr::This];
                let mut seen: Vec<&str> = Vec::new();
                for (n, bnd, t) in cx.names.iter().rev() {
                    if n == "granter" || seen.contains(&n.as_str()) {
                        continue;
                    }
                    seen.push(n);
                    params.push((n.clone(), *t));
                    args.push(Expr::Var(*bnd));
                }
                let def = ability_params(a, cx.prelude, &cx.hidden, &params)?
                    .ok_or_else(|| Error { message: "an ability".into(), span: a.span() })?;
                let index = HOIST.with(|h| {
                    let mut h = h.borrow_mut();
                    let top = h.last_mut()?;
                    top.1.push(def);
                    Some(top.0 + top.1.len() as u16 - 1)
                });
                let index = index
                    .ok_or_else(|| Error { message: "an inline ability outside a card".into(), span: a.span() })?;
                Mod::Grant { index, args }
            }
        }
        "lose-ability" => Mod::LoseAbility(
            atom(
                l.get(1).ok_or_else(|| Error { message: "(lose-ability KEYWORD)".into(), span: x.span() })?,
                "keyword",
            )?
            .into(),
        ),
        "lose-all-abilities" => Mod::LoseAllAbilities,
        "set-base-pt" => Mod::SetBasePt(num(1, cx)?, num(2, cx)?),
        "modify-pt" => Mod::ModifyPt(num(1, cx)?, num(2, cx)?),
        "switch-pt" => Mod::SwitchPt,
        "set-base-toughness" => Mod::SetBaseToughness(num(1, cx)?),
        // `(cant-attack :defender)`: the restriction defender imposes (702.3b).
        // `(cant-attack :unless d COND)`: only a defending player `d` for whom COND holds (508.1c).
        "cant-attack" => match l.get(1).and_then(Sx::atom) {
            None => Mod::CantAttack,
            Some(":defender") => Mod::CantAttackDefender,
            Some(":unless") => {
                let [_, _, n, c] = l else { return err(x, "(cant-attack :unless NAME CONDITION)") };
                cx.scoped(|cx| {
                    let bind = cx.bind(atom(n, "name")?, Ty::Player, BindKind::Result);
                    let (cond, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Bool], "a condition")?;
                    Ok(Mod::CantAttackUnless { bind, cond })
                })?
            }
            Some(_) => return err(&l[1], "(cant-attack [:defender | :unless NAME CONDITION])"),
        },
        "attacks-despite-defender" => Mod::AttacksDespiteDefender,
        "assign-as-though-unblocked" => Mod::AssignAsThoughUnblocked,
        "untaps-during-others-untap-steps" => Mod::UntapsDuringOthersUntapSteps,
        "may-play" => Mod::MayPlay,
        // (attack-tax PLAYER (cost …)): 508.1h, per creature attacking PLAYER.
        "attack-tax" => {
            let [_, p, c] = l else { return err(x, "(attack-tax PLAYER (cost …))") };
            let (player, t) = expr(p, cx)?;
            expect(p, t, &[Ty::Player], "a player")?;
            Mod::AttackTax { player, cost: cost(c, cx)? }
        }
        // (cant-have-counters [KIND])
        "cant-have-counters" => {
            Mod::CantHaveCounters(l.get(1).map(|k| atom(k, "a counter kind").map(str::to_string)).transpose()?)
        }
        "spend-only-from" => Mod::SpendOnlyFrom(pred(
            l.get(1).ok_or_else(|| Error { message: "(spend-only-from PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "flash-for" => Mod::FlashFor(pred(
            l.get(1).ok_or_else(|| Error { message: "(flash-for PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "cant-block" => Mod::CantBlock,
        "block-additional" => Mod::BlockAdditional(match l.get(1) {
            None => Expr::Int(1),
            Some(n) => {
                let (e, t) = expr(n, cx)?;
                expect(n, t, &[Ty::Int], "a number")?;
                e
            }
        }),
        "block-restriction" => Mod::BlockRestriction(pred(
            l.get(1).ok_or_else(|| Error { message: "(block-restriction PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "cant-cast" => Mod::CantCast(pred_opt(l.get(1), cx)?),
        "cant-activate" => Mod::CantActivate { non_mana: l.get(1).and_then(Sx::atom) == Some(":non-mana") },
        "no-max-hand-size" => Mod::NoMaxHandSize,
        "cant-search" => Mod::CantSearch,
        "hexproof" => Mod::Hexproof,
        "indestructible" => Mod::Indestructible,
        "unblockable" => Mod::Unblockable,
        "cant-be-regenerated" => Mod::CantBeRegenerated,
        "cant-be-countered" => Mod::CantBeCountered,
        "cant-sacrifice-for-costs" => Mod::CantSacrificeForCosts(pred(
            l.get(1).ok_or_else(|| Error { message: "(cant-sacrifice-for-costs PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "cant-be-countered-by" | "cant-be-targeted-by" => {
            let p = pred(l.get(1).ok_or_else(|| Error { message: format!("({head} PRED)"), span: x.span() })?, cx)?;
            if head == "cant-be-countered-by" { Mod::CantBeCounteredBy(p) } else { Mod::CantBeTargetedBy(p) }
        }
        "landwalk" => Mod::Landwalk(
            atom(l.get(1).ok_or_else(|| Error { message: "(landwalk SUBTYPE)".into(), span: x.span() })?, "subtype")?
                .to_lowercase(),
        ),
        "can-block-only" => Mod::CanBlockOnly(pred(
            l.get(1).ok_or_else(|| Error { message: "(can-block-only PRED)".into(), span: x.span() })?,
            cx,
        )?),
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
            Mod::Protection(q)
        }
        "extra-land-drops" => Mod::ExtraLandDrops(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(extra-land-drops N)".into(), span: x.span() })?,
        ),
        "lure" => Mod::MustBeBlockedByAll,
        // 509.1c: "must be blocked if able".
        "must-be-blocked" => Mod::MustBeBlocked,
        "cda-pt" => Mod::CdaPt(num(1, cx)?, num(2, cx)?),
        "add-subtype-value" => Mod::AddSubtypeValue(num(1, cx)?),
        // (must-attack [OBJECT|PLAYER]): without an argument, any player or planeswalker.
        "must-attack" => match l.get(1) {
            None => Mod::MustAttack(None),
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Object, Ty::Player], "an object or a player")?;
                Mod::MustAttack(Some(e))
            }
        },
        // (goaded PLAYERS) (701.15b): written by the prelude's (goad X).
        "goaded" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(goaded PLAYERS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "the goading player")?;
            Mod::Goaded(e)
        }
        // (activated-abilities-of OBJECTS) (613.1f): Necrotic Ooze.
        // (abilities-of OBJECTS [:kind activated|triggered|static|all]): a grant by query;
        // (activated-abilities-of OBJECTS) is :kind activated.
        "abilities-of" | "activated-abilities-of" => {
            let a = l.get(1).ok_or_else(|| Error { message: format!("({head} OBJECTS)"), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
            let (_, named) = args(&l[2..], &[]);
            let kind = match (head, named.get("kind").copied().flatten().and_then(Sx::atom)) {
                ("activated-abilities-of", _) | (_, Some("activated")) => AbilityKind::Activated,
                (_, Some("triggered")) => AbilityKind::Triggered,
                (_, Some("static")) => AbilityKind::Static,
                (_, Some("all") | None) => AbilityKind::All,
                (_, Some(_)) => return err(x, ":kind activated|triggered|static|all"),
            };
            Mod::AbilitiesOf { from: e, kind }
        }
        // (must-block ATTACKER) (509.1c)
        "must-block" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(must-block ATTACKER)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object, Ty::Objects], "an attacker")?;
            Mod::MustBlock(e)
        }
        "play-from-top" => Mod::PlayFromTop(pred_opt(l.get(1), cx)?),
        // (may-cast :from ZONE [:cost (cost …)] [:exile]): 601.3, a casting permission.
        "may-cast" => {
            let (_, named) = args(&l[1..], &["exile"]);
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
            match label {
                Some(label) => Mod::MayCastNamed { from, cost, exile: named.contains_key("exile"), label },
                None => Mod::MayCast { from, cost, exile: named.contains_key("exile") },
            }
        }
        // (optional-cost (cost …) :as NAME): 601.2b, an optional additional cost of this spell.
        "optional-cost" => {
            let c = l
                .get(1)
                .ok_or_else(|| Error { message: "(optional-cost (cost …) :as NAME)".into(), span: x.span() })?;
            let (_, named) = args(&l[2..], &[]);
            let label = named
                .get("as")
                .copied()
                .flatten()
                .ok_or_else(|| Error { message: "(optional-cost (cost …) :as NAME)".into(), span: x.span() })?;
            Mod::OptionalCost { cost: cost(c, cx)?, label: atom(label, "a cost name")?.to_string() }
        }
        // (alternative-cost SPELLS (cost …)): 118.9.
        "alternative-cost" => {
            let p = l
                .get(1)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            let c = l
                .get(2)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            // (alternative-cost PRED (cost …) :as NAME): a named alternative cost (118.9).
            match (l.get(3).and_then(Sx::atom), l.get(4).and_then(Sx::atom)) {
                (Some(":as"), Some(name)) => {
                    Mod::AltCostNamed { spells: pred(p, cx)?, cost: cost(c, cx)?, label: name.to_string() }
                }
                (None, _) => Mod::AltCost { spells: pred(p, cx)?, cost: cost(c, cx)? },
                _ => return err(x, "(alternative-cost PRED (cost …) [:as NAME])"),
            }
        }
        "min-blockers" => Mod::MinBlockers(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(min-blockers N)".into(), span: x.span() })?,
        ),
        "life-cant-change" => Mod::LifeCantChange,
        "cant-pay-life-for-costs" => Mod::CantPayLifeForCosts,
        "cant-gain-life" => Mod::CantGainLife,
        "damage-cant-be-prevented" => Mod::DamageCantBePrevented,
        "protection-from-everything" => Mod::ProtectionFromEverything,
        other => return err(x, format!("unknown modification `{other}`")),
    })
}
