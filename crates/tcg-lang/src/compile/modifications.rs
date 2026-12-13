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
    super::signature::check("modifications", x)?;
    let head = x.head().unwrap_or("");
    // The rules only about players (their doc lines begin "Players:" and say nothing of objects)
    // apply to no object.
    const PLAYERS_ONLY: [&str; 23] = [
        "alternative-cost",
        "ascends",
        "cant-cast",
        "cant-gain-life",
        "cant-pay-life-for-costs",
        "cant-play-lands",
        "cant-sacrifice-for-costs",
        "cant-search",
        "cast-from-top",
        "damage-cant-be-prevented",
        "extra-land-drops",
        "extra-vote",
        "flash-for",
        "keep-mana",
        "lands-from-top",
        "life-cant-change",
        "look-at-top",
        "no-max-hand-size",
        "play-from-top",
        "protection-from-everything",
        "repeat-action",
        "reveal-top",
        "skip-step",
    ];
    if cx.it == Some(Ty::Object) && PLAYERS_ONLY.contains(&head) {
        return err(x, format!("`{head}` is a rule about players: on objects it is never read"));
    }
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
        //: (copy-of OBJECT [:except MOD…])
        //: Objects: each becomes a copy of OBJECT, taking its copiable values (707.2), in layer 1 (613.1a). The
        //: exceptions become part of the copiable values (707.9b): only add-types, add-subtypes, remove-
        //: supertypes, grant-own, set-base-pt with literal numbers, and add-ability of a keyword with literal
        //: arguments.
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
                    Mod::AddSubtypes(_)
                    | Mod::AddTypes(_)
                    | Mod::RemoveSupertypes(_)
                    | Mod::GrantOwn(_)
                    | Mod::NoManaCost => true,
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
        //: (copy-enters-with KIND N [:if PRED])
        //: Objects: in the same `affect` as a `copy-of`, in an `as-enters` program: "except it enters with N
        //: additional KIND counters on it" (707.9e): an additional effect, not part of the copiable values.
        //: It happens only if that copy effect is the last one applied as the object enters. `:if`: only if
        //: the copy matches PRED (707.9f). N is fixed as the copy effect begins. In a static it is refused.
        "copy-enters-with" => {
            let (k, n, p) = match l {
                [_, k, n] => (k, n, None),
                [_, k, n, f, p] if f.atom() == Some(":if") => (k, n, Some(p)),
                _ => return err(x, "(copy-enters-with KIND N [:if PRED])"),
            };
            super::counter_kind_supported(k)?;
            let kind = atom(k, "counter kind")?.to_string();
            let (n, t) = expr(n, cx)?;
            expect(&l[2], t, &[Ty::Int], "a number")?;
            Mod::CopyEntersWith(kind, n, p.map(|p| pred(p, cx)).transpose()?)
        }
        //: (no-mana-cost)
        //: A copy's exception only (`copy-of :except`, `create-token-copy :except`): it has no mana cost, so its
        //: mana value is 0 (707.9b, 202.3a; embalm, eternalize). In an `affect` it is refused.
        "no-mana-cost" => Mod::NoManaCost,
        //: (grant-own ABILITY-NAME)
        //: Objects: each gains the ability this card declares as `(hidden ABILITY-NAME …)`, in layer 6 (613.1f).
        "grant-own" => {
            let n =
                atom(l.get(1).ok_or_else(|| Error { message: "(grant-own NAME)".into(), span: x.span() })?, "name")?;
            Mod::GrantOwn(
                *cx.hidden
                    .get(n)
                    .ok_or_else(|| Error { message: format!("no hidden ability `{n}`"), span: x.span() })?,
            )
        }
        //: (control PLAYER)
        //: Objects: PLAYER controls them, in layer 2 (613.1b). Not spells (`(spells …)`, refused): a spell's
        //: controller is who cast it (112.2).
        "control" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(control PLAYER)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player], "a player")?;
            Mod::Control(e)
        }
        //: (set-types TYPE…)
        //: Objects: their card types become these, replacing the others; instant and sorcery are kept (205.1a).
        //: Layer 4 (613.1d).
        "set-types" => Mod::SetTypes(types(&l[1..])?),
        //: (remove-types TYPE…)
        //: Objects: they lose these card types ("isn't a creature"), keeping their others; the subtypes of a
        //: type lost go with it unless a remaining type shares them (205.1a). Layer 4 (613.1d).
        "remove-types" => Mod::RemoveTypes(types(&l[1..])?),
        //: (add-types TYPE…)
        //: Objects: they are these card types in addition to their other types (205.1b). Layer 4 (613.1d).
        "add-types" => Mod::AddTypes(types(&l[1..])?),
        //: (all-creature-types)
        //: Objects: they are every creature type (205.3m), in addition to their other subtypes. Layer 4
        //: (613.1d).
        "all-creature-types" => Mod::AllCreatureTypes,
        //: (no-creature-types)
        //: Objects: they lose all creature types (205.3m); their other subtypes stay. Layer 4 (613.1d).
        "no-creature-types" => Mod::NoCreatureTypes,
        //: (remove-supertypes SUPERTYPE…)
        //: Objects: they lose these supertypes ("except it isn't legendary"). Layer 4 (613.1d).
        "remove-supertypes" => Mod::RemoveSupertypes(
            l[1..]
                .iter()
                .map(|t| {
                    Supertype::parse(atom(t, "supertype")?)
                        .ok_or_else(|| Error { message: "unknown supertype".into(), span: t.span() })
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        //: (add-supertypes SUPERTYPE…)
        //: Objects: they have these supertypes in addition to their others (205.4b). Layer 4 (613.1d).
        "add-supertypes" => Mod::AddSupertypes(
            l[1..]
                .iter()
                .map(|t| {
                    Supertype::parse(atom(t, "supertype")?)
                        .ok_or_else(|| Error { message: "unknown supertype".into(), span: t.span() })
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        //: (set-subtypes SUBTYPE…)
        //: Objects: these subtypes replace the ones they have of the same set (creature types, land types, …;
        //: 205.1a). A land given a basic land type also loses the abilities it had (305.7). Layer 4 (613.1d).
        "set-subtypes" => Mod::SetSubtypes(words(&l[1..])?),
        //: (add-subtypes SUBTYPE…)
        //: Objects: they have these subtypes in addition to their other subtypes (205.1b). Layer 4 (613.1d).
        "add-subtypes" => Mod::AddSubtypes(words(&l[1..])?),
        //: (set-colors COLOR…)
        //: Objects: their colors become these, replacing the others (105.3); `colorless` alone makes them
        //: colorless (105.2c). Layer 5 (613.1e).
        "set-colors" => Mod::SetColors(colors(&l[1..])?),
        //: (add-colors COLOR…)
        //: Objects: they are these colors in addition to their other colors (105.3). Layer 5 (613.1e).
        "add-colors" => Mod::AddColors(colors(&l[1..])?),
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
        //: (add-ability (keyword NAME ARG…) | ABILITY)
        //: Objects: they gain the keyword with those arguments, or the ability written inline (activated,
        //: triggered, static…), which may use `granter` (this effect's source) and every name in scope. Layer 6
        //: (613.1f).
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
                let (def, read) = ability_captures(a, cx.prelude, &cx.hidden, &params)?;
                let def = def.ok_or_else(|| Error { message: "an ability".into(), span: a.span() })?;
                for (arg, read) in args.iter().zip(read) {
                    if let (Expr::Var(b), true) = (arg, read) {
                        cx.mark_read(*b);
                    }
                }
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
        //: (lose-ability KEYWORD)
        //: Objects: they lose that keyword ability, every instance of it. Layer 6 (613.1f). KEYWORD is a keyword's
        //: name (a prelude keyword or an intrinsic one); anything else is refused, since it would remove nothing.
        "lose-ability" => {
            let [_, k] = l else { return err(x, "(lose-ability KEYWORD)") };
            let name = atom(k, "keyword")?;
            if !cx.prelude.is_keyword(name) {
                return err(k, format!("(lose-ability KEYWORD): `{name}` is not a keyword"));
            }
            Mod::LoseAbility(name.into())
        }
        //: (cant-have KEYWORD)
        //: Objects: they can't have that keyword ability (113.11): they lose every instance of it, and no effect or
        //: keyword counter can add it, whatever its timestamp ("creatures your opponents control lose flying and
        //: can't have or gain flying"). Layer 6 (613.1f).
        "cant-have" => {
            let [_, k] = l else { return err(x, "(cant-have KEYWORD)") };
            let name = atom(k, "keyword")?;
            if !cx.prelude.is_keyword(name) {
                return err(k, format!("(cant-have KEYWORD): `{name}` is not a keyword"));
            }
            Mod::CantHave(name.into())
        }
        //: (lose-all-abilities)
        //: Objects: they lose all abilities they have so far in layer 6 (613.1f); one granted by a later effect
        //: stays.
        "lose-all-abilities" => Mod::LoseAllAbilities,
        //: (set-base-pt P T)
        //: Objects: their base power and toughness become P and T, numbers that may refer to the object as
        //: `it`. Layer 7b (613.4b).
        "set-base-pt" => Mod::SetBasePt(num(1, cx)?, num(2, cx)?),
        //: (modify-pt P T)
        //: Objects: they get +P/+T; negative numbers for -P/-T. Layer 7c (613.4c).
        "modify-pt" => Mod::ModifyPt(num(1, cx)?, num(2, cx)?),
        //: (switch-pt)
        //: Objects: their power and toughness are switched. Layer 7d (613.4d).
        "switch-pt" => Mod::SwitchPt,
        //: (set-base-toughness T)
        //: Objects: their base toughness becomes T, the power unchanged: the toughness side of an exchange with
        //: another number (701.12g). Layer 7b (613.4b).
        "set-base-toughness" => Mod::SetBaseToughness(num(1, cx)?),
        //: (set-base-power P)
        //: Objects: their base power becomes P, the toughness unchanged ("this creature's base power becomes
        //: …", 208.4a). Layer 7b (613.4b).
        "set-base-power" => Mod::SetBasePower(num(1, cx)?),
        //: (cant-attack [:defender | :unless NAME CONDITION])
        //: Objects: these creatures can't attack (508.1c). `:defender` is the restriction of defender (702.3b),
        //: which `attacks-despite-defender` lifts. `:unless` forbids attacking a player, or a planeswalker they
        //: control, for whom CONDITION, with NAME bound to that player, is false.
        "cant-attack" => match l.get(1).and_then(Sx::atom) {
            None => Mod::CantAttack,
            Some(":defender") => Mod::CantAttackDefender,
            Some(":unless") => {
                let [_, _, n, c] = l else { return err(x, "(cant-attack :unless NAME CONDITION)") };
                cx.scoped(|cx| {
                    let bind = cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?;
                    let (cond, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Bool], "a condition")?;
                    Ok(Mod::CantAttackUnless { bind, cond })
                })?
            }
            Some(_) => return err(&l[1], "(cant-attack [:defender | :unless NAME CONDITION])"),
        },
        //: (attacks-despite-defender)
        //: Objects: they can attack as though they didn't have defender: it lifts `(cant-attack :defender)`
        //: (702.3b), no other restriction.
        "attacks-despite-defender" => Mod::AttacksDespiteDefender,
        //: (assign-as-though-unblocked)
        //: Objects: when one of these attackers is blocked, its controller may have it assign its combat damage
        //: as though it weren't blocked, to what it attacks (510.1b) instead of to its blockers (510.1c).
        "assign-as-though-unblocked" => Mod::AssignAsThoughUnblocked,
        //: (damage-by-toughness)
        //: Objects: each of these creatures assigns combat damage equal to its toughness rather than its power
        //: (an exception to 510.1a). Its power doesn't change, and other damage it deals isn't affected.
        "damage-by-toughness" => Mod::DamageByToughness,
        //: (may-exert-as-attacks)
        //: Objects: "you may exert this creature as it attacks" (701.43d): an optional cost to attack, its
        //: controller asked as it is declared an attacker (508.1g) and the exert paid with the other costs to
        //: attack (508.1h-j). "When you do" is `(triggered (performs x (is this) :action exert) …)`, linked to
        //: it (607.2h): a card with this has no other way to exert itself. "If this creature hasn't been
        //: exerted this turn, you may …" is a `:if` on its static.
        "may-exert-as-attacks" => Mod::MayExertAsAttacks,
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
        //: (attack-tax PLAYER (cost …) [:player-only])
        //: Objects: each of these creatures can't attack PLAYER, or a planeswalker they control, unless its
        //: controller pays the cost; it is added to the total cost to attack (508.1h), and no requirement
        //: forces paying it (508.1d). `:player-only`: attacking that player only, not their planeswalkers
        //: ("creatures can't attack you unless …").
        "attack-tax" => {
            const USAGE: &str = "(attack-tax PLAYER (cost …) [:player-only])";
            let (p, c, player_only) = match l {
                [_, p, c] => (p, c, false),
                [_, p, c, o] if o.atom() == Some(":player-only") => (p, c, true),
                _ => return err(x, USAGE),
            };
            let (player, t) = expr(p, cx)?;
            expect(p, t, &[Ty::Player], "a player")?;
            Mod::AttackTax { player, cost: cost(c, cx)?, player_only }
        }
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
        //: (spend-mana-as any-color|any-type [PRED])
        //: Players: they may spend mana as though it were mana of any color (of any type: {C} too) to pay
        //: for what matches PRED: a spell they cast, or an ability whose source it is (tell them apart
        //: with `spell`); left out, for any cost (609.4b). Objects: the effect's controller may, to cast
        //: that card from where it is, or to activate that permanent's abilities. It changes neither
        //: the cost nor what mana was spent.
        "spend-mana-as" => Mod::SpendManaAs {
            any_type: match l.get(1).map(|k| atom(k, "any-color or any-type")).transpose()? {
                Some("any-color") => false,
                Some("any-type") => true,
                _ => return err(x, "(spend-mana-as any-color|any-type [PRED])"),
            },
            what: match l {
                [_, _] => Pred::Any,
                [_, _, p] => pred(p, cx)?,
                _ => return err(x, "(spend-mana-as any-color|any-type [PRED])"),
            },
        },
        //: (flash-for PRED)
        //: Players: they may cast spells matching PRED as though those spells had flash (601.3b).
        "flash-for" => Mod::FlashFor(pred(
            l.get(1).ok_or_else(|| Error { message: "(flash-for PRED)".into(), span: x.span() })?,
            cx,
        )?),
        //: (cant-block)
        //: Objects: these creatures can't block (509.1b).
        "cant-block" => Mod::CantBlock,
        //: (block-additional [N])
        //: Objects: each can block N more creatures each combat than the one it normally can (509.1a); N is a
        //: number, 1 if omitted, and several of these add up.
        "block-additional" => Mod::BlockAdditional(match l.get(1) {
            None => Expr::Int(1),
            Some(n) => {
                let (e, t) = expr(n, cx)?;
                expect(n, t, &[Ty::Int], "a number")?;
                e
            }
        }),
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
        //: (block-restriction PRED)
        //: Objects: these attackers can't be blocked except by creatures matching PRED (509.1b); flying is `(or
        //: (has flying) (has reach))` (702.9b). In PRED, `it` is the attacker: `(not (power > (power it)))`.
        "block-restriction" => Mod::BlockRestriction(pred(
            l.get(1).ok_or_else(|| Error { message: "(block-restriction PRED)".into(), span: x.span() })?,
            cx,
        )?),
        //: (cant-cast [PRED] [:more-than N])
        //: Players: they can't cast spells matching PRED (601.3, 101.2); any spell if PRED is omitted.
        //: `:more-than N`: "can't cast more than N [PRED] spells each turn": each of them can't once they have
        //: cast N spells matching PRED this turn, each judged as it was cast (608.2i); "each player who has
        //: cast a nonartifact spell this turn can't cast additional nonartifact spells" is
        //: `(cant-cast (not artifact) :more-than 1)`.
        "cant-cast" => {
            let usage = "(cant-cast [PRED] [:more-than N])";
            let (p, rest) = match l.get(1) {
                Some(a) if a.atom().is_some_and(|s| s.starts_with(':')) => (None, &l[1..]),
                p => (p, l.get(2..).unwrap_or(&[])),
            };
            let pred = pred_opt(p, cx)?;
            match rest {
                [] => Mod::CantCast(pred),
                [k, n] if k.atom() == Some(":more-than") => {
                    let more_than = n
                        .atom()
                        .and_then(|a| a.parse::<u32>().ok())
                        .ok_or_else(|| Error { message: ":more-than takes a number".into(), span: n.span() })?;
                    Mod::CantCastMore { pred, more_than }
                }
                _ => return err(x, usage),
            }
        }
        //: (cant-play-lands [PRED])
        //: Players: they can't play lands (305.1, 101.2), or only those matching PRED, judged where the card is:
        //: "can't play land cards from graveyards" is `(cant-play-lands (in-zone graveyard))`. A land put onto
        //: the battlefield by an effect isn't played (305.4).
        "cant-play-lands" => match l {
            [_] | [_, _] => Mod::CantPlayLands(pred_opt(l.get(1), cx)?),
            _ => return err(x, "(cant-play-lands [PRED])"),
        },
        //: (skip-step untap|upkeep|draw)
        //: Players: they skip that step of their turns (614.10): the turn goes on as though it didn't exist
        //: (500.11). "Skip your draw step" is a static of it on `you`; "skip your draw step this turn", an
        //: `(effect :end-of-turn …)`. Judged as the step would begin. "Your next untap step" isn't this.
        "skip-step" => {
            let [_, s] = l else { return err(x, "(skip-step untap|upkeep|draw)") };
            match super::expressions::step_named(s)? {
                n @ (StepName::Untap | StepName::Upkeep | StepName::Draw) => Mod::SkipStep(n),
                _ => return err(s, "only untap, upkeep or draw can be skipped with `skip-step`"),
            }
        }
        //: (extra-vote N [:optional])
        //: Players: while voting they get N additional votes, cast at the same time as their vote (701.38d);
        //: `:optional`: they may cast them ("you may vote an additional time"). N a literal number.
        "extra-vote" => {
            let (n, optional) = match l {
                [_, n] => (n, false),
                [_, n, o] if o.atom() == Some(":optional") => (n, true),
                _ => return err(x, "(extra-vote N [:optional])"),
            };
            let n = n.atom().and_then(|a| a.parse().ok()).ok_or_else(|| Error {
                message: "(extra-vote N [:optional]): N a literal number".into(),
                span: n.span(),
            })?;
            Mod::ExtraVote { n, optional }
        }
        //: (cant-activate [:non-mana])
        //: Objects: their activated abilities can't be activated; players: they can't activate abilities
        //: (602.5). `:non-mana` leaves mana abilities out of the prohibition.
        "cant-activate" => Mod::CantActivate { non_mana: l.get(1).and_then(Sx::atom) == Some(":non-mana") },
        //: (no-max-hand-size)
        //: Players: they have no maximum hand size, so they discard nothing in their cleanup step (402.2).
        "no-max-hand-size" => Mod::NoMaxHandSize,
        //: (keep-mana [COLOR])
        //: Players: they don't lose unspent mana, or unspent mana of that color, as steps and phases end (an
        //: exception to 106.4, 500.5). One effect's own mana only: `add-mana`'s `:until`.
        "keep-mana" => match l.get(1..).unwrap_or(&[]) {
            [] => Mod::KeepMana(None),
            [c] => match colors(core::slice::from_ref(c))?[..] {
                [k] if k != COLORLESS => Mod::KeepMana(Some(k)),
                _ => return err(c, "a color: white blue black red green"),
            },
            _ => return err(x, "(keep-mana [COLOR])"),
        },
        //: (max-hand-size N [:change])
        //: Players: their maximum hand size is N, which they discard down to in their cleanup step (402.2,
        //: 514.1); `:change`: it changes by N instead ("is reduced by seven" is `-7`). Several apply in
        //: timestamp order (613.11), starting from seven; `no-max-hand-size` overrides them all.
        "max-hand-size" => {
            let (n, change) = match l {
                [_, n] => (n, false),
                [_, n, c] if c.atom() == Some(":change") => (n, true),
                _ => return err(x, "(max-hand-size N [:change])"),
            };
            let (e, t) = expr(n, cx)?;
            expect(n, t, &[Ty::Int], "a number")?;
            Mod::MaxHandSize(e, change)
        }
        //: (ascends)
        //: Players: any time they control ten or more permanents, they get the city's blessing (702.131b).
        "ascends" => Mod::Ascends,
        //: (look-at-top)
        //: Players: they may look at the top card of their library any time (401.5).
        "look-at-top" => Mod::LookAtTop,
        //: (reveal-top)
        //: Players: they play with the top card of their library revealed (401.5).
        "reveal-top" => Mod::RevealTop,
        //: (lands-from-top)
        //: Players: they may play lands from the top of their library (305.1, 401.5).
        "lands-from-top" => Mod::LandsFromTop,
        //: (cant-search)
        //: Players: they can't search libraries (701.23); `(can-search)` leaves them out.
        "cant-search" => Mod::CantSearch,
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
        //: (unblockable)
        //: Objects: these attackers can't be blocked (509.1b).
        "unblockable" => Mod::Unblockable,
        //: (cant-be-regenerated)
        //: Objects: they can't be regenerated: a regeneration shield isn't applied to their destruction
        //: (701.19c).
        "cant-be-regenerated" => Mod::CantBeRegenerated,
        //: (cant-be-countered)
        //: Objects (spells and abilities on the stack): they can't be countered (101.2). A spell's own ability
        //: saying so functions on the stack (113.6g): write it in a `(static :zone stack …)`.
        "cant-be-countered" => Mod::CantBeCountered,
        //: (cant-sacrifice-for-costs PRED)
        //: Players: they can't sacrifice permanents matching PRED to pay the cost of casting a spell or
        //: activating an ability, a mana ability's included (118.3). Sacrificing them for an effect is still
        //: allowed, a cost paid as a spell or ability resolves too ("unless", "you may", 118.12), and so is a
        //: special action's cost (116.1).
        "cant-sacrifice-for-costs" => Mod::CantSacrificeForCosts(pred(
            l.get(1).ok_or_else(|| Error { message: "(cant-sacrifice-for-costs PRED)".into(), span: x.span() })?,
            cx,
        )?),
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
        //: (can-block-only PRED)
        //: Objects: these creatures can block only attackers matching PRED (509.1b).
        "can-block-only" => Mod::CanBlockOnly(pred(
            l.get(1).ok_or_else(|| Error { message: "(can-block-only PRED)".into(), span: x.span() })?,
            cx,
        )?),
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
                return Ok(Mod::ProtectionFromEverything);
            }
            Mod::Protection(q)
        }
        //: (extra-land-drops N)
        //: Players: they may play N additional lands on each of their turns, N a literal number (305.2);
        //: several of these add up.
        "extra-land-drops" => Mod::ExtraLandDrops(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(extra-land-drops N)".into(), span: x.span() })?,
        ),
        //: (repeat-action ACTION N)
        //: Players: if they would take the keyword action, they take it N times instead, N a literal number
        //: (614.1a); several of these multiply. Read by the actions whose definition says so (proliferate).
        "repeat-action" => {
            const ACTIONS: [&str; 1] = ["proliferate"];
            let a = l.get(1).and_then(Sx::atom).filter(|a| ACTIONS.contains(a));
            let n = l.get(2).and_then(Sx::atom).and_then(|n| n.parse().ok());
            match (a, n) {
                (Some(a), Some(n)) => Mod::RepeatAction(a.to_string(), n),
                _ => return err(x, "(repeat-action proliferate N)"),
            }
        }
        //: (lure)
        //: Objects: all creatures able to block one of these attackers do so (a blocking requirement on each,
        //: 509.1c).
        "lure" => Mod::MustBeBlockedByAll,
        //: (must-be-blocked)
        //: Objects: each of these attackers must be blocked if able, by at least one creature (509.1c).
        "must-be-blocked" => Mod::MustBeBlocked,
        //: (cda-pt P T)
        //: Objects: a characteristic-defining ability setting their power and toughness to P and T ("*/*";
        //: 604.3): it functions in every zone. Layer 7a (613.4a).
        "cda-pt" => Mod::CdaPt(num(1, cx)?, num(2, cx)?),
        //: (add-subtype-value TYPE)
        //: Objects: they are the creature type TYPE in addition to their other types, TYPE being a value such
        //: as `(chosen)` ("the chosen type") and not a written name. Layer 4 (613.1d).
        "add-subtype-value" => Mod::AddSubtypeValue(num(1, cx)?),
        //: (must-attack [OBJECT|PLAYER])
        //: Objects: these creatures attack each combat if able (508.1d); with an argument, they attack that
        //: player or that planeswalker if able. A cost to attack is never paid for it.
        "must-attack" => match l.get(1) {
            None => Mod::MustAttack(None),
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Object, Ty::Player], "an object or a player")?;
                Mod::MustAttack(Some(e))
            }
        },
        //: (goaded PLAYERS)
        //: Objects: these creatures are goaded by PLAYERS: each attacks each combat if able, and attacks a
        //: player other than those if able (701.15b). The prelude's `(goad X)` writes it.
        "goaded" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(goaded PLAYERS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "the goading player")?;
            Mod::Goaded(e)
        }
        //: (must-attack-other-than PLAYERS)
        //: Objects: these creatures attack each combat if able and attack a player other than PLAYERS if able
        //: (508.1d), without being goaded (Kardur, Doomscourge). Each such effect is its own requirement.
        "must-attack-other-than" => {
            let a =
                l.get(1).ok_or_else(|| Error { message: "(must-attack-other-than PLAYERS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "players")?;
            Mod::MustAttackOtherThan(e)
        }
        //: (abilities-of OBJECTS [:kind activated|triggered|static|all])
        //: Objects: they have the abilities OBJECTS have, of that kind (default: all). Layer 6 (613.1f).
        //: (activated-abilities-of OBJECTS)
        //: Objects: they have the activated abilities OBJECTS have (613.1f): `(abilities-of OBJECTS :kind
        //: activated)`.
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
        //: (must-block [ATTACKER])
        //: Objects: these creatures block ATTACKER (an object, or several) if able; without ATTACKER, they
        //: block if able, whichever attacker ("blocks each combat if able", "blocks this turn if able"; 509.1c).
        "must-block" => match l.get(1) {
            None => Mod::MustBlockAny,
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Object, Ty::Objects], "an attacker")?;
                Mod::MustBlock(e)
            }
        },
        //: (play-from-top [PRED])
        //: Players: they may cast spells matching PRED (default: any) from the top of their library (601.3),
        //: and that top card is revealed to every player. Lands aren't played with it.
        "play-from-top" => Mod::PlayFromTop(pred_opt(l.get(1), cx)?),
        //: (cast-from-top [PRED] [:additional (cost …)] [:once-each-turn])
        //: Players: they may cast spells matching PRED (default: any) from the top of their library (601.3),
        //: which this doesn't reveal. `:additional`: by paying that cost as well ("by removing a counter from a
        //: creature you control in addition to paying their other costs"; 118.8, 601.2f). `:once-each-turn`: one
        //: spell each turn ("once each turn, you may cast …"; "once during each of your turns" adds the static's
        //: `:if (your-turn)`): the spell cast with it uses it up until the next turn, for its source (601.3).
        "cast-from-top" => {
            let (pos, named) = args(&l[1..], &["once-each-turn"]);
            let additional = match named.get("additional").copied().flatten() {
                Some(c) => Some(cost(c, cx)?),
                None => None,
            };
            let each_turn = named.contains_key("once-each-turn");
            Mod::CastFromTop(pred_opt(pos.first().copied(), cx)?, additional, each_turn)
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
        //: (alternative-cost PRED (cost …) [:as NAME] [:once-each-turn] [:during STEP])
        //: Players: casting a spell matching PRED, they may pay this cost rather than its mana cost (118.9).
        //: `:as` names it: `(cast-via NAME)` then holds for the spell and for the permanent it becomes. In the
        //: cost, `it` is the card cast: `(cost (mana (mana-cost-of it)))` is "equal to its mana cost".
        //: `:once-each-turn`: for one spell each turn, for its source ("once each turn, you may pay {0} rather
        //: than …"; 118.9, 601.3). `:during STEP` (with `:as`): only during that step of the player's own
        //: turn, and then any time they could cast an instant, whatever the card's timing (702.190a). What the
        //: cost's parts were paid with is `(paid-with SPELL)`.
        "alternative-cost" => {
            let p = l
                .get(1)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            let c = l
                .get(2)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            // In the cost, `it` is the spell cast ("the blitz cost is equal to its mana cost").
            let saved = cx.it.replace(Ty::Object);
            let was = core::mem::replace(&mut cx.alt_cost, true);
            let the_cost = cost(c, cx);
            cx.alt_cost = was;
            cx.it = saved;
            let the_cost = the_cost?;
            // (alternative-cost PRED (cost …) :as NAME): a named alternative cost (118.9).
            let (rest, named) = args(&l[3..], &["once-each-turn"]);
            if !rest.is_empty() {
                return err(x, "(alternative-cost PRED (cost …) [:as NAME] [:once-each-turn] [:during STEP])");
            }
            let each_turn = named.contains_key("once-each-turn");
            let during = match named.get("during") {
                Some(Some(st)) => Some(super::expressions::step_named(st)?),
                Some(None) => return err(x, ":during STEP"),
                None => None,
            };
            match named.get("as").copied().flatten() {
                Some(name) => Mod::AltCostNamed {
                    spells: pred(p, cx)?,
                    cost: the_cost,
                    label: atom(name, "a cost name")?.to_string(),
                    each_turn,
                    during,
                },
                None if named.contains_key("as") => return err(x, ":as NAME"),
                None if during.is_some() => return err(x, ":during STEP needs :as NAME"),
                None => Mod::AltCost { spells: pred(p, cx)?, cost: the_cost, each_turn },
            }
        }
        //: (min-blockers N)
        //: Objects: these attackers can't be blocked except by N or more creatures, N a literal number
        //: (509.1b); menace is 2 (702.111b). Of several, the largest counts.
        "min-blockers" => Mod::MinBlockers(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(min-blockers N)".into(), span: x.span() })?,
        ),
        //: (life-cant-change)
        //: Players: their life total can't change: they neither gain life (119.7) nor lose it, nor pay life
        //: (119.8).
        "life-cant-change" => Mod::LifeCantChange,
        //: (cant-pay-life-for-costs)
        //: Players: they can't pay life to cast a spell or activate an ability, a mana ability's included
        //: (118.3); a Phyrexian mana symbol is then paid with mana. Paying life as a spell or ability resolves
        //: ("unless", "you may", 118.12) or for a special action (116.1) is still allowed (unlike
        //: `life-cant-change`, which forbids every payment, 119.8).
        "cant-pay-life-for-costs" => Mod::CantPayLifeForCosts,
        //: (cant-gain-life)
        //: Players: they can't gain life (119.7).
        "cant-gain-life" => Mod::CantGainLife,
        //: (damage-cant-be-prevented [:combat] [:source PRED])
        //: Players: while it applies to any player, no damage at all can be prevented, whoever would be dealt
        //: it (615.12); write it on `(players)`. `:combat`: only combat damage ("combat damage can't be
        //: prevented"); `:source`: only damage a source matching PRED would deal, read as it last existed.
        "damage-cant-be-prevented" => {
            let mut combat = false;
            let mut source = None;
            let mut i = 1;
            while i < l.len() {
                match l[i].atom() {
                    Some(":combat") => combat = true,
                    Some(":source") => {
                        let p = l.get(i + 1).ok_or_else(|| Error { message: ":source PRED".into(), span: x.span() })?;
                        source = Some(pred(p, cx)?);
                        i += 1;
                    }
                    _ => return err(&l[i], "(damage-cant-be-prevented [:combat] [:source PRED])"),
                }
                i += 1;
            }
            Mod::DamageCantBePrevented { combat, source }
        }
        //: (protection-from-everything)
        //: Players: they can't be the target of spells or abilities, and all damage that would be dealt to them
        //: is prevented (702.16j).
        "protection-from-everything" => Mod::ProtectionFromEverything,
        other => return err(x, format!("unknown modification `{other}`")),
    })
}
