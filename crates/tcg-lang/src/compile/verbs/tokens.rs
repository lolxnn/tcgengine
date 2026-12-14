//! Verbs (arch: language.ir.families): Tokens and copies (111, 707).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_tokens(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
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
        _ => return Ok(None),
    }))
}
