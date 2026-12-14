//! Rules of a static ability or an effect (arch: language.ir.families): `affect`, `replace`, `prevent`, cost changes
//! and the rest.

use super::*;

/// "[PRED] spells you cast have [keyword]": with each `affect` on players holding a `spells-have`, a rule giving
/// the keyword to the spells those players control on the stack that match (layer 6, 613.1f); the player's own
/// modification judges a card before it is cast (`Mod::SpellsHave`).
pub(super) fn spells_have_rules(rules: Vec<Rule>) -> Vec<Rule> {
    let mut out = Vec::with_capacity(rules.len());
    for r in rules {
        let mut more = Vec::new();
        if let Rule::Affect { set, mods } = &r {
            for m in mods {
                if let Mod::SpellsHave(pred, a) = m {
                    let spells =
                        tcg_ir::Pred::And(vec![pred.clone(), tcg_ir::Pred::ControlledBy(Box::new(set.clone()))]);
                    more.push(Rule::Affect {
                        set: Expr::Objects { zones: vec![ZoneName::Stack], owner: None, pred: spells },
                        mods: vec![Mod::AddAbility(a.clone())],
                    });
                }
            }
        }
        out.push(r);
        out.extend(more);
    }
    out
}
/// A rule template (arch: language.ir.families). An `affect` records what it affects in `cx.affected`.
pub(super) fn rule(x: &Sx, cx: &mut Cx) -> Result<Rule, Error> {
    let l = list(x, "a rule")?;
    super::signature::check("rules", x)?;
    match x.head().unwrap_or("") {
        //: (affect SET MOD…)
        //: Each modification applies to every object or player in SET, `it` naming the one affected: in a
        //: static ability, to whatever is in SET at each moment (611.3a). The layer comes from the modification
        //: (613.1). Granting a keyword the casting rules read from the card (convoke, flash, kicker, …) to
        //: spells on the stack is refused (`spells-have` says it), and buyback, entwine, bargain, offspring, gift or foretell to
        //: anything (118.8). A layer modification on players, and a rule only about players on objects, are
        //: refused (613.1).
        "affect" => {
            let set_sx = l.get(1).ok_or_else(|| Error { message: "(affect SET MOD…)".into(), span: x.span() })?;
            let (set, ty) = expr(set_sx, cx)?;
            let it = match ty {
                Ty::Object | Ty::Objects => Ty::Object,
                Ty::Player | Ty::Players => Ty::Player,
                _ => return err(set_sx, "affect takes objects or players"),
            };
            let saved = cx.it.replace(it);
            let mods = l[2..].iter().map(|m| modification(m, cx)).collect::<Result<Vec<_>, _>>();
            cx.it = saved;
            let mods = mods?;
            cx.affected = Some(it);
            // 613.1: the layers change objects' characteristics; a player has none.
            if it == Ty::Player
                && mods.iter().any(|m| {
                    matches!(
                        m,
                        Mod::CopyOf(..)
                            | Mod::Control(_)
                            | Mod::SetTypes(_)
                            | Mod::RemoveTypes(_)
                            | Mod::AddTypes(_)
                            | Mod::RemoveSupertypes(_)
                            | Mod::AddSupertypes(_)
                            | Mod::AllCreatureTypes
                            | Mod::NoCreatureTypes
                            | Mod::SetSubtypes(_)
                            | Mod::AddSubtypes(_)
                            | Mod::AddSubtypeValue(_)
                            | Mod::CdaPt(..)
                            | Mod::SetColors(_)
                            | Mod::AddColors(_)
                            | Mod::AddAbility(_)
                            | Mod::LoseAbility(_)
                            | Mod::CantHave(_)
                            | Mod::LoseAllAbilities
                            | Mod::GrantOwn(_)
                            | Mod::Grant { .. }
                            | Mod::AbilitiesOf { .. }
                            | Mod::SetBasePt(..)
                            | Mod::SetBaseToughness(_)
                            | Mod::SetBasePower(_)
                            | Mod::ModifyPt(..)
                            | Mod::SwitchPt
                    )
                })
            {
                return err(x, "a layer modification changes objects' characteristics: a player has none (613.1)");
            }
            // 707.9b: "it has no mana cost" is a copy's exception, applied with its copiable values.
            if mods.contains(&Mod::NoManaCost) {
                return err(x, "`no-mana-cost` is a copy's exception: write it in `:except` (707.9b)");
            }
            // 112.2, 608.2c: a spell's controller is the player who cast it; resolution reads that.
            if mods.iter().any(|m| matches!(m, Mod::Control(_)))
                && matches!(&set, Expr::Objects { zones, .. } if zones.contains(&ZoneName::Stack))
            {
                return err(x, "`control` of a spell isn't read: resolution reads who cast it (112.2, 608.2c)");
            }
            // 601.3, 305.1: permissions to cast or play are offered for cards in the caster's hand and
            // graveyard, in exile, and their commanders (cast/check.rs `castable`); a library's top
            // card has its own rules (`cast-from-top`, `play-from-top`, `lands-from-top`).
            let permits = |m: &Mod| {
                matches!(
                    m,
                    Mod::MayCast { .. } | Mod::MayCastNamed { .. } | Mod::MayPlay | Mod::MayPlayFree | Mod::MayPlayLand
                )
            };
            for m in &mods {
                if let Mod::MayCast { from, .. } | Mod::MayCastNamed { from, .. } = m
                    && !matches!(from, ZoneName::Hand | ZoneName::Graveyard | ZoneName::Exile)
                {
                    return err(
                        x,
                        "`may-cast` is offered from a hand, a graveyard or exile only (601.3): from the top of a library, `cast-from-top`",
                    );
                }
            }
            if mods.iter().any(permits)
                && let Expr::Objects { zones, owner, .. } = &set
            {
                let yours = owner.as_deref() == Some(&Expr::You);
                if zones.iter().any(|z| {
                    matches!(z, ZoneName::Library | ZoneName::Command | ZoneName::Battlefield | ZoneName::Stack)
                }) || (!yours && zones.iter().any(|z| matches!(z, ZoneName::Hand | ZoneName::Graveyard)))
                {
                    return err(
                        x,
                        "a permission to cast or play is offered only for cards in your hand or graveyard, or in exile (601.3, 305.1)",
                    );
                }
            }
            if mods.iter().any(|m| matches!(m, Mod::CopyEntersWith(..)))
                && !mods.iter().any(|m| matches!(m, Mod::CopyOf(..)))
            {
                return err(x, "copy-enters-with belongs in the affect of its copy-of (707.9e)");
            }
            // A keyword the casting rules read from the card before it is a spell (whether and how
            // it can be cast: convoke, flash; kicker, affinity and the face-down family read the
            // card itself) does nothing when granted to spells on the stack: it compiled and
            // silently didn't work ("spells you cast have convoke", census c2). Refused until the
            // casting rules read granted keywords.
            const CASTING: [&str; 10] = [
                "improvise",
                "multikicker",
                "convoke",
                "delve",
                "flash",
                "kicker",
                "affinity",
                "morph",
                "megamorph",
                "disguise",
            ];
            if let Expr::Objects { zones, .. } = &set
                && zones.contains(&ZoneName::Stack)
                && let Some(k) = mods.iter().find_map(|m| match m {
                    Mod::AddAbility(a) => match a.as_ref() {
                        Ability::Keyword(k, _) if CASTING.contains(&k.as_str()) => Some(k.clone()),
                        _ => None,
                    },
                    _ => None,
                })
            {
                return err(
                    x,
                    format!(
                        "granting {k} to spells on the stack is too late: the casting rules read it from the card before it's cast; \"[PRED] spells you cast have {k}\" is (affect you (spells-have PRED (keyword {k} …)))"
                    ),
                );
            }
            // 118.8, 702.143a: the casting code reads these keywords' costs from the printed card, so
            // granting one, to anything, does nothing.
            const PRINTED: [&str; 8] =
                ["buyback", "entwine", "bargain", "offspring", "gift", "foretell", "squad", "replicate"];
            if let Some(k) = mods.iter().find_map(|m| match m {
                Mod::AddAbility(a) => match a.as_ref() {
                    Ability::Keyword(k, _) if PRINTED.contains(&k.as_str()) => Some(k.clone()),
                    _ => None,
                },
                _ => None,
            }) {
                return err(
                    x,
                    format!("granting {k} doesn't work: the casting rules read it from the printed card (118.8)"),
                );
            }
            Ok(Rule::Affect { set, mods })
        }
        //: (as-you-cascade NAME STMT…)
        //: 702.85b: an action its controller may take "as you cascade": after the last card is exiled and
        //: before choosing whether to cast it, with NAME bound to the cards that cascade exiled ("as you
        //: cascade, you may put a land card from among the exiled cards onto the battlefield tapped").
        "as-you-cascade" => cx.scoped(|cx| {
            let name =
                l.get(1).ok_or_else(|| Error { message: "(as-you-cascade NAME STMT…)".into(), span: x.span() })?;
            let exiled = cx.bind_name(name, Ty::Objects, BindKind::Result, Blank::Allowed)?;
            let program = program_in(&l[2..], cx)?;
            Ok(Rule::AsYouCascade { exiled, program: std::sync::Arc::new(program) })
        }),
        //: (cost-increase PRED N | (cost …))
        //: Spells matching PRED cost {N} more to cast: generic mana added to the total cost (601.2f). N is a
        //: number or an expression. With a `(cost …)`: an additional cost of any kind added to the total
        //: cost and paid with it by the spell's caster ("cost an additional 3 life to cast", 601.2f, 119.4).
        //: (cost-reduction PRED N)
        //: Spells matching PRED cost {N} less to cast (601.2f): only the generic part is reduced, and not below
        //: {0} (118.7a). A spell's own reduction is `(static :zone stack (cost-reduction (is this) N))`: a
        //: permanent card's own cost change without `:zone stack` is refused at load (601.2f).
        "cost-increase" | "cost-reduction" => {
            let head = x.head().unwrap_or("");
            let p = pred(l.get(1).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?, cx)?;
            // N: a number or an expression ("{1} less for each creature on the battlefield").
            let a = l.get(2).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?;
            // 601.2f: an additional cost that isn't generic mana ("cost an additional 3 life").
            if head == "cost-increase" && a.head() == Some("cost") {
                return Ok(Rule::CostAdd { spells: p, cost: super::costs::cost(a, cx)? });
            }
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            let generic = if head == "cost-reduction" { Expr::Sub(Box::new(Expr::Int(0)), Box::new(n)) } else { n };
            Ok(Rule::CostChange { spells: p, generic })
        }
        //: (ability-cost-reduction PRED N [:min-one] [:kind KEYWORD] [:targeting TPRED])
        //: Activated abilities of sources matching PRED cost {N} less to activate (602.2b, 601.2f): only the
        //: generic part is reduced, the announced {X} included, and not below {0} (118.7a); mana abilities'
        //: costs too. `:min-one`: "this effect can't reduce the mana in that cost to less than one mana".
        //: `:kind`: only that keyword's abilities: "equip abilities you activate" is `:kind equip` (702.6a, its
        //: "Equip [quality]" variant too, 702.6c), "ninjutsu abilities" `:kind ninjutsu`, "cycling abilities"
        //: `:kind cycling` (typecycling too, 702.29e), "power-up abilities" `:kind power-up` (702.193a), "exhaust
        //: abilities" `:kind exhaust` (702.177a); another word is refused. `:targeting`: only an activation one of whose targets
        //: matches TPRED ("equip abilities you activate that target enchanted creature"); targets are chosen
        //: before the total cost is determined (601.2c, 601.2f), and while the activation is only offered the
        //: best target is assumed.
        "ability-cost-reduction" => {
            const SHAPE: &str = "(ability-cost-reduction PRED N [:min-one] [:kind KEYWORD] [:targeting TPRED])";
            let p = pred(l.get(1).ok_or_else(|| Error { message: SHAPE.into(), span: x.span() })?, cx)?;
            let a = l.get(2).ok_or_else(|| Error { message: SHAPE.into(), span: x.span() })?;
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            let (mut min_one, mut kind, mut targeting) = (false, None, None);
            let mut rest = l.iter().skip(3);
            while let Some(o) = rest.next() {
                match o.atom() {
                    Some(":min-one") => min_one = true,
                    Some(":kind") => {
                        let k = rest.next().ok_or_else(|| Error { message: SHAPE.into(), span: o.span() })?;
                        let name = atom(k, "a keyword's name")?;
                        // A word no ability is known by would reduce nothing.
                        if !matches!(name, "power-up" | "exhaust" | "cycling") && !cx.prelude.is_keyword(name) {
                            return err(k, ":kind: a keyword of the prelude, cycling, power-up or exhaust");
                        }
                        kind = Some(name.to_string());
                    }
                    Some(":targeting") => {
                        let q = rest.next().ok_or_else(|| Error { message: SHAPE.into(), span: o.span() })?;
                        targeting = Some(pred(q, cx)?);
                    }
                    _ => return err(o, SHAPE),
                }
            }
            Ok(Rule::AbilityCostChange {
                sources: p,
                generic: Expr::Sub(Box::new(Expr::Int(0)), Box::new(n)),
                min_one,
                kind,
                targeting,
            })
        }
        //: (forbid PATTERN)
        //: Events matching PATTERN can't happen: "can't" wins over what would make them happen (101.2, 614.17).
        //: PATTERN is an event the replacement step sees, as for `replace`, or `wins-game`; a "Triggers only"
        //: pattern is refused.
        "forbid" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(forbid PATTERN)".into(), span: x.span() })?;
            cx.scoped(|cx| {
                let p = cause_checked(pat, pattern(pat, cx)?)?;
                pattern_used(pat, &p, PatternUse::Forbid)?;
                Ok(Rule::Forbid(p))
            })
        }
        //: (replace PATTERN [:if COND] [:may PLAYER] ACTION)
        //: A replacement effect (614.1): an event matching PATTERN doesn't happen as it would have (614.6);
        //: ACTION says what happens: `(modify CHANGE…)`, `(instead STMT…)` or `(as-enters STMT…)`. `:if`: only
        //: if COND holds when the event would happen. `:may`: that player chooses whether to apply it ("you may
        //: … instead"). PATTERN is a draw, a move, damage, life gained or lost, mana, counters put, tokens
        //: created, an untap or a loss of the game: a "Triggers only" pattern is refused.
        //: (prevent PATTERN [:amount Q] [:then STMT…])
        //: A prevention effect (615.1): damage matching PATTERN, which must be a damage pattern, is prevented,
        //: all of it or up to Q of it with `:amount`. `:then`: an additional effect right after the prevention,
        //: with `prevented` bound to the damage prevented (615.5); damage that can't be prevented isn't, and
        //: the additional effect still happens (615.12). It happens once for all the simultaneous damage the
        //: effect prevents ("if damage would be dealt to ~": one counter however many blockers, Phantom Wurm);
        //: once for each source when PATTERN binds `:source` ("if a source would deal damage": one per source,
        //: Nine Lives).
        "replace" | "prevent" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(replace PATTERN …)".into(), span: x.span() })?;
            let pattern = cause_checked(pat, pattern(pat, cx)?)?;
            pattern_used(pat, &pattern, PatternUse::Replace)?;
            if head_is(x, "prevent") {
                if pattern.kind != EventKind::Damage {
                    return err(pat, "prevention applies to damage (615)");
                }
                let mut i = 2;
                let amount = match l.get(2).and_then(Sx::atom) {
                    Some(":amount") => {
                        let a = l.get(3).ok_or_else(|| Error { message: ":amount Q".into(), span: x.span() })?;
                        let (e, t) = expr(a, cx)?;
                        expect(a, t, &[Ty::Int], "a number")?;
                        i = 4;
                        Some(e)
                    }
                    _ => None,
                };
                // 615.5: (prevent PATTERN [:amount Q] :then STMT…): an additional effect.
                let action = match l.get(i).and_then(Sx::atom) {
                    Some(":then") => {
                        // "for each 1 damage prevented this way": `prevented` (615.12: none when
                        // the damage can't be prevented; "that much" is the pattern's amount).
                        let pv = cx.bind("prevented", Ty::Int, BindKind::Result);
                        // (As `instead`'s: the rule keeps its bindings, which an effect's rule captures
                        // from the program creating it: the target the pattern names.)
                        let body = nested(&l[i + 1..], cx)?;
                        let program = Program { header: Header::default(), body, binds: cx.kinds.clone() };
                        ReplaceAction::PreventThen(amount, std::sync::Arc::new(program), pv)
                    }
                    Some(other) => return err(&l[i], format!("unexpected {other}")),
                    None => ReplaceAction::Prevent(amount),
                };
                let binds = cx.kinds.len() as u16;
                return Ok(Rule::Replace { pattern, cond: None, optional: None, action, binds });
            }
            let (mut cond, mut optional) = (None, None);
            let mut i = 2;
            while let Some(k) = l.get(i).and_then(Sx::atom) {
                let v = l.get(i + 1).ok_or_else(|| Error { message: format!("{k} VALUE"), span: x.span() })?;
                match k {
                    ":if" => {
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        cond = Some(e);
                    }
                    ":may" => {
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Player], "a player")?;
                        optional = Some(e);
                    }
                    _ => return err(&l[i], "expected :if or :may"),
                }
                i += 2;
            }
            let act = l.get(i).ok_or_else(|| Error { message: "a replacement action".into(), span: x.span() })?;
            let al = list(act, "(modify …) or (instead …)")?;
            let action = match act.head().unwrap_or("") {
                //: (modify CHANGE…)
                //: A `replace` action: the event happens with these changes (614.1). `tapped`: the permanent
                //: enters tapped (614.1d). `attacking`: it enters attacking what the player it enters under
                //: chooses (508.4), if it is a creature of the attacking player (506.3a-b) and the effect that
                //: puts it there doesn't already say so; it enters tapped only with `tapped`. `(attacks P)`: it
                //: enters attacking that player, planeswalker or battle, the effect saying which (508.4); if that
                //: can't be attacked then, it enters but isn't attacking (508.4a). `prepared`: it enters prepared (723.3a). `(with-counters KIND Q)`:
                //: it enters with Q counters of that kind (614.1c, 122.6). `(to ZONE [:bottom])`: the object
                //: goes to that zone instead, on top of a library unless `:bottom`. `(amount Q)`: the new
                //: amount of damage, life gained or lost, mana, counters or tokens; at zero nothing happens.
                //: `(to-player P)`: the damage is dealt to that player instead (614.9). `(plus-tokens N (token …))`
                //: on `tokens-created`: "those tokens plus N TOKEN are created instead" (614.1a), created with them
                //: under the same player's control as part of the same event: a replacement that already modified
                //: it doesn't apply to them, another may (614.5, 616.1: Doubling Season doubles them too when it
                //: applies after). "That many" is N bound by the pattern's `:amount`. A change that doesn't
                //: fit the kind of event is refused (`tapped`, `attacking`, `attacks`, `prepared` and `with-counters` need a
                //: pattern onto the battlefield).
                "modify" => {
                    let mut changes = Vec::new();
                    for c in &al[1..] {
                        changes.push(match (c.atom(), c.head()) {
                            (Some("tapped"), _) => Change::Tapped,
                            // 508.4: "enters attacking".
                            (Some("attacking"), _) => Change::Attacking,
                            // 723.3a: "enters prepared".
                            (Some("prepared"), _) => Change::Prepared,
                            (_, Some("to")) => {
                                super::signature::shape(c, "(to ZONE [:bottom])")?;
                                let cl = list(c, "(to ZONE [:bottom])")?;
                                let z = zone(
                                    cl.get(1).ok_or_else(|| Error { message: "(to ZONE)".into(), span: c.span() })?,
                                )?;
                                let place = if cl.get(2).and_then(Sx::atom) == Some(":bottom") {
                                    Place::Bottom
                                } else {
                                    Place::Top
                                };
                                Change::To(z, place)
                            }
                            (_, Some("amount")) => {
                                super::signature::shape(c, "(amount Q)")?;
                                let a = list(c, "(amount Q)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(amount Q)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Int], "a number")?;
                                Change::Amount(e)
                            }
                            (_, Some("to-player")) => {
                                super::signature::shape(c, "(to-player P)")?;
                                let a = list(c, "(to-player P)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(to-player P)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Player], "a player")?;
                                Change::DamageToPlayer(e)
                            }
                            (_, Some("attacks")) => {
                                super::signature::shape(c, "(attacks P)")?;
                                let a = list(c, "(attacks P)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(attacks P)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Player, Ty::Object, Ty::Target], "a player or a permanent")?;
                                Change::Attacks(e)
                            }
                            (_, Some("plus-tokens")) => {
                                let cl = list(c, "(plus-tokens N (token \"Name\" …))")?;
                                let [_, n, def] = cl else { return err(c, "(plus-tokens N (token \"Name\" …))") };
                                let (e, t) = expr(n, cx)?;
                                expect(n, t, &[Ty::Int], "a number")?;
                                if def.head() != Some("token") {
                                    return err(def, "(token \"Name\" …)");
                                }
                                let mut items = list(def, "(token \"Name\" …)")?.to_vec();
                                items[0] = Sx::Atom("card".into(), def.span());
                                let card = super::compile_card(&Sx::List(items, def.span()), cx.prelude)?;
                                Change::PlusTokens(e, Box::new(card))
                            }
                            (_, Some("with-counters")) => {
                                super::signature::shape(c, "(with-counters KIND Q)")?;
                                let cl = list(c, "(with-counters KIND Q)")?;
                                let ksx = cl.get(1).ok_or_else(|| Error {
                                    message: "(with-counters KIND Q)".into(),
                                    span: c.span(),
                                })?;
                                super::counter_kind_supported(ksx)?;
                                let k = atom(ksx, "counter kind")?;
                                let a = cl.get(2).ok_or_else(|| Error {
                                    message: "(with-counters KIND Q)".into(),
                                    span: c.span(),
                                })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Int], "a number")?;
                                Change::WithCounters(k.to_string(), e)
                            }
                            _ => {
                                return err(
                                    c,
                                    "a change: tapped, attacking, (to ZONE), (amount Q), (with-counters KIND Q)",
                                );
                            }
                        });
                    }
                    // 614.1: a change the event has nothing for would silently do nothing.
                    let enters = pattern.kind == EventKind::Move && pattern.to == Some(ZoneName::Battlefield);
                    for (c, sx) in changes.iter().zip(&al[1..]) {
                        let fits = match c {
                            Change::Tapped
                            | Change::Attacking
                            | Change::Attacks(_)
                            | Change::Prepared
                            | Change::WithCounters(..) => enters,
                            Change::To(..) => pattern.kind == EventKind::Move,
                            Change::DamageToPlayer(_) => pattern.kind == EventKind::Damage,
                            // Not with `:token` (one event per token, as it enters: they are created by then).
                            Change::PlusTokens(..) => {
                                pattern.kind == EventKind::CreateTokens && pattern.object.is_none()
                            }
                            Change::Amount(_) => matches!(
                                pattern.kind,
                                EventKind::Damage
                                    | EventKind::LifeGain
                                    | EventKind::LifeLoss
                                    | EventKind::AddMana
                                    | EventKind::PutCounters
                                    | EventKind::PutPlayerCounters
                                    | EventKind::CreateTokens
                            ),
                        };
                        if !fits {
                            return err(sx, "this change doesn't fit the event the pattern matches (614.1)");
                        }
                    }
                    ReplaceAction::Modify(changes)
                }
                //: (as-enters STMT…)
                //: A `replace` action on an `enters` pattern, "as this enters, …" (614.1c): the statements run,
                //: and their choices are made, before the permanent enters (614.12a); it then enters, and what
                //: `this` remembers or is affected by carries to the permanent. A verb on `this` (other than
                //: `enter-tapped`) would act on the card before it moves, and is refused (400.7).
                "as-enters" => {
                    let outer = core::mem::replace(&mut cx.as_enters, true);
                    let body = nested(&al[1..], cx);
                    cx.as_enters = outer;
                    let body = body?;
                    ReplaceAction::AsEnters(std::sync::Arc::new(Program {
                        header: Header::default(),
                        body,
                        binds: cx.kinds.clone(),
                    }))
                }
                //: (instead STMT…)
                //: A `replace` action: the event doesn't happen and the statements run in its place (614.1a,
                //: 614.6). With no statement, nothing happens instead. A `move` (`exile`, …) of the object whose
                //: move is replaced happens as part of the event it replaces: together with the rest of that
                //: event, as the same discard, sacrifice or resolution, and, onto the battlefield, under the same
                //: player's control; the statements after it run once that event has happened.
                "instead" => {
                    let body = nested(&al[1..], cx)?;
                    ReplaceAction::Instead(std::sync::Arc::new(Program {
                        header: Header::default(),
                        body,
                        binds: cx.kinds.clone(),
                    }))
                }
                other => return err(act, format!("unknown replacement action `{other}`")),
            };
            let binds = cx.kinds.len() as u16;
            Ok(Rule::Replace { pattern, cond, optional, action, binds })
        }),
        //: (trigger-mod PATTERN|any [:of OBJECTS] (suppress)|(additional N))
        //: Changes how events matching PATTERN (`any`: whatever the event) make abilities trigger. `(suppress)`: they don't cause abilities
        //: to trigger. `(additional N)`: an ability they make trigger triggers N more times (603.2d). `:of`:
        //: only abilities of those objects. With `any`, a state trigger too (603.8 has no event). PATTERN can't be
        //: `state`, nor use `:alone` or `:untap-step`, which only a triggered ability reads.
        "trigger-mod" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(trigger-mod PATTERN …)".into(), span: x.span() })?;
            let pattern = if pat.atom() == Some("any") { None } else { Some(pattern(pat, cx)?) };
            if let Some(p) = &pattern {
                pattern_used(pat, p, PatternUse::TriggerMod)?;
            }
            let mut i = 2;
            let mut sources = None;
            if l.get(i).and_then(Sx::atom) == Some(":of") {
                let s = l.get(i + 1).ok_or_else(|| Error { message: ":of OBJECTS".into(), span: x.span() })?;
                let (e, t) = expr(s, cx)?;
                expect(s, t, &[Ty::Objects], "objects")?;
                sources = Some(e);
                i += 2;
            }
            let a = l.get(i).ok_or_else(|| Error { message: "(suppress) or (additional N)".into(), span: x.span() })?;
            if l.len() > i + 1 {
                return err(&l[i + 1], "(trigger-mod PATTERN|any [:of OBJECTS] (suppress)|(additional N)): one action");
            }
            let action = match a.head() {
                Some("suppress") => {
                    super::signature::shape(a, "(suppress)")?;
                    TriggerAction::Suppress
                }
                Some("additional") => TriggerAction::Additional(
                    super::signature::shape(a, "(additional N)")
                        .and_then(|_| list(a, "(additional N)"))?
                        .get(1)
                        .and_then(Sx::atom)
                        .and_then(|n| n.parse().ok())
                        .ok_or_else(|| Error { message: "(additional N)".into(), span: a.span() })?,
                ),
                _ => return err(a, "(suppress) or (additional N)"),
            };
            Ok(Rule::TriggerMod { pattern, sources, action })
        }),
        other => err(x, format!("unknown rule `{other}`")),
    }
}
/// A replacement or prohibition is matched without the event's cause (the kernel's replacement
/// step doesn't read it): a pattern that is only its cause, `(sacrificed …)`, would match every
/// permanent leaving the battlefield. Refused until the cause is checked there.
pub(super) fn cause_checked(pat: &Sx, p: EventPattern) -> Result<EventPattern, Error> {
    if p.cause == Some(tcg_ir::PatCause::Sacrifice) {
        return err(
            pat,
            "`sacrificed` can't be a replacement's or prohibition's event yet: the cause isn't checked there",
        );
    }
    // Nor does it read whose control a permanent would enter under (`:under`).
    if p.kind == tcg_ir::EventKind::Move && p.players.is_some() {
        return err(pat, "`:under` can't be read by a replacement or prohibition yet: use `(controlled-by …)`");
    }
    Ok(p)
}
