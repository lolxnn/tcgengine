//! Expressions and predicates (ir-v2 §7): values, object sets, comparisons, selectors.

use super::*;

pub(super) fn expr(x: &Sx, cx: &mut Cx) -> Result<(Expr, Ty), Error> {
    if let Some(a) = x.atom() {
        if let Ok(n) = a.parse::<i64>() {
            return Ok((Expr::Int(n), Ty::Int));
        }
        // A mana cost literal ({2}{U}).
        if a.starts_with('{') {
            return Ok((Expr::Mana(mana(x)?), Ty::Mana));
        }
        return match a {
            "this" => Ok((Expr::This, Ty::Object)),
            // 107.3: X, unless a binding named `x` is in scope.
            "x" if cx.lookup("x").is_none() => Ok((Expr::X, Ty::Int)),
            "it" if cx.it.is_some() => Ok((Expr::It, cx.it.expect("it"))),
            "you" => Ok((Expr::You, Ty::Player)),
            "true" => Ok((Expr::Bool(true), Ty::Bool)),
            "false" => Ok((Expr::Bool(false), Ty::Bool)),
            _ => {
                if let Some((b, t)) = cx.lookup(a) {
                    Ok((Expr::Var(b), t))
                } else if let Some(m) = cx.prelude.selectors.get(a).cloned() {
                    selector_call(&m, &[], x, cx)
                } else {
                    err(x, format!("`{a}` is not bound"))
                }
            }
        };
    }
    let l = list(x, "an expression")?;
    let head = x.head().ok_or_else(|| Error { message: "expression".into(), span: x.span() })?;
    if let Some(m) = cx.prelude.selectors.get(head).cloned() {
        return selector_call(&m, &l[1..], x, cx);
    }
    let one = |cx: &mut Cx, want: &[Ty]| -> Result<Expr, Error> {
        let a = l.get(1).ok_or_else(|| Error { message: format!("({head} …)"), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, want, &format!("{want:?}"))?;
        Ok(e)
    };
    let b = Box::new;
    Ok(match head {
        "players" => (Expr::Players, Ty::Players),
        "defending-players" => (Expr::DefendingPlayers, Ty::Players),
        // (card-types-among OBJS): the number of different card types among them (205.2a).
        "colors-among" => (Expr::ColorsAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        "card-types-among" => (Expr::CardTypesAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        // (names-among SET): "differently named", "with different names" (201.2b).
        "names-among" => (Expr::NamesAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        "counter-kinds" => (Expr::CounterKinds(b(one(cx, &[Ty::Object])?)), Ty::Int),
        // (party-size P) (700.8).
        "party-size" => (Expr::PartySize(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Int),
        // (devotion PLAYER COLOR [COLOR]) (700.5).
        "devotion" => {
            let p =
                l.get(1).ok_or_else(|| Error { message: "(devotion PLAYER COLOR [COLOR])".into(), span: x.span() })?;
            let (pe, pt) = expr(p, cx)?;
            expect(p, pt, &[Ty::Player, Ty::Players], "a player")?;
            let cs = super::mods::colors(&l[2..])?;
            if cs.is_empty() || cs.len() > 2 || cs.iter().any(|&c| c > 4) {
                return err(x, "(devotion PLAYER COLOR [COLOR]): one or two colors");
            }
            (Expr::Devotion(b(pe), cs.iter().fold(0u8, |m, &c| m | (1 << c))), Ty::Int)
        }
        // (except PLAYERS PLAYERS): "each other opponent".
        "except" => {
            let mut part = |i: usize| -> Result<Expr, Error> {
                let a = l.get(i).ok_or_else(|| Error { message: "(except PLAYERS PLAYERS)".into(), span: x.span() })?;
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Player, Ty::Players], "players")?;
                Ok(e)
            };
            let (a, c) = (part(1)?, part(2)?);
            (Expr::PlayersExcept(b(a), b(c)), Ty::Players)
        }
        "opponents" => {
            let of = if l.len() > 1 { one(cx, &[Ty::Player])? } else { Expr::You };
            (Expr::Opponents(b(of)), Ty::Players)
        }
        // A target that may be a player ("target player or planeswalker"): a player is their own
        // ("creatures controlled by that player or by that planeswalker's controller").
        "controller-of" => (Expr::ControllerOf(b(one(cx, &[Ty::Object, Ty::Target])?)), Ty::Player),
        // 702.95b: (paired-with X), the creature X is paired with.
        "paired-with" => (Expr::PairedWith(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        // 702.171c: (saddlers X), the creatures that saddled X this turn.
        "saddlers" => (Expr::Saddlers(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        // 709.5c: (unlocked-doors OBJECTS)
        "unlocked-doors" => (Expr::UnlockedDoors(b(one(cx, &[Ty::Objects, Ty::Object])?)), Ty::Int),
        // 702.40a: (cast-before SPELL), the spells cast before it this turn.
        "cast-before" => (Expr::CastBefore(b(one(cx, &[Ty::Object])?)), Ty::Int),
        // 601.2h: (mana-spent X [COLOR] [:from PRED]), the mana spent to cast X (of that color;
        // produced by a source matching PRED as it was then, 106.3: "mana from a Treasure").
        "mana-spent" => {
            let o = l.get(1).ok_or_else(|| Error { message: "(mana-spent X [COLOR])".into(), span: x.span() })?;
            let (e, t) = expr(o, cx)?;
            expect(o, t, &[Ty::Object], "an object")?;
            let (from, rest) = match l.iter().position(|a| a.atom() == Some(":from")) {
                Some(i) => {
                    let p = l.get(i + 1).ok_or_else(|| Error { message: ":from PRED".into(), span: x.span() })?;
                    (Some(pred(p, cx)?), &l[..i])
                }
                None => (None, l),
            };
            if rest.len() > 3 {
                return err(x, "(mana-spent X [COLOR] [:from PRED])");
            }
            let color = match rest.get(2).and_then(Sx::atom) {
                None => None,
                Some("colorless") => Some(5),
                Some(c) => Some(
                    ["white", "blue", "black", "red", "green"]
                        .iter()
                        .position(|n| *n == c)
                        .ok_or_else(|| Error { message: "a color or colorless".into(), span: x.span() })?
                        as u8,
                ),
            };
            (Expr::ManaSpent(b(e), color, from), Ty::Int)
        }
        // 120.10: (excess-damage X), "the excess damage dealt this way".
        "excess-damage" => (Expr::ExcessDamage(b(one(cx, &[Ty::Object, Ty::Objects, Ty::Target])?)), Ty::Int),
        "owner-of" => (Expr::OwnerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        "permanents" => (
            Expr::Objects { zones: vec![ZoneName::Battlefield], owner: None, pred: pred_opt(l.get(1), cx)? },
            Ty::Objects,
        ),
        "spells" => {
            (Expr::Objects { zones: vec![ZoneName::Stack], owner: None, pred: pred_opt(l.get(1), cx)? }, Ty::Objects)
        }
        "cards-in" => {
            let (p, pt) = expr(
                l.get(1).ok_or_else(|| Error { message: "(cards-in P ZONE [PRED])".into(), span: x.span() })?,
                cx,
            )?;
            expect(&l[1], pt, &[Ty::Player, Ty::Players], "players")?;
            let z =
                zone(l.get(2).ok_or_else(|| Error { message: "(cards-in P ZONE [PRED])".into(), span: x.span() })?)?;
            (Expr::Objects { zones: vec![z], owner: Some(b(p)), pred: pred_opt(l.get(3), cx)? }, Ty::Objects)
        }
        // Objects in a zone, every player's (ir-v2 §7.3 `objects`).
        "objects" => {
            let zs = l.get(1).ok_or_else(|| Error { message: "(objects ZONE|any [PRED])".into(), span: x.span() })?;
            // `any`: every zone (a rule that applies "in every zone", e.g. Pithing Needle).
            let zones = if zs.atom() == Some("any") {
                vec![
                    ZoneName::Battlefield,
                    ZoneName::Stack,
                    ZoneName::Hand,
                    ZoneName::Graveyard,
                    ZoneName::Exile,
                    ZoneName::Library,
                ]
            } else {
                vec![zone(zs)?]
            };
            (Expr::Objects { zones, owner: None, pred: pred_opt(l.get(2), cx)? }, Ty::Objects)
        }
        "chosen" => (Expr::Chosen, Ty::Int),
        "linked" => (Expr::Linked, Ty::Objects),
        // (some-player NAME PLAYERS COND), (max-over NAME PLAYERS EXPR)
        // (some-player NAME PLAYERS COND), (max-over NAME SET EXPR), (sum-over NAME SET EXPR)
        "some-player" | "max-over" | "sum-over" => {
            let [_, n, set, body] = l else { return err(x, format!("({head} NAME SET EXPR)")) };
            let (over, t) = expr(set, cx)?;
            let elem = match (head, t) {
                (_, Ty::Players) => Ty::Player,
                ("max-over" | "sum-over", Ty::Objects) => Ty::Object,
                _ => return err(set, "players (or objects for max-over / sum-over)"),
            };
            let kind = if elem == Ty::Object { BindKind::Live } else { BindKind::Result };
            cx.scoped(|cx| {
                let bind = cx.bind(atom(n, "name")?, elem, kind);
                let (e, t) = expr(body, cx)?;
                match head {
                    "some-player" => {
                        expect(body, t, &[Ty::Bool], "a condition")?;
                        Ok((Expr::SomePlayer { bind, over: b(over), cond: b(e) }, Ty::Bool))
                    }
                    "max-over" => {
                        expect(body, t, &[Ty::Int], "a number")?;
                        Ok((Expr::MaxOver { bind, over: b(over), value: b(e) }, Ty::Int))
                    }
                    _ => {
                        expect(body, t, &[Ty::Int], "a number")?;
                        Ok((Expr::SumOver { bind, over: b(over), value: b(e) }, Ty::Int))
                    }
                }
            })?
        }
        "active-player" => (Expr::ActivePlayer, Ty::Player),
        "your-turn" => (Expr::YourTurn, Ty::Bool),
        // 702.33d: (kicked)
        "kicked" => (Expr::Kicked, Ty::Bool),
        // 726: (is-monarch P)
        "is-monarch" => (Expr::IsMonarch(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        // 202.1: (mana-cost-of OBJECT)
        "mana-cost-of" => (Expr::ManaCostOf(b(one(cx, &[Ty::Object])?)), Ty::Mana),
        // (mana-times COST N): COST paid N times over, as one cost (702.24a).
        "mana-times" => {
            let (m, n) = (l.get(1), l.get(2));
            let (Some(m), Some(n)) = (m, n) else { return err(x, "(mana-times COST N)") };
            let (me, mt) = expr(m, cx)?;
            expect(m, mt, &[Ty::Mana], "a mana cost")?;
            let (ne, nt) = expr(n, cx)?;
            expect(n, nt, &[Ty::Int], "a number")?;
            (Expr::ManaTimes(b(me), b(ne)), Ty::Mana)
        }
        // (can-search P): the players among P who can search libraries (701.23).
        "can-search" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(can-search P)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "players")?;
            (Expr::CanSearch(b(e)), Ty::Players)
        }
        // (defending-player [ATTACKER]): of this creature, or of the given attacker.
        "defending-player" if l.len() > 1 => (Expr::DefendingPlayerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        "defending-player" => (Expr::DefendingPlayer, Ty::Player),
        // (library-until P PRED): from the top of P's library down to the first card matching PRED.
        "library-until" => {
            let p = one(cx, &[Ty::Player])?;
            let q =
                pred(l.get(2).ok_or_else(|| Error { message: "(library-until P PRED)".into(), span: x.span() })?, cx)?;
            (Expr::LibraryUntil(b(p), q), Ty::Objects)
        }
        // (this-turn PATTERN): the number of this turn's events matching a trigger pattern; its
        // names are local to it.
        "this-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(this-turn PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            (Expr::ThisTurn(Box::new(p)), Ty::Int)
        }
        "last-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(last-turn PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            (Expr::LastTurn(Box::new(p)), Ty::Int)
        }
        "attack-target" => (Expr::AttackTarget(b(one(cx, &[Ty::Object])?)), Ty::Target),
        "mana-potential" => (Expr::ManaPotential(b(one(cx, &[Ty::Player])?)), Ty::Int),
        // (during STEP): the current step is STEP.
        "during" => {
            let st = l.get(1).ok_or_else(|| Error { message: "(during STEP)".into(), span: x.span() })?;
            (Expr::During(step_named(st)?), Ty::Bool)
        }
        "life-gained-this-turn" => (Expr::LifeThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?), true), Ty::Int),
        "life-lost-this-turn" => (Expr::LifeThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?), false), Ty::Int),
        "dealt-damage-this-turn" => (Expr::DealtDamageThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Bool),
        "players-or" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(players-or OBJECTS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Objects], "objects")?;
            (Expr::PlayersOrObjects { players: true, objects: b(e) }, Ty::Targets)
        }
        // (commanders-of P): 903.3e, P's commanders in any zone; (commander-casts P): 903.8.
        "commanders-of" => (Expr::CommandersOf(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Objects),
        "commander-casts" => {
            (Expr::CommanderCasts(b(one(cx, &[Ty::Player, Ty::Players, Ty::Object, Ty::Objects])?)), Ty::Int)
        }
        "top-of-library" => {
            let (p, pt) = expr(&l[1], cx)?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) =
                expr(l.get(2).ok_or_else(|| Error { message: "(top-of-library P N)".into(), span: x.span() })?, cx)?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            (Expr::TopOfLibrary(b(p), b(n)), Ty::Objects)
        }
        // (life-can-change P) (119.8; 701.12a: an exchange with a life total needs it)
        "life-can-change" => (Expr::LifeCanChange(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        // (bottom-of-library P N) (401.2)
        "bottom-of-library" => {
            let (p, pt) = expr(&l[1], cx)?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) =
                expr(l.get(2).ok_or_else(|| Error { message: "(bottom-of-library P N)".into(), span: x.span() })?, cx)?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            (Expr::BottomOfLibrary(b(p), b(n)), Ty::Objects)
        }
        "count" => (Expr::Count(b(one(cx, &[Ty::Objects, Ty::Players, Ty::Targets])?)), Ty::Int),
        "power" => (Expr::Power(b(one(cx, &[Ty::Object])?)), Ty::Int),
        "toughness" => (Expr::Toughness(b(one(cx, &[Ty::Object])?)), Ty::Int),
        "mana-value" => (Expr::ManaValue(b(one(cx, &[Ty::Object])?)), Ty::Int),
        "life" => (Expr::Life(b(one(cx, &[Ty::Player])?)), Ty::Int),
        // (exists X): a nonempty set, or a player or object that's there (a target still legal).
        "exists" => {
            (Expr::Exists(b(one(cx, &[Ty::Objects, Ty::Players, Ty::Targets, Ty::Player, Ty::Object])?)), Ty::Bool)
        }
        "enchanted" => (Expr::Enchanted, Ty::Object),
        "enchanted-player" => (Expr::EnchantedPlayer, Ty::Player),
        // The counters of KIND on an object or a player; KIND `any` counts every kind.
        "counters" => {
            let o = one(cx, &[Ty::Object, Ty::Player])?;
            let k = atom(
                l.get(2).ok_or_else(|| Error { message: "(counters OBJ KIND)".into(), span: x.span() })?,
                "counter kind",
            )?;
            (Expr::Counters(b(o), k.to_string()), Ty::Int)
        }
        "new-object" => (Expr::NewObject(b(one(cx, &[Ty::Object])?)), Ty::Object),
        "holds" => {
            let o = one(cx, &[Ty::Object])?;
            let p = pred(l.get(2).ok_or_else(|| Error { message: "(holds OBJECT PRED)".into(), span: x.span() })?, cx)?;
            (Expr::Holds(b(o), p), Ty::Bool)
        }
        // 608.2h: (was OBJECT PRED), as it is or as it last existed.
        "was" => {
            let o = one(cx, &[Ty::Object])?;
            let p = pred(l.get(2).ok_or_else(|| Error { message: "(was OBJECT PRED)".into(), span: x.span() })?, cx)?;
            (Expr::Was(b(o), p), Ty::Bool)
        }
        "not" => (Expr::Not(b(one(cx, &[Ty::Bool])?)), Ty::Bool),
        // 601.2d: (share TARGETS T)
        "share" => {
            let [_, ts, t] = l else { return err(x, "(share TARGETS T)") };
            let (te, _) = expr(ts, cx)?;
            let Expr::Var(b0) = te else { return err(ts, "a divided target binding") };
            let shares = cx
                .shares
                .iter()
                .find(|p| p.0 == b0)
                .map(|p| p.1)
                .ok_or_else(|| Error { message: "that target slot has no division".into(), span: ts.span() })?;
            let (target, _) = expr(t, cx)?;
            (Expr::Share { shares, target: b(target) }, Ty::Int)
        }
        "+" | "-" | "*" | "/" | "<" | "<=" | "=" | ">=" | ">" => {
            let [_, a, c] = l else { return err(x, format!("({head} A B)")) };
            let (ea, ta) = expr(a, cx)?;
            let (ec, tc) = expr(c, cx)?;
            expect(a, ta, &[Ty::Int], "a number")?;
            expect(c, tc, &[Ty::Int], "a number")?;
            match head {
                "+" => (Expr::Add(b(ea), b(ec)), Ty::Int),
                "-" => (Expr::Sub(b(ea), b(ec)), Ty::Int),
                "*" => (Expr::Mul(b(ea), b(ec)), Ty::Int),
                "/" => (Expr::Div(b(ea), b(ec)), Ty::Int),
                op => (Expr::Compare(cmp(op), b(ea), b(ec)), Ty::Bool),
            }
        }
        // (abilities [activated|triggered]): abilities on the stack ("target spell or ability":
        // (union (spells) (abilities))).
        "abilities" => {
            let k = match l.get(1).map(|a| atom(a, "activated or triggered")).transpose()? {
                None => 0,
                Some("activated") => 1,
                Some("triggered") => 2,
                Some(_) => return err(x, "(abilities [activated|triggered])"),
            };
            (Expr::StackAbilities(k), Ty::Objects)
        }
        "union" => {
            let mut parts = Vec::new();
            for a in &l[1..] {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Objects], "objects")?;
                parts.push(e);
            }
            (Expr::Union(parts), Ty::Objects)
        }
        "and" | "or" => {
            let mut parts = Vec::new();
            for a in &l[1..] {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Bool], "a condition")?;
                parts.push(e);
            }
            (if head == "and" { Expr::And(parts) } else { Expr::Or(parts) }, Ty::Bool)
        }
        other => return err(x, format!("unknown expression `{other}`")),
    })
}

pub(super) fn selector_call(m: &Macro, args_: &[Sx], at: &Sx, cx: &mut Cx) -> Result<(Expr, Ty), Error> {
    cx.enter(at)?;
    let body = expand(m, args_, at, &mut cx.fresh)?;
    let [e] = &body[..] else { return err(at, "a selector expands to one expression") };
    let r = expr(e, cx);
    cx.depth -= 1;
    r
}

pub(super) fn cmp(op: &str) -> Cmp {
    match op {
        "<" => Cmp::Lt,
        "<=" => Cmp::Le,
        "=" => Cmp::Eq,
        ">=" => Cmp::Ge,
        _ => Cmp::Gt,
    }
}

pub(super) fn pred_opt(x: Option<&Sx>, cx: &mut Cx) -> Result<Pred, Error> {
    match x {
        None => Ok(Pred::Any),
        Some(p) => pred(p, cx),
    }
}

/// ir-v2 §7.4
pub(super) fn pred(x: &Sx, cx: &mut Cx) -> Result<Pred, Error> {
    if let Some(a) = x.atom() {
        // A keyword's predicate parameter shadows a built-in predicate of the same name (a
        // parameter named `other` once silently meant "other than this").
        if let Some((b, Ty::Pred)) = cx.lookup(a) {
            return Ok(Pred::Param(Box::new(Expr::Var(b))));
        }
        return Ok(match a {
            "any" => Pred::Any,
            "tapped" => Pred::Tapped,
            "prepared" => Pred::Prepared,
            "paired" => Pred::Paired,
            "saddled" => Pred::Saddled,
            "plotted" => Pred::Plotted,
            "damaged-this-turn" => Pred::DamagedThisTurn,
            "colorless" => Pred::ColorCount(0, 0),
            "monocolored" => Pred::ColorCount(1, 1),
            "multicolored" => Pred::ColorCount(2, 5),
            "phyrexian-mana" => Pred::PhyrexianMana,
            "token" => Pred::Token,
            "transformed" => Pred::Transformed,
            "untapped" => Pred::Untapped,
            "drawn-this-turn" => Pred::DrawnThisTurn,
            "other" => Pred::Other,
            "enchanted" => Pred::Enchanted,
            "modified" => Pred::Modified,
            "unblocked" => Pred::Unblocked,
            "spell" => Pred::Spell,
            "commander" => Pred::Commander,
            "attacking" => Pred::Attacking,
            "blocking" => Pred::Blocking,
            "creature" | "land" | "artifact" | "enchantment" | "instant" | "sorcery" | "planeswalker" | "battle" => {
                Pred::Type(CardType::parse(a).expect("known type"))
            }
            _ => return err(x, format!("unknown predicate `{a}`")),
        });
    }
    let l = list(x, "a predicate")?;
    let head = x.head().unwrap_or("");
    let arg = |i: usize| l.get(i).ok_or_else(|| Error { message: format!("({head} …)"), span: x.span() });
    let b = Box::new;
    Ok(match head {
        "type" => Pred::Type(
            CardType::parse(atom(arg(1)?, "type")?)
                .ok_or_else(|| Error { message: "unknown card type".into(), span: x.span() })?,
        ),
        "supertype" => Pred::Supertype(
            Supertype::parse(atom(arg(1)?, "supertype")?)
                .ok_or_else(|| Error { message: "unknown supertype".into(), span: x.span() })?,
        ),
        "subtype" => Pred::Subtype(atom(arg(1)?, "subtype")?.to_lowercase()),
        // 301.5a: attached to OBJ (any of a set).
        "attached-to" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], "objects or players")?;
            Pred::AttachedTo(b(e))
        }
        "controlled-by" | "owned-by" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Player, Ty::Players], "players")?;
            if head == "controlled-by" { Pred::ControlledBy(b(e)) } else { Pred::OwnedBy(b(e)) }
        }
        "is" | "same-name-as" => {
            let (e, t) = expr(arg(1)?, cx)?;
            // `is` tests membership: one object, or any of a set.
            expect(arg(1)?, t, &[Ty::Object, Ty::Target, Ty::Objects, Ty::Targets], "an object or a set")?;
            if head == "is" { Pred::Is(b(e)) } else { Pred::SameNameAs(b(e)) }
        }
        "power" | "toughness" | "mana-value" => {
            let op = cmp(atom(arg(1)?, "comparison")?);
            let (e, t) = expr(arg(2)?, cx)?;
            expect(arg(2)?, t, &[Ty::Int], "a number")?;
            match head {
                "power" => Pred::Power(op, b(e)),
                "toughness" => Pred::Toughness(op, b(e)),
                _ => Pred::ManaValue(op, b(e)),
            }
        }
        "and" | "or" => {
            let parts = l[1..].iter().map(|p| pred(p, cx)).collect::<Result<Vec<_>, _>>()?;
            if head == "and" { Pred::And(parts) } else { Pred::Or(parts) }
        }
        "not" => Pred::Not(Box::new(pred(arg(1)?, cx)?)),
        // (counters KIND OP N)
        "counters" => {
            let k = atom(arg(1)?, "counter kind")?.to_string();
            let op = cmp(atom(arg(2)?, "comparison")?);
            let (e, t) = expr(arg(3)?, cx)?;
            expect(arg(3)?, t, &[Ty::Int], "a number")?;
            Pred::Counters(k, op, b(e))
        }
        "has" => {
            let k = atom(arg(1)?, "keyword")?;
            if !cx.prelude.is_keyword(k) {
                return err(x, format!("unknown keyword `{k}`"));
            }
            Pred::Has(k.to_string())
        }
        // (arrived-this-turn [:from ZONE] [:discarded]): 400.7, put into its zone this turn.
        "arrived-this-turn" => {
            let (pos, named) = args(&l[1..], &["discarded"]);
            if !pos.is_empty() {
                return err(x, "(arrived-this-turn [:from ZONE] [:discarded])");
            }
            let from = named.get("from").copied().flatten().map(zone).transpose()?;
            Pred::ArrivedThisTurn { from, discarded: named.contains_key("discarded") }
        }
        "color" => Pred::Color(colors(&l[1..2])?[0]),
        "name" => match l.get(1) {
            Some(Sx::Str(n, _)) => Pred::NameIs(n.clone()),
            _ => return err(x, "(name \"Card Name\")"),
        },
        // (targets PRED): a spell or ability that targets an object matching PRED (115.10).
        "targets" => Pred::Targets(Box::new(pred(arg(1)?, cx)?)),
        // (targets-only PRED): exactly one target, an object matching PRED.
        "targets-only" => Pred::TargetsOnly(Box::new(pred(arg(1)?, cx)?)),
        // (could-target SPELL): a legal candidate for one of SPELL's targets (115.1).
        "could-target" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object], "a spell")?;
            Pred::CouldTarget(b(e))
        }
        "shares-type-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects], "objects")?;
            Pred::SharesTypeWith(b(e))
        }
        "shares-creature-type-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects], "objects")?;
            Pred::SharesCreatureTypeWith(b(e))
        }
        "shares-color-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object], "an object")?;
            Pred::SharesColorWith(b(e))
        }
        // (type-value V): has the permanent type V names (110.4).
        "type-value" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Int], "a chosen type")?;
            Pred::TypeValue(b(e))
        }
        "subtype-value" | "dealt-damage-by" => {
            let (e, _) = expr(arg(1)?, cx)?;
            if head == "subtype-value" { Pred::SubtypeValue(b(e)) } else { Pred::DealtDamageBy(b(e)) }
        }
        "in-zone" => Pred::InZone(zone(arg(1)?)?),
        // 118.9: (cast-via NAME), cast with the named alternative cost.
        "cast-via" => Pred::CastVia(atom(arg(1)?, "a cost name")?.to_string()),
        // 601.2a: (cast-from ZONE), a spell cast from that zone.
        "cast-from" => Pred::CastFrom(zone(arg(1)?)?),
        "color-is" | "named" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Int], "a value")?;
            if head == "color-is" { Pred::ColorIs(b(e)) } else { Pred::Named(b(e)) }
        }
        other => return err(x, format!("unknown predicate `{other}`")),
    })
}

/// A step's name (500.1).
pub(super) fn step_named(st: &Sx) -> Result<StepName, Error> {
    Ok(match atom(st, "step")? {
        "untap" => StepName::Untap,
        "upkeep" => StepName::Upkeep,
        "draw" => StepName::Draw,
        "precombat-main" => StepName::PrecombatMain,
        "beginning-of-combat" => StepName::BeginningOfCombat,
        "declare-attackers" => StepName::DeclareAttackers,
        "declare-blockers" => StepName::DeclareBlockers,
        "combat-damage" => StepName::CombatDamage,
        "end-of-combat" => StepName::EndOfCombat,
        "postcombat-main" => StepName::PostcombatMain,
        "end" => StepName::End,
        "cleanup" => StepName::Cleanup,
        s => return err(st, format!("unknown step {s}")),
    })
}
