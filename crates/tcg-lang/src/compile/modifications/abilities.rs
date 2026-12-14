//! Modifications (arch: language.ir.families): Abilities: layer 6 (613.1f).

use super::*;

/// The list forms of this subfamily (see `modification`); `None`: not one of them.
pub(super) fn modification_abilities(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<Mod>, Error> {
    mod_kit!(head, x, l => num, types, words);
    Ok(Some(match head {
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
                // become its parameters (arch: variants.grants.args).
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
        _ => return Ok(None),
    }))
}
