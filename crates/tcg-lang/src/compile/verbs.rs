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

pub(super) fn verb(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Verb, Error> {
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
        "move" => {
            let to = zone(
                named
                    .get("to")
                    .copied()
                    .flatten()
                    .ok_or_else(|| Error { message: "(move OBJECTS :to ZONE …)".into(), span: x.span() })?,
            )?;
            // An unknown position is an error, not "top" (a macro binding named like the value
            // once turned `:position bottom` into top silently).
            let place = match named.get("position").copied().flatten() {
                None => Place::Top,
                Some(v) => match v.atom() {
                    Some("top") => Place::Top,
                    Some("bottom") => Place::Bottom,
                    _ => return err(v, ":position top or :position bottom"),
                },
            };
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            };
            let cause = match named.get("cause").copied().flatten().and_then(Sx::atom) {
                Some("exile") => MoveCause::Exile,
                Some("mill") => MoveCause::Mill,
                _ => MoveCause::Effect,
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
            // 122.6: (move X :to battlefield :with-counters KIND N).
            let with_counters = match named.get("with-counters").copied().flatten() {
                Some(k) => {
                    if to != ZoneName::Battlefield {
                        return err(k, ":with-counters is for a move onto the battlefield (122.6)");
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
            Verb::Move {
                objs: objs(0, cx)?,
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
            }
        }
        "destroy" => Verb::Destroy { objs: objs(0, cx)?, regenerate: !named.contains_key("no-regenerate") },
        "remove-damage" => Verb::RemoveDamage(objs(0, cx)?),
        "remove-from-combat" => Verb::RemoveFromCombat(objs(0, cx)?),
        "exile-until" => Verb::ExileUntil(objs(0, cx)?),
        "phase-out" => Verb::PhaseOut(objs(0, cx)?),
        "skip-next-combat" => Verb::SkipNextCombat(typed(0, &[Ty::Player], cx)?),
        "reveal" => Verb::Reveal(objs(0, cx)?),
        "look-at" => Verb::LookAt { who: typed(0, &[Ty::Player], cx)?, objs: objs(1, cx)? },
        "play-free" => Verb::PlayFree(typed(0, &[Ty::Object], cx)?),
        // (cast-paying X (cost …)): cast X now for that cost instead of its mana cost.
        "cast-paying" => {
            let c = pos.get(1).ok_or_else(|| Error { message: "(cast-paying X (cost …))".into(), span: x.span() })?;
            Verb::CastPaying(typed(0, &[Ty::Object], cx)?, super::programs::cost(c, cx)?)
        }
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
        "retarget" => Verb::Retarget { spell: typed(0, &[Ty::Object], cx)?, to: typed(1, &[Ty::Object], cx)? },
        "end-turn" => Verb::EndTurn,
        "control-next-turn" => Verb::ControlNextTurn(typed(0, &[Ty::Player], cx)?),
        "flip-coin" => Verb::FlipCoin(typed(0, &[Ty::Player], cx)?),
        // (roll-die P N): 706.1, a roll of an N-sided die ("roll a d20"); `as` binds the result.
        "roll-die" => Verb::RollDie(typed(0, &[Ty::Player], cx)?, typed(1, &[Ty::Int], cx)?),
        // (create-tokens N (token "Name" FIELD…) [:under P])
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
            Verb::CreateTokens {
                def: Box::new(card),
                count: typed(0, &[Ty::Int], cx)?,
                under,
                tapped: named.contains_key("tapped") || named.contains_key("attacks"),
                attacking: named.contains_key("attacking") || named.contains_key("attacks"),
                attacks: attacks_opt(named, cx)?,
                pt,
            }
        }
        // (create-emblem (emblem "Name" ABILITY…) [:under P]) (114.1)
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
        // (create-token-copy OBJ [:count N] [:under P]) (707.2, 111.10)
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
                    .map(|x| super::mods::modification(x, cx))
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
        // 122.1: on permanents and/or players (poison counters, 122.1f).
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
        },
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
        "sacrifice" => Verb::Sacrifice(objs(0, cx)?),
        "add-counter-of-each-kind" => {
            Verb::AddCounterOfEachKind(typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?)
        }
        "discard" => Verb::Discard(objs(0, cx)?),
        // (counter SPELL [:to exile]) (701.6a)
        "counter" => Verb::Counter(
            typed(0, &[Ty::Object], cx)?,
            match named.get("to").copied().flatten() {
                Some(z) => Some(zone(z)?),
                None => None,
            },
        ),
        // (win-game P) (104.2b)
        "win-game" => Verb::WinGame(typed(0, &[Ty::Player], cx)?),
        // 726.1: (become-monarch P)
        "become-monarch" => Verb::BecomeMonarch(typed(0, &[Ty::Player], cx)?),
        // (extra-turn PLAYER): "take an extra turn after this one" (500.7).
        "extra-turn" => Verb::ExtraTurn(typed(0, &[Ty::Player], cx)?),
        // (remove-counters OBJECTS KIND N) (122.8)
        "remove-counters" => Verb::RemoveCounters {
            objs: objs(0, cx)?,
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(remove-counters OBJ KIND N)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
            n: typed(2, &[Ty::Int], cx)?,
        },
        "draw" => Verb::Draw { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        "damage" => Verb::Damage {
            source: typed(0, &[Ty::Object], cx)?,
            amount: typed(1, &[Ty::Int], cx)?,
            to: typed(2, &[Ty::Object, Ty::Player, Ty::Target], cx)?,
            unpreventable: named.contains_key("unpreventable"),
        },
        "unattach" => Verb::Unattach(objs(0, cx)?),
        "transform" => Verb::Transform(objs(0, cx)?),
        "turn-face-down" => Verb::TurnFace { objs: objs(0, cx)?, down: true },
        // (manifest OBJS), (cloak OBJS): 701.40a, 701.58a.
        "manifest" => Verb::PutFaceDown { objs: objs(0, cx)?, cloak: false },
        "cloak" => Verb::PutFaceDown { objs: objs(0, cx)?, cloak: true },
        "turn-face-up" => Verb::TurnFace { objs: objs(0, cx)?, down: false },
        // (attach AURA OBJECT-OR-PLAYER)
        "attach" => Verb::Attach { what: typed(0, &[Ty::Object], cx)?, to: typed(1, &[Ty::Object, Ty::Player], cx)? },
        "exile-linked" => Verb::ExileLinked { objs: objs(0, cx)?, face_down: named.contains_key("face-down") },
        "gain-life" => Verb::GainLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        "lose-life" => Verb::LoseLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        "shuffle" => Verb::Shuffle(typed(0, &[Ty::Player], cx)?),
        "tap" => Verb::Tap(objs(0, cx)?),
        // 723.3a, 723.3b
        "prepare" => Verb::Prepare(objs(0, cx)?),
        "plot" => Verb::Plot(objs(0, cx)?),
        // (become-saddled X [:by C]): C, the creatures tapped to pay the saddle cost (702.171c).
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
        // (keyword-action P NAME): P performed this keyword action (for its triggers).
        "keyword-action" => {
            let n = pos.get(1).ok_or_else(|| Error { message: "(keyword-action P NAME)".into(), span: x.span() })?;
            Verb::KeywordAction(typed(0, &[Ty::Player], cx)?, atom(n, "an action")?.to_string())
        }
        // 702.95a: (pair A B)
        "pair" => Verb::Pair(typed(0, &[Ty::Object], cx)?, objs(1, cx)?),
        "unprepare" => Verb::Unprepare(objs(0, cx)?),
        "untap" => Verb::Untap(objs(0, cx)?),
        "add-mana" => {
            let who = typed(0, &[Ty::Player], cx)?;
            let m = pos.get(1).ok_or_else(|| Error { message: "(add-mana P MANA)".into(), span: x.span() })?;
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
            Verb::AddMana { who, mana, times, only }
        }
        other => return err(x, format!("unknown statement `{other}`")),
    })
}
