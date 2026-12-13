//! The verbs (ir-v2 §6): each verb form and its options.

use super::*;

/// `:attacks X`: the player or planeswalker the objects enter attacking (508.4).
fn attacks_opt(named: &Named, cx: &mut Cx) -> Result<Option<Expr>, Error> {
    match named.get("attacks").copied().flatten() {
        Some(a) => {
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Target, Ty::Player, Ty::Object], "a player or planeswalker")?;
            Ok(Some(e))
        }
        None => Ok(None),
    }
}

/// `:as-spell PRED`: what the spell must be (601.3e).
fn as_spell_opt(named: &Named, cx: &mut Cx) -> Result<Option<Pred>, Error> {
    named.get("as-spell").copied().flatten().map(|p| pred(p, cx)).transpose()
}

/// `:is (MOD…)` (611.2e): the rule the entering permanent has from the moment it enters.
fn entering_as(mods: &[Sx], cx: &mut Cx) -> Result<tcg_ir::Rule, Error> {
    let saved = cx.it.replace(Ty::Object);
    let compiled = mods.iter().map(|m| super::modifications::modification(m, cx)).collect::<Result<Vec<_>, _>>();
    cx.it = saved;
    let compiled = compiled?;
    for (m, sx) in compiled.iter().zip(mods) {
        // 611.2e is about characteristics: a layer of 613.1, other than copying and control.
        if matches!(m.layer(), None | Some(tcg_ir::Layer::Copy | tcg_ir::Layer::Control)) {
            return err(sx, ":is takes characteristics (611.2e): types, colors, abilities, power and toughness");
        }
    }
    Ok(tcg_ir::Rule::Affect { set: Expr::It, mods: compiled })
}

/// `:face-down :is (MOD…)` (708.2): the characteristics the effect lists, as a definition.
fn listed(at: &Sx, mods: &[Sx], cx: &mut Cx) -> Result<tcg_ir::CardDef, Error> {
    let word = |s: &str, sx: &Sx| Sx::Atom(s.into(), sx.span());
    let mut items = vec![word("card", at), Sx::Str(String::new(), at.span())];
    let mut typed = false;
    for m in mods {
        let l = list(m, "(MOD…)")?;
        let field = match m.head() {
            Some("set-types") => "types",
            Some("set-subtypes") => "subtypes",
            Some("set-colors") => "colors",
            Some("set-base-pt") => "pt",
            _ => {
                return err(
                    m,
                    "a face-down permanent has only what the effect lists (708.2): set-types, set-subtypes, set-colors, set-base-pt",
                );
            }
        };
        typed |= field == "types";
        let mut f = l.to_vec();
        f[0] = word(field, m);
        items.push(Sx::List(f, m.span()));
    }
    if !typed {
        return err(at, ":face-down :is (…) lists its types: (set-types …) (708.2)");
    }
    compile_card(&Sx::List(items, at.span()), cx.prelude)
}

pub(super) fn verb(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Verb, Error> {
    // 614.12a, 400.7: as it enters, `this` is still the card moving: a verb on it acts on that card,
    // and the permanent it becomes is a new object. Only `enter-tapped` and effects carry over.
    if cx.as_enters && head != "enter-tapped" && pos.iter().any(|a| a.atom() == Some("this")) {
        return err(
            x,
            format!(
                "`({head} this …)` in `as-enters` acts on the card before it enters, and is lost (614.12a, 400.7): use `replace … (modify …)` or an `effect`"
            ),
        );
    }
    let objs = |i: usize, cx: &mut Cx| -> Result<Expr, Error> {
        let a = pos.get(i).ok_or_else(|| Error { message: format!("({head} OBJECTS)"), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
        Ok(e)
    };
    let typed = |i: usize, want: &[Ty], cx: &mut Cx| -> Result<Expr, Error> {
        let a = pos
            .get(i)
            .ok_or_else(|| Error { message: format!("missing argument {} of {head}", i + 1), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, want, &format!("{want:?}"))?;
        Ok(e)
    };
    Ok(match head {
        //: (move OBJECTS :to ZONE [:position top|bottom|N] [:under P] [:tapped] [:attacking] [:attacks TARGET]
        //:   [:transformed] [:attached-to X] [:with-counters KIND N] [:is (MOD…)] [:face-down] [:cause exile])
        //: Every zone change (400.7). Onto the battlefield: under the control of `:under P`, by default you, the
        //: player the effect instructs to put it there (110.2a, 608.2c); `:under owner`: each object under its
        //: own owner's control ("under its owner's control", "under their owners' control", also "each player
        //: puts their own cards"), one object or a set, all at once; tapped (110.5b), attacking (508.4; `:attacking` and
        //: `:attacks` put it there tapped too), back face up (712.11a), an Aura attached to X (303.4f), with counters (122.6); into exile with counters too
        //: (702.62a), face down (406.3: known to those who knew the card; foretell, 702.143a). Into a library,
        //: `:position N` is Nth from the top, or the bottom if it has fewer than N - 1 cards (401; "third from the
        //: top"): no other card moves (400.5). With `:position top|bottom`, two or more cards going to one library
        //: are arranged by its owner (401.4), unless OBJECTS is the name of an ordered choice (`choose …
        //: :in-order`, `choose-random`), whose order they keep; without `:position` (the cards of a library about
        //: to be shuffled, or of an ordered choice) nobody is asked. `:position` is only for a library, and
        //: `:tapped`, `:under` and
        //: `:transformed` only for the battlefield: elsewhere they are refused. `:cause exile`: the move is an
        //: exile (701.13a), the cause the `exile` verb gives it. `as` binds the objects they became.
        //: `:is (MOD…)`, onto the battlefield: what the text says the permanent "is" or "has" ("It's a black
        //: Zombie in addition to its other colors and types", "It has flying"), true as it enters, so what looks at it
        //: entering sees it (611.2e), and for as long as it stays. What it "becomes" or "gains" comes after it has
        //: entered: an `(effect …)` on what `as` binds. Only modifications of characteristics (613.1) are allowed.
        //: `:face-down` onto the battlefield: turned face down before it enters (708.3), a 2/2 creature (708.2a), or
        //: with `:is`, exactly what the effect lists, its copiable values (708.2): `set-types` (required),
        //: `set-subtypes`, `set-colors` and `set-base-pt` with numbers, nothing else. It isn't manifested: only a
        //: morph or disguise cost turns it face up (708.7).
        "move" => {
            let to = zone(
                named
                    .get("to")
                    .copied()
                    .flatten()
                    .ok_or_else(|| Error { message: "(move OBJECTS :to ZONE …)".into(), span: x.span() })?,
            )?;
            // 400.3, 110.5: options of a destination are refused elsewhere (they would do nothing).
            for (opt, zone_ok, rule) in [
                ("position", to == ZoneName::Library, "401.4"),
                ("tapped", to == ZoneName::Battlefield, "110.5b"),
                ("under", to == ZoneName::Battlefield, "110.2a"),
                ("transformed", to == ZoneName::Battlefield, "712.11a"),
            ] {
                if named.contains_key(opt) && !zone_ok {
                    return err(x, format!(":{opt} doesn't apply to that destination ({rule})"));
                }
            }
            // An unknown position is an error, not "top" (a macro binding named like the value
            // once turned `:position bottom` into top silently).
            let place = match named.get("position").copied().flatten() {
                None => Place::Top,
                Some(v) => match v.atom() {
                    Some("top") => Place::Top,
                    Some("bottom") => Place::Bottom,
                    Some(n) if to == ZoneName::Library && n.parse::<u8>().is_ok_and(|n| n >= 2) => {
                        Place::FromTop(n.parse().unwrap_or(2))
                    }
                    _ => return err(v, ":position top, bottom, or N >= 2 (Nth from the top of a library)"),
                },
            };
            // 110.2a: onto the battlefield under the control of the player the effect instructs to put
            // it there: with no `:under`, the ability's controller (`you`). The kernel's own default (the
            // owner) is for rule-driven moves (610.3c), not for a card's move; `:under owner` asks for it
            // ("under its owner's control"): each object under its own owner, the IR's `None`.
            let under = match named.get("under").copied().flatten() {
                Some(p) if p.atom() == Some("owner") => None,
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None if to == ZoneName::Battlefield => Some(Expr::You),
                None => None,
            };
            let cause = match named.get("cause").copied().flatten() {
                None => MoveCause::Effect,
                Some(c) if c.atom() == Some("exile") => MoveCause::Exile,
                Some(c) => return err(c, ":cause exile (701.13: the move is an exile)"),
            };
            // (move X :to battlefield :attacks TARGET): attacking that player or planeswalker.
            let attacks = attacks_opt(named, cx)?;
            let attacking = named.contains_key("attacking") || attacks.is_some();
            if attacking && to != ZoneName::Battlefield {
                return err(x, ":attacking is for a move onto the battlefield (508.4)");
            }
            // 303.4f: (move AURA :to battlefield :attached-to X), X an object or a player.
            let attached_to = match named.get("attached-to").copied().flatten() {
                Some(a) => {
                    if to != ZoneName::Battlefield {
                        return err(a, ":attached-to is for a move onto the battlefield (303.4f)");
                    }
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object, Ty::Objects, Ty::Player], "an object or a player")?;
                    Some(e)
                }
                None => None,
            };
            // 122.6: (move X :to battlefield :with-counters KIND N); 702.62a: exiled with counters.
            let with_counters = match named.get("with-counters").copied().flatten() {
                Some(k) => {
                    if !matches!(to, ZoneName::Battlefield | ZoneName::Exile) {
                        return err(
                            k,
                            ":with-counters is for a move onto the battlefield (122.6) or into exile (702.62a)",
                        );
                    }
                    super::counter_kind_supported(k)?;
                    let n = pos.get(1).ok_or_else(|| Error {
                        message: "(move X :to battlefield :with-counters KIND N)".into(),
                        span: x.span(),
                    })?;
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    Some((atom(k, "counter kind")?.to_string(), e))
                }
                None => None,
            };
            let objs = objs(0, cx)?;
            // 401.4: cards put at the top or bottom of a library together are arranged by their owner,
            // unless their order was chosen already (an ordered choice, or a random one). A move with
            // no `:position` is one into a library that is then shuffled (or of an ordered choice).
            let chosen = match &objs {
                Expr::Var(b) => cx.ordered.contains(b),
                _ => false,
            };
            let order = to == ZoneName::Library
                && named.contains_key("position")
                && matches!(place, Place::Top | Place::Bottom)
                && !chosen;
            let face_down = named.contains_key("face-down");
            if face_down && !matches!(to, ZoneName::Exile | ZoneName::Battlefield) {
                return err(x, ":face-down is for a move into exile (406.3) or onto the battlefield (708.3)");
            }
            if face_down && to == ZoneName::Battlefield && named.contains_key("transformed") {
                return err(x, "a permanent enters face down or transformed, not both (708.2a, 712.11a)");
            }
            let (mut is, mut down_as) = (Vec::new(), None);
            if named.contains_key("is") {
                let m =
                    named.get("is").copied().flatten().filter(|m| m.head().is_none()).ok_or_else(|| Error {
                        message: "(move X :to battlefield :is (MOD…))".into(),
                        span: x.span(),
                    })?;
                let mods = list(m, "(MOD…)")?;
                if to != ZoneName::Battlefield || mods.is_empty() {
                    return err(m, ":is (MOD…) is for a move onto the battlefield (611.2e)");
                }
                if face_down {
                    down_as = Some(Box::new(listed(m, mods, cx)?));
                } else {
                    is.push(entering_as(mods, cx)?);
                }
            }
            Verb::Move {
                objs,
                to,
                place,
                tapped: named.contains_key("tapped") || attacking,
                under,
                cause,
                attacking,
                attacks,
                transformed: named.contains_key("transformed"),
                attached_to,
                with_counters,
                face_down,
                order,
                is,
                down_as,
            }
        }
        //: (destroy OBJECTS [:no-regenerate])
        //: Destroy them (701.8a); `:no-regenerate` is "can't be regenerated" (701.19c).
        "destroy" => Verb::Destroy { objs: objs(0, cx)?, regenerate: !named.contains_key("no-regenerate") },
        //: (remove-damage OBJECTS)
        //: Remove all damage marked on them (a part of regeneration, 701.19a).
        "remove-damage" => Verb::RemoveDamage(objs(0, cx)?),
        //: (remove-from-combat OBJECTS)
        //: Remove them from combat (506.4).
        "remove-from-combat" => Verb::RemoveFromCombat(objs(0, cx)?),
        //: (exile-until OBJECTS)
        //: Exile them until this object leaves the battlefield; they return then, each to the zone it was
        //: exiled from (610.3). Not in a spell, which is never on the battlefield (refused at load).
        "exile-until" => Verb::ExileUntil(objs(0, cx)?),
        //: (phase-out OBJECTS)
        //: They phase out (702.26a).
        "phase-out" => Verb::PhaseOut(objs(0, cx)?),
        //: (skip-next-combat P)
        //: The player skips their next combat phase (500.11).
        "skip-next-combat" => Verb::SkipNextCombat(typed(0, &[Ty::Player], cx)?),
        //: (reveal OBJECTS)
        //: Reveal them to every player (701.20a).
        "reveal" => Verb::Reveal(objs(0, cx)?),
        //: (look-at P OBJECTS)
        //: The player looks at them (701.20e).
        "look-at" => Verb::LookAt { who: typed(0, &[Ty::Player], cx)?, objs: objs(1, cx)? },
        //: (play-free CARD [:as-spell PRED])
        //: Play it now without paying its mana cost: as a land (305.1; on your turn with a land play left,
        //: 305.2), or cast (601.2b); of a card with several faces, you choose which, a land face too (701.18b,
        //: 712.9). Where the text says "cast", write `:as-spell any`: never as a land.
        //: `:as-spell`: only as a spell that matches the predicate (601.3e): each face it could be cast as is
        //: judged as the spell it would become ("a spell with mana value 3 or less", "if the resulting spell's mana
        //: value is less"); choose the card with the predicate `as-spell`. `as` binds the spell.
        "play-free" => Verb::PlayFree(typed(0, &[Ty::Object], cx)?, as_spell_opt(named, cx)?),
        //: (cast-paying CARD (cost …) [:as-spell PRED])
        //: Cast it now, paying that cost rather than its mana cost (608.2g; madness), as any face it could be cast
        //: as. `:as-spell` as for `play-free`. `as` binds the spell.
        "cast-paying" => {
            let c = pos.get(1).ok_or_else(|| Error { message: "(cast-paying X (cost …))".into(), span: x.span() })?;
            Verb::CastPaying(typed(0, &[Ty::Object], cx)?, super::costs::cost(c, cx)?, as_spell_opt(named, cx)?)
        }
        //: (copy-card CARD)
        //: Create a copy of the card in exile under your control, to be cast (707.12: "create a copy of this
        //: object in exile. You may cast the copy", with `play-free`): of the card the object is, or became, or
        //: last was, so also once it has left. Uncast, the copy ceases to exist (704.5e). `as` binds the copy.
        //: CARD is one object.
        "copy-card" => Verb::CopyCard(typed(0, &[Ty::Object], cx)?),
        //: (copy-spell SPELL [:by P])
        //: Put a copy of the spell on the stack, controlled by P (default: you); it isn't cast (707.10).
        //: `as` binds the copy.
        "copy-spell" => Verb::CopySpell {
            spell: typed(0, &[Ty::Object], cx)?,
            by: match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            },
        },
        //: (retarget SPELL OBJECT [:all])
        //: Change a target of the spell or ability to that object, if it's another legal target; you choose
        //: which one, if several can be changed (115.7a-b). `:all`: every target that can be ("the copy
        //: targets that creature").
        "retarget" => Verb::Retarget {
            spell: typed(0, &[Ty::Object], cx)?,
            to: typed(1, &[Ty::Object], cx)?,
            all: named.contains_key("all"),
        },
        //: (end-turn)
        //: End the turn (725.1).
        "end-turn" => Verb::EndTurn,
        //: (control-next-turn P)
        //: You control that player during their next turn (724.1).
        "control-next-turn" => Verb::ControlNextTurn(typed(0, &[Ty::Player], cx)?),
        //: (flip-coin P)
        //: The player flips a coin (705.1); `as` binds whether they won the flip.
        "flip-coin" => Verb::FlipCoin(typed(0, &[Ty::Player], cx)?),
        //: (roll-die P N)
        //: The player rolls an N-sided die (706.2); `as` binds the number rolled.
        "roll-die" => Verb::RollDie(typed(0, &[Ty::Player], cx)?, typed(1, &[Ty::Int], cx)?),
        //: (create-tokens N (token "Name" FIELD…) [:under P] [:tapped] [:attacking] [:attacks TARGET]
        //:   [:pt (POWER TOUGHNESS)] [:with-counters KIND AMOUNT])
        //: Create N tokens of that definition (111.1), under P's control (default: you). `:pt` gives a power and
        //: toughness computed by the effect (111.3). `:with-counters`: each enters with AMOUNT counters of KIND,
        //: fixed as it's created (122.6: "a token with N +1/+1 counters on it"; replacement effects on counters
        //: apply). The token may have a `(back-face …)`: a double-faced token, which transforms (701.27a, 111.10i). `as` binds the
        //: tokens.
        "create-tokens" => {
            let def =
                pos.get(1).ok_or_else(|| Error { message: "(create-tokens N (token …))".into(), span: x.span() })?;
            let dl = list(def, "(token \"Name\" …)")?;
            if def.head() != Some("token") {
                return err(def, "(token \"Name\" …)");
            }
            let mut items = dl.to_vec();
            items[0] = Sx::Atom("card".into(), def.span());
            let card = compile_card(&Sx::List(items, def.span()), cx.prelude)?;
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    e
                }
                None => Expr::You,
            };
            // :pt (P T): power and toughness given by the effect (111.3), evaluated as it creates.
            let pt = match named.get("pt").copied().flatten() {
                Some(v) => {
                    let l = list(v, ":pt (POWER TOUGHNESS)")?;
                    if l.len() != 2 {
                        return err(v, ":pt (POWER TOUGHNESS)");
                    }
                    let (p, tp) = expr(&l[0], cx)?;
                    expect(&l[0], tp, &[Ty::Int], "a number")?;
                    let (t, tt) = expr(&l[1], cx)?;
                    expect(&l[1], tt, &[Ty::Int], "a number")?;
                    Some((p, t))
                }
                None => None,
            };
            let create = Verb::CreateTokens {
                def: Box::new(card),
                count: typed(0, &[Ty::Int], cx)?,
                under,
                tapped: named.contains_key("tapped") || named.contains_key("attacks"),
                attacking: named.contains_key("attacking") || named.contains_key("attacks"),
                attacks: attacks_opt(named, cx)?,
                pt,
            };
            // 122.6: (create-tokens N (token …) :with-counters KIND AMOUNT): each enters with them.
            match named.get("with-counters").copied().flatten() {
                Some(k) => {
                    super::counter_kind_supported(k)?;
                    let n = pos.get(2).ok_or_else(|| Error {
                        message: "(create-tokens N (token …) :with-counters KIND AMOUNT)".into(),
                        span: x.span(),
                    })?;
                    let (amount, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    Verb::CreateTokensWithCounters {
                        create: Box::new(create),
                        kind: atom(k, "counter kind")?.to_string(),
                        amount,
                    }
                }
                None => create,
            }
        }
        //: (create-emblem (emblem "Name" ABILITY…) [:under P])
        //: The player gets an emblem with those abilities (114.1).
        "create-emblem" => {
            let def =
                pos.first().ok_or_else(|| Error { message: "(create-emblem (emblem …))".into(), span: x.span() })?;
            if def.head() != Some("emblem") {
                return err(def, "(emblem \"Name\" ABILITY…)");
            }
            let mut items = list(def, "(emblem …)")?.to_vec();
            items[0] = Sx::Atom("card".into(), def.span());
            let card = compile_card(&Sx::List(items, def.span()), cx.prelude)?;
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    e
                }
                None => Expr::You,
            };
            Verb::CreateEmblem { def: Box::new(card), under }
        }
        //: (create-token-copy OBJECT [:count N] [:under P] [:except (MOD…)] [:tapped] [:attacking] [:attacks TARGET])
        //: Create tokens that are copies of the object (707.2: as modified by copy effects and being
        //: face down; of the face that is up, 707.8a; as it last existed if it left), with the exceptions given,
        //: which are part of the tokens' copiable values too (707.9b): types, colors, abilities, base power and
        //: toughness, `no-mana-cost` (others are refused at load). `as` binds them.
        "create-token-copy" => {
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    e
                }
                None => Expr::You,
            };
            let count = match named.get("count").copied().flatten() {
                Some(c) => {
                    let (e, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Int], "a number")?;
                    e
                }
                None => Expr::Int(1),
            };
            // :except (MOD …): 707.9, the copy's exceptions ("except it's a 4/4 black Zombie").
            let except = match named.get("except").copied().flatten() {
                Some(m) => list(m, "(MOD …)")?
                    .iter()
                    .map(|x| super::modifications::modification(x, cx))
                    .collect::<Result<Vec<_>, _>>()?,
                None => Vec::new(),
            };
            Verb::CreateTokenCopy {
                of: objs(0, cx)?,
                count,
                under,
                except,
                tapped: named.contains_key("tapped") || named.contains_key("attacks"),
                attacking: named.contains_key("attacking") || named.contains_key("attacks"),
                attacks: attacks_opt(named, cx)?,
            }
        }
        //: (put-counters OBJECTS-OR-PLAYERS KIND N [:by P])
        //: Put N counters of that kind on each (122.1; players: poison, 122.1f). `:by`: the player who puts them
        //: ("each player puts …", 122.6); you, left out.
        "put-counters" => Verb::PutCounters {
            objs: {
                if let Some(k) = pos.get(1) {
                    super::counter_kind_supported(k)?;
                }
                typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?
            },
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(put-counters OBJS KIND N)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
            n: typed(2, &[Ty::Int], cx)?,
            by: match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            },
        },
        //: (double-counters OBJECTS KIND)
        //: Double the number of counters of that kind on each (701.10e); KIND `any`: of each kind.
        "double-counters" => Verb::DoubleCounters {
            objs: {
                if let Some(k) = pos.get(1) {
                    super::counter_kind_supported(k)?;
                }
                objs(0, cx)?
            },
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(double-counters OBJS KIND)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
        },
        //: (sacrifice OBJECTS)
        //: Their controller sacrifices them (701.21a).
        "sacrifice" => Verb::Sacrifice(objs(0, cx)?),
        //: (add-counter-of-each-kind OBJECTS-OR-PLAYERS [:by P])
        //: One more counter of each kind each already has: what proliferate does to what was chosen (701.34a).
        "add-counter-of-each-kind" => {
            let targets = typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?;
            let by = match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            };
            Verb::AddCounterOfEachKind(targets, by)
        }
        //: (put-counters-of X Y)
        //: Put onto Y as many counters of each kind as X had, X read as it last was if it left ("put its counters
        //: on …", 122.8); nothing is removed from X.
        "put-counters-of" => {
            Verb::PutCountersOf { of: typed(0, &[Ty::Object], cx)?, onto: typed(1, &[Ty::Object], cx)? }
        }
        //: (discard CARDS)
        //: Their owner discards them (701.9a).
        "discard" => Verb::Discard(objs(0, cx)?),
        //: (counter SPELL [:to ZONE])
        //: Counter the spell or ability (701.6a); `:to exile` puts it there instead of the graveyard.
        "counter" => Verb::Counter(
            typed(0, &[Ty::Object], cx)?,
            match named.get("to").copied().flatten() {
                Some(z) => Some(zone(z)?),
                None => None,
            },
        ),
        //: (win-game P)
        //: The player wins the game (104.2b), also if an opponent can't lose.
        "win-game" => Verb::WinGame(typed(0, &[Ty::Player], cx)?),
        //: (lose-game P)
        //: The player loses the game (104.3e) and leaves it (104.5, 800.4a); one who can't lose doesn't (101.2).
        //: Several at once ("each opponent loses the game"): `(together (for-each p PLAYERS (lose-game p)))`,
        //: one batch, so they lose together and, if no one is left, the game is a draw (104.4a).
        "lose-game" => Verb::LoseGame(typed(0, &[Ty::Player], cx)?),
        //: (get-city-blessing P)
        //: The player gets the city's blessing for the rest of the game (702.131a).
        "get-city-blessing" => Verb::GetCityBlessing(typed(0, &[Ty::Player], cx)?),
        //: (become-monarch P)
        //: The player becomes the monarch (726.1).
        "become-monarch" => Verb::BecomeMonarch(typed(0, &[Ty::Player], cx)?),
        //: (become-day)
        //: It becomes day (732.1): from night, "night becomes day" (732.1a); from neither, the first designation.
        //: Nothing happens if it is day already. As it becomes day, each nightbound permanent back face up
        //: transforms (702.145e).
        "become-day" => Verb::BecomeDayNight(false),
        //: (become-night)
        //: It becomes night (732.1), as `become-day`; as it does, each daybound permanent front face up transforms
        //: (702.145b).
        "become-night" => Verb::BecomeDayNight(true),
        //: (extra-turn P)
        //: The player takes an extra turn after this one (500.7).
        "extra-turn" => Verb::ExtraTurn(typed(0, &[Ty::Player], cx)?),
        //: (additional-phases combat|main…)
        //: After this phase, there are these additional phases, in this order ("an additional combat phase
        //: followed by an additional main phase", 500.8); the most recently added come first. `as` binds the
        //: first combat phase among them, for `(step-begins STEP :in PHASE)`.
        "additional-phases" => {
            let mut phases = Vec::new();
            for p in pos {
                phases.push(match p.atom() {
                    Some("combat") => PhaseName::Combat,
                    Some("main") => PhaseName::Main,
                    _ => return err(p, "a phase to add is `combat` or `main` (500.8)"),
                });
            }
            if phases.is_empty() {
                return err(x, "(additional-phases combat|main…)");
            }
            Verb::AddPhases(phases)
        }
        //: (remove-counters OBJECTS-OR-PLAYERS KIND N)
        //: Remove N counters of that kind from each, or as many as it has (122.1).
        "remove-counters" => Verb::RemoveCounters {
            objs: typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?,
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(remove-counters OBJ KIND N)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
            n: typed(2, &[Ty::Int], cx)?,
        },
        //: (draw P N)
        //: The player draws N cards (121.1).
        "draw" => Verb::Draw { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        //: (damage SOURCE N TARGET [:unpreventable])
        //: The source deals N damage to the object, player or target (120.1), not to a permanent that isn't a
        //: creature, planeswalker or battle (120.1a); `:unpreventable` is "can't be prevented" (615.12).
        "damage" => Verb::Damage {
            source: typed(0, &[Ty::Object], cx)?,
            amount: typed(1, &[Ty::Int], cx)?,
            to: typed(2, &[Ty::Object, Ty::Player, Ty::Target], cx)?,
            unpreventable: named.contains_key("unpreventable"),
        },
        //: (unattach OBJECTS)
        //: They become unattached and stay on the battlefield (701.3d).
        "unattach" => Verb::Unattach(objs(0, cx)?),
        //: (transform OBJECTS)
        //: Turn each double-faced permanent's other face up (701.27a); a daybound or nightbound one
        //: transforms only as it becomes night or day, never by this (702.145b, 702.145e).
        "transform" => Verb::Transform(objs(0, cx)?),
        //: (turn-face-down OBJECTS)
        //: Turn them face down (708.2), not double-faced ones (712.13); those who knew the cards still do.
        "turn-face-down" => Verb::TurnFace { objs: objs(0, cx)?, down: true },
        //: (manifest CARDS)
        //: Put each onto the battlefield face down as a 2/2 creature (701.40a).
        "manifest" => Verb::PutFaceDown { objs: objs(0, cx)?, cloak: false },
        //: (cloak CARDS)
        //: As manifest, with ward {2} (701.58a).
        "cloak" => Verb::PutFaceDown { objs: objs(0, cx)?, cloak: true },
        //: (turn-face-up OBJECTS)
        //: Turn them face up (708.8); an instant or sorcery card is revealed and stays face down (701.40g).
        "turn-face-up" => Verb::TurnFace { objs: objs(0, cx)?, down: false },
        //: (attach WHAT OBJECT-OR-PLAYER)
        //: Attach an Aura, Equipment or Fortification to it (701.3a); nothing happens if it can't be attached to
        //: it, already is, or is something else (701.3b).
        "attach" => Verb::Attach { what: typed(0, &[Ty::Object], cx)?, to: typed(1, &[Ty::Object, Ty::Player], cx)? },
        //: (encode CARD CREATURE)
        //: Exile the card encoded on the creature (702.99a-b), which `(encoded-on CARD)` then reads. Nothing
        //: happens if the card is a spell not represented by a card (a copy, 702.99a) or the creature isn't
        //: a creature on the battlefield; a card already in exile is encoded where it is.
        "encode" => Verb::Encode { card: typed(0, &[Ty::Object], cx)?, on: typed(1, &[Ty::Object], cx)? },
        //: (exile-linked OBJECTS [:face-down])
        //: Exile them, linked to this object's other abilities, which read them with `(linked)` (607.1);
        //: `:face-down` exiles them face down (406.3).
        "exile-linked" => Verb::ExileLinked { objs: objs(0, cx)?, face_down: named.contains_key("face-down") },
        //: (gain-life P N)
        //: The player gains N life (119.3).
        "gain-life" => Verb::GainLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        //: (lose-life P N)
        //: The player loses N life (119.3).
        "lose-life" => Verb::LoseLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        //: (shuffle P)
        //: The player shuffles their library (701.24a).
        "shuffle" => Verb::Shuffle(typed(0, &[Ty::Player], cx)?),
        //: (tap OBJECTS)
        //: Tap them (701.26a).
        "tap" => Verb::Tap(objs(0, cx)?),
        //: (prepare OBJECTS)
        //: They become prepared (723.3a).
        "prepare" => Verb::Prepare(objs(0, cx)?),
        //: (enter-tapped)
        //: Inside `as-enters`: the permanent enters tapped ("As this land enters, you may pay 2 life. If you
        //: don't, it enters tapped", 614.1c, 614.12a).
        "enter-tapped" if cx.as_enters => Verb::EnterTapped,
        "enter-tapped" => return err(x, "(enter-tapped) is for `as-enters` (614.12a)"),
        //: (enter-with-counters KIND N)
        //: Inside `as-enters`: the permanent enters with N counters of that kind (614.1c, 122.6), N computed from
        //: what the statements before it did: "this permanent enters with a +1/+1 counter on it for each creature
        //: sacrificed this way" (702.82a). A number that needs no choice as it enters is `(modify (with-counters
        //: KIND N))`. `(as r (enter-with-counters …))` binds whether the counters will be put: false on a permanent
        //: that can't have them (122.1; riot: "if you don't, it gains haste" then gives haste, its rulings).
        "enter-with-counters" if cx.as_enters => {
            let k =
                pos.first().ok_or_else(|| Error { message: "(enter-with-counters KIND N)".into(), span: x.span() })?;
            super::counter_kind_supported(k)?;
            Verb::EnterWithCounters(atom(k, "counter kind")?.to_string(), typed(1, &[Ty::Int], cx)?)
        }
        "enter-with-counters" => return err(x, "(enter-with-counters KIND N) is for `as-enters` (614.12a)"),
        //: (plot CARDS)
        //: The exiled cards become plotted (702.170a).
        "plot" => Verb::Plot(objs(0, cx)?),
        //: (warp CARDS)
        //: The exiled cards become warped (702.185a-b): from a later turn, their owner may cast each for as long
        //: as it remains exiled, at its normal timing and cost.
        "warp" => Verb::Warp(objs(0, cx)?),
        //: (foretell CARDS)
        //: The exiled cards become foretold (702.143a, 702.143d): from a later turn, their owner may cast each
        //: for its printed foretell cost, as an alternative cost (601.2b, 601.2f-h), at its normal timing.
        "foretell" => Verb::Foretell(objs(0, cx)?),
        //: (designate OBJECTS NAME [VALUE])
        //: They get the designation NAME, a marker that lasts until they leave the battlefield and isn't
        //: copiable (701.37b, 701.54b), with a number read by `designation-value` (1 if omitted).
        "designate" => {
            let n = pos
                .get(1)
                .ok_or_else(|| Error { message: "(designate OBJECTS NAME [VALUE])".into(), span: x.span() })?;
            let v = if pos.len() > 2 { typed(2, &[Ty::Int], cx)? } else { Expr::Int(1) };
            Verb::Designate(objs(0, cx)?, atom(n, "a designation")?.to_string(), Some(v))
        }
        //: (undesignate OBJECTS NAME)
        //: They lose the designation NAME.
        "undesignate" => {
            let n = pos.get(1).ok_or_else(|| Error { message: "(undesignate OBJECTS NAME)".into(), span: x.span() })?;
            Verb::Designate(objs(0, cx)?, atom(n, "a designation")?.to_string(), None)
        }
        //: (become-saddled OBJECTS [:by CREATURES])
        //: They become saddled until end of turn (702.171a); `:by` records the creatures that saddled them.
        "become-saddled" => Verb::BecomeSaddled(
            objs(0, cx)?,
            match named.get("by").copied().flatten() {
                Some(c) => {
                    let (e, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Object, Ty::Objects], "the creatures that saddled it")?;
                    Some(e)
                }
                None => None,
            },
        ),
        //: (keyword-action P NAME [OBJECT] [:with OTHER])
        //: Records that the player performed that keyword action, for "whenever you scry" triggers (701.22d);
        //: with OBJECT, that the object performed it ("whenever a creature you control connives", 701.50f);
        //: `:with`, the other object the action involved (the creature an exploit sacrificed, 702.110b),
        //: read by the `:with` of `performs` and `acts`.
        "keyword-action" => {
            let n = pos
                .get(1)
                .ok_or_else(|| Error { message: "(keyword-action P NAME [OBJECT])".into(), span: x.span() })?;
            let o = if pos.len() > 2 { Some(typed(2, &[Ty::Object], cx)?) } else { None };
            let with = match named.get("with").copied().flatten() {
                Some(w) => {
                    let (e, t) = expr(w, cx)?;
                    expect(w, t, &[Ty::Object, Ty::Objects], "the other object")?;
                    Some(e)
                }
                None => None,
            };
            Verb::KeywordAction(typed(0, &[Ty::Player], cx)?, atom(n, "an action")?.to_string(), o, with)
        }
        //: (pair A B)
        //: Pair two creatures (soulbond, 702.95a): A and B are one object each.
        "pair" => Verb::Pair(typed(0, &[Ty::Object], cx)?, typed(1, &[Ty::Object], cx)?),
        //: (unprepare OBJECTS)
        //: They become unprepared (723.3b).
        "unprepare" => Verb::Unprepare(objs(0, cx)?),
        //: (untap OBJECTS)
        //: Untap them (701.26b).
        "untap" => Verb::Untap(objs(0, cx)?),
        //: (add-mana P MANA [:times N] [:only PRED] [:rider (PRED MOD…)] [:until end-of-turn|end-of-combat] [:when-spent (PRED BODY…)])
        //: Add mana to the player's pool (106.4). MANA is symbols (`{G}{G}`, `{C}`), `(one-of W U B R G)` for one
        //: mana of a chosen color, `(one-of-identity PLAYERS)`, or `(one-of-produced OBJECTS [:colors])`: one
        //: mana of a type (`:colors`: of a color) that one of those permanents could produce (106.7), or
        //: `(one-of-colors OBJECTS)`: of a color one of those objects has ("any color among legendary creatures
        //: you control", "any of the exiled card's colors"; none if they're colorless, read as they last
        //: existed if gone), or
        //: `(color-mana ARG…)`: of a color among ARG… (a mana symbol, part of the color identity, or a color
        //: index 0..5 W U B R G C, which isn't: "mana of the chosen color", 903.4), the player choosing; or
        //: `(one-of-tapped-for OBJECT)`: of a type that permanent's tap for mana produced ("any type that land
        //: produced"; in a `(becomes-tapped x … :for-mana)` trigger, which resolves after that mana ability, 605.4a). `:times`
        //: adds it N times; `:only` restricts what it may be spent on (106.6). `:rider (PRED MOD…)`: a spell matching
        //: PRED it's spent on gets the modifications (106.6: "and that spell can't be countered"). `:until`:
        //: "until end of turn, you don't lose this mana as steps and phases end" (an exception to 106.4).
        //: `:when-spent (PRED BODY…)`: "when that mana is spent to cast a [PRED] spell, BODY": a triggered ability
        //: of the mana ability's source (603.7a), which triggers as that mana is spent on a spell matching PRED; in
        //: BODY, `it` is that spell and the program's other names keep their values. MANA is then one mana, without
        //: `:times`. Mana spent on an ability, or lost, triggers nothing (106.6).
        "add-mana" => {
            let who = typed(0, &[Ty::Player], cx)?;
            let m = pos.get(1).ok_or_else(|| Error { message: "(add-mana P MANA)".into(), span: x.span() })?;
            // The mana specs read inline, checked against their shapes (an extra argument was ignored).
            let spec = match m.head() {
                Some("one-of-identity") => Some("(one-of-identity P)"),
                Some("one-of-tapped-for") => Some("(one-of-tapped-for OBJECT)"),
                Some("one-of-produced") => Some("(one-of-produced OBJECTS [:colors])"),
                Some("one-of-colors") => Some("(one-of-colors OBJECTS)"),
                _ => None,
            };
            if let Some(s) = spec {
                super::signature::shape(m, s)?;
            }
            let mana = match m.head() {
                // (one-of-identity P): 903.4, a color of P's commanders' identity.
                Some("one-of-identity") => {
                    let a = list(m, "(one-of-identity P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(one-of-identity P)".into(), span: m.span() })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Player, Ty::Players], "players")?;
                    ManaSpec::Identity(e)
                }
                // (one-of-produced OBJECTS [:colors]): 106.7.
                // (color-mana ARG…): one mana of a color among the args, symbols or color indexes.
                Some("color-mana") => {
                    let ml = list(m, "(color-mana ARG…)")?;
                    if ml.len() < 2 {
                        return err(m, "(color-mana ARG…): a mana symbol or a color index (0..5 W U B R G C)");
                    }
                    let mut args = Vec::new();
                    for a in &ml[1..] {
                        let (e, t) = expr(a, cx)?;
                        expect(a, t, &[Ty::Int, Ty::Mana], "a mana symbol or a color index")?;
                        args.push(e);
                    }
                    ManaSpec::Colors(args)
                }
                // (one-of-colors OBJECTS): a color those objects have.
                Some("one-of-colors") => {
                    let a = list(m, "(one-of-colors OBJECTS)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(one-of-colors OBJECTS)".into(), span: m.span() })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
                    ManaSpec::ColorsOf(e)
                }
                // (one-of-tapped-for OBJECT): a type that permanent's tap for mana just produced.
                Some("one-of-tapped-for") => {
                    let a = list(m, "(one-of-tapped-for OBJECT)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(one-of-tapped-for OBJECT)".into(), span: m.span() })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object], "an object")?;
                    ManaSpec::TappedFor(e)
                }
                Some("one-of-produced") => {
                    let ml = list(m, "(one-of-produced OBJECTS [:colors])")?;
                    let a = ml.get(1).ok_or_else(|| Error {
                        message: "(one-of-produced OBJECTS [:colors])".into(),
                        span: m.span(),
                    })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
                    let colors = match ml.get(2) {
                        None => false,
                        Some(f) if f.atom() == Some(":colors") => true,
                        Some(f) => return err(f, ":colors"),
                    };
                    ManaSpec::CouldProduce { of: e, colors }
                }
                Some("one-of") => {
                    let mut colors = Vec::new();
                    for c in &list(m, "one-of")?[1..] {
                        colors.push(match atom(c, "color")? {
                            "W" => 0,
                            "U" => 1,
                            "B" => 2,
                            "R" => 3,
                            "G" => 4,
                            _ => return err(c, "W U B R or G"),
                        });
                    }
                    ManaSpec::OneOf(colors)
                }
                // 106.1b: {C} is colorless mana; produced, it's the generic part of the spec.
                Some(_) | None if m.atom().is_some_and(|a| a.contains("{C}")) => {
                    let text = m.atom().unwrap_or("");
                    let c = text.matches("{C}").count() as u32;
                    let rest = text.replace("{C}", "");
                    let mut cost = if rest.is_empty() {
                        tcg_ir::ManaCost::default()
                    } else {
                        tcg_ir::ManaCost::parse(&rest)
                            .ok_or_else(|| Error { message: format!("unsupported mana {text}"), span: m.span() })?
                    };
                    cost.generic += c;
                    ManaSpec::Exactly(cost)
                }
                _ => ManaSpec::Exactly(mana(m)?),
            };
            let times = match named.get("times").copied().flatten() {
                Some(q) => {
                    let (e, t) = expr(q, cx)?;
                    expect(q, t, &[Ty::Int], "a number")?;
                    Some(e)
                }
                None => None,
            };
            let only = match named.get("only").copied().flatten() {
                Some(q) => Some(pred(q, cx)?),
                None => None,
            };
            // :rider (PRED MOD…): what a spell matching PRED this mana is spent on gets.
            let rider = match named.get("rider").copied().flatten() {
                Some(q) => {
                    let ql = list(q, ":rider (PRED MOD…)")?;
                    let (p, ms) = ql
                        .split_first()
                        .ok_or_else(|| Error { message: ":rider (PRED MOD…)".into(), span: q.span() })?;
                    let p = pred(p, cx)?;
                    let saved = cx.it.replace(Ty::Object);
                    let mods =
                        ms.iter().map(|m| super::modifications::modification(m, cx)).collect::<Result<Vec<_>, _>>();
                    cx.it = saved;
                    Some((p, mods?))
                }
                None => None,
            };
            let until = match named.get("until").copied().flatten() {
                None => None,
                Some(q) => Some(match atom(q, "end-of-turn or end-of-combat")? {
                    "end-of-turn" => tcg_ir::ManaLasts::EndOfTurn,
                    "end-of-combat" => tcg_ir::ManaLasts::EndOfCombat,
                    _ => return err(q, "end-of-turn or end-of-combat"),
                }),
            };
            // :when-spent (PRED BODY…): a triggered ability that triggers as this mana is spent on a spell
            // matching PRED, `it` that spell (603.7a).
            let when_spent = match named.get("when-spent").copied().flatten() {
                Some(q) => {
                    let ql = list(q, ":when-spent (PRED BODY…)")?;
                    let [p, body @ ..] = ql else { return err(q, ":when-spent (PRED BODY…)") };
                    if body.is_empty() {
                        return err(q, ":when-spent (PRED BODY…): what the triggered ability does");
                    }
                    // (One mana: "that mana" spent on two spells, or twice on one, would trigger per unit.)
                    let one = match &mana {
                        ManaSpec::Exactly(c) => c.generic + c.colored.iter().sum::<u32>() == 1,
                        _ => true,
                    };
                    if !one || times.is_some() {
                        return err(q, ":when-spent is for one mana: its ability triggers for each unit spent");
                    }
                    let spells = pred(p, cx)?;
                    let saved = cx.it.take();
                    let r = cx.scoped(|cx| {
                        let spell = cx.bind("it", Ty::Object, BindKind::Result);
                        let body = super::statements::block(body, cx)?;
                        let header = tcg_ir::Header::default();
                        Ok((spell, std::sync::Arc::new(tcg_ir::Program { header, body, binds: cx.kinds.clone() })))
                    });
                    cx.it = saved;
                    let (spell, program) = r?;
                    Some(Box::new(tcg_ir::WhenSpent { spells, spell, program }))
                }
                None => None,
            };
            Verb::AddMana { who, mana, times, only, rider, until, when_spent }
        }
        other => return err(x, format!("unknown statement `{other}`")),
    })
}
