//! Cost parts (118, arch: language.ir.families): `(cost …)` and its parts, mana costs.

use super::*;

pub(super) fn mana(x: &Sx) -> Result<ManaCost, Error> {
    let a = atom(x, "mana cost like {1}{R}")?;
    ManaCost::parse(a).ok_or_else(|| Error { message: format!("unsupported mana cost {a}"), span: x.span() })
}
/// A cost outside any ability, with no name in scope (a bestow cost, 702.103a).
pub(super) fn constant_cost(x: &Sx, prelude: &Prelude) -> Result<Cost, Error> {
    let mut cx = Cx::new(prelude, HashMap::new());
    let c = cost(x, &mut cx)?;
    cx.unread()?;
    Ok(c)
}
pub(super) fn cost(x: &Sx, cx: &mut Cx) -> Result<Cost, Error> {
    if x.head() != Some("cost") {
        return err(x, "(cost …)");
    }
    let mut c = Cost::default();
    for part in &list(x, "cost")?[1..] {
        if part.atom().is_some_and(|a| a.starts_with('{')) {
            // (With a waterbend part's mana, written before it or after.)
            c.mana.get_or_insert_with(Default::default).add(&mana(part)?);
            continue;
        }
        let l = list(part, "a cost component")?;
        super::signature::check("costs", part)?;
        let (pos, named) = args(&l[1..], &[]);
        let count = |cx: &Cx| -> Result<u32, Error> {
            let _ = cx;
            match named.get("count").copied().flatten() {
                None => Ok(1),
                Some(n) => n
                    .atom()
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| Error { message: ":count N".into(), span: n.span() }),
            }
        };
        match part.head().unwrap_or("") {
            //: (tap)
            //: {T}: tap this permanent (107.5). It must be untapped and, if it is a creature without haste,
            //: under its controller's control since their turn began (302.6, 702.10c).
            "tap" => c.parts.push(CostPart::Tap),
            //: (exert)
            //: "Exert this creature": exert this permanent (701.43a): it doesn't untap during its controller's
            //: next untap step, and "whenever you exert" triggers (`(performs x PRED :action exert)`). It may
            //: be tapped or exerted already (701.43b), but must be on the battlefield (701.43c).
            "exert" => c.parts.push(CostPart::Exert),
            //: (tap-power NAME SET N)
            //: Tap any number of untapped permanents of SET with total power N or more: the cost of crew
            //: (702.122a). NAME is the ones tapped.
            "tap-power" => {
                let [name, set, n] = pos[..] else { return err(part, "(tap-power NAME SET N)") };
                let (from, ty) = expr(set, cx)?;
                if ty != Ty::Objects {
                    return err(set, "expected a set of objects");
                }
                let (power, t) = expr(n, cx)?;
                expect(n, t, &[Ty::Int], "a number")?;
                let bind = cx.bind_name(name, Ty::Objects, BindKind::Live, Blank::Allowed)?;
                c.parts.push(CostPart::TapPower { bind, from, power });
            }
            //: (given COST)
            //: The whole cost given by a keyword's cost parameter ("ward—pay 3 life", 702.21a), written as its
            //: payer would write it: `you` is the player paying. It must be the only part of its cost, except in
            //: an `alternative-cost`, where every part is the caster's: there it joins the other parts
            //: ("paying [cost] and returning an unblocked creature you control", 702.190a).
            "given" => {
                let a = pos.first().ok_or_else(|| Error { message: "(given COST)".into(), span: part.span() })?;
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Cost], "a cost parameter")?;
                let givens = list(x, "cost")?.iter().filter(|p| p.head() == Some("given")).count();
                if givens > 1 || (!cx.alt_cost && list(x, "cost")?.len() != 2) {
                    return err(part, "(given COST) is the whole cost: it is paid as its payer would write it");
                }
                c.parts.push(CostPart::Given(e));
            }
            //: (mana EXPR)
            //: A mana cost given by an expression (a keyword's mana parameter, `(mana-cost-of c)`), added to
            //: the mana to pay; it may read what another part of the cost chose.
            "mana" => {
                let a = pos.first().ok_or_else(|| Error { message: "(mana EXPR)".into(), span: part.span() })?;
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Mana], "a mana cost")?;
                c.parts.push(CostPart::Mana(e));
            }
            //: (pay-life N)
            //: Pay N life, a number or an expression read as the cost is paid. Payable only with that much life
            //: (119.4), and not by a player who can't pay life (119.8).
            "pay-life" => {
                let a = pos.first().ok_or_else(|| Error { message: "(pay-life N)".into(), span: part.span() })?;
                match a.atom().and_then(|a| a.parse().ok()) {
                    Some(n) => c.parts.push(CostPart::PayLife(n)),
                    None => {
                        let (e, t) = expr(a, cx)?;
                        expect(a, t, &[Ty::Int], "an amount of life")?;
                        c.parts.push(CostPart::PayLifeExpr(e));
                    }
                }
            }
            //: (pay-energy N)
            //: Pay N {E}, a number or an expression read as the cost is paid: remove that many energy counters
            //: from the paying player (107.14); payable only if they have that many (118.3). "You get {E}{E}" is
            //: `(put-counters you energy 2)`; "the amount of {E} you have" is `(counters you energy)`.
            "pay-energy" => {
                let a = pos.first().ok_or_else(|| Error { message: "(pay-energy N)".into(), span: part.span() })?;
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Int], "an amount of energy")?;
                c.parts.push(CostPart::PayEnergy(e));
            }
            //: (mill N)
            //: Mill N cards, a literal number (701.17a); payable only with N cards in the library (701.17b).
            "mill" => c.parts.push(CostPart::Mill(
                pos.first()
                    .and_then(|a| a.atom())
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| Error { message: "(mill N)".into(), span: part.span() })?,
            )),
            //: (remove-counters KIND N)
            //: Remove N counters of that kind (a literal number) from this permanent; payable only if they are
            //: there (118.3).
            "remove-counters" => {
                let k = pos
                    .first()
                    .and_then(|a| a.atom())
                    .ok_or_else(|| Error { message: "(remove-counters KIND N)".into(), span: part.span() })?;
                let n = pos
                    .get(1)
                    .and_then(|a| a.atom())
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| Error { message: "(remove-counters KIND N)".into(), span: part.span() })?;
                c.parts.push(CostPart::RemoveCounters { kind: k.to_string(), n });
            }
            //: (remove-counters-from SET N [:one])
            //: Remove N counters, each of any kind the payer chooses, from among the permanents of SET (118.3); `:one`:
            //: all from one of them. N is a number, or `x`, announced (601.2b).
            "remove-counters-from" => {
                let [set, n] = pos[..] else { return err(part, "(remove-counters-from SET N [:one])") };
                let (from, t) = expr(set, cx)?;
                expect(set, t, &[Ty::Objects, Ty::Object], "objects")?;
                let (n, t) = expr(n, cx)?;
                expect(part, t, &[Ty::Int], "a number")?;
                c.parts.push(CostPart::RemoveFrom {
                    from: Box::new(from),
                    n: Box::new(n),
                    one: named.contains_key("one"),
                });
            }
            //: (one-of COST COST…)
            //: One of these costs, the payer's choice ("Equip—Pay {3} or remove a counter", 601.2b). Only in an
            //: activated ability's cost or a spell's additional cost ("As an additional cost to cast this spell,
            //: sacrifice a creature or discard a card"), chosen as the spell is cast among those that can be paid. Also
            //: the cost argument of a keyword that uses it only as its activated abilities' whole cost
            //: ("Reconfigure—Pay {2} or {E}{E}{E}": `(keyword reconfigure (cost (one-of (cost {2}) (cost (pay-energy 3)))))`).
            "one-of" => {
                let mut costs = Vec::new();
                for p in &pos {
                    let c = cost(p, cx)?;
                    // `_` binds nothing anyone reads; a name would be unbound when another cost is paid.
                    if binds_of(&c.parts).any(|b| cx.names.iter().any(|(_, n, _)| *n == b)) {
                        return err(p, "a cost of one-of binds nothing yet: write `_` for its name");
                    }
                    costs.push(c);
                }
                if costs.len() < 2 || !cx.one_of {
                    return err(
                        part,
                        "(one-of COST COST…), in an activated ability's cost or a spell's additional cost (or a keyword's activation cost)",
                    );
                }
                c.parts.push(CostPart::OneOf(costs));
            }
            //: (waterbend N)
            //: "Waterbend {N}" (701.67a): pay {N}, N a number or `x` (the announced X); for each generic mana of it
            //: the payer may tap an untapped artifact or creature they control rather than pay that mana, and only
            //: for that mana, not the rest of the total cost (701.67b). Paying it, however, is waterbending:
            //: `(acts p you :action waterbend)` triggers (701.67c). Ward—Waterbend {4} is
            //: `(keyword ward (cost (waterbend 4)))`; "unless you waterbend {2}" `(unless-pays you (cost (waterbend 2)) …)`.
            "waterbend" => {
                let [n] = pos[..] else { return err(part, "(waterbend N)") };
                let m = c.mana.get_or_insert_with(Default::default);
                if n.atom() == Some("x") {
                    m.x += 1;
                    c.parts.push(CostPart::Waterbend(Expr::X));
                } else {
                    let k: u32 = n
                        .atom()
                        .and_then(|a| a.parse().ok())
                        .ok_or_else(|| Error { message: "(waterbend N): N a number or x".into(), span: n.span() })?;
                    m.generic += k;
                    c.parts.push(CostPart::Waterbend(Expr::Int(i64::from(k))));
                }
            }
            //: (blight NAME N)
            //: "Blight N" as a cost (701.68a): the payer puts N -1/-1 counters (N a literal number) on a creature they
            //: control, chosen as it's paid; NAME is that creature, the blighted creature (701.68c; `_` when nothing
            //: reads it). With no creature it can't be paid, nor chosen as an optional cost (701.68b). Paying it is
            //: blighting: `(acts p you :action blight)` triggers, `:with` the creature (701.68d). Ward—Blight 2 is
            //: `(keyword ward (cost (blight _ 2)))`. As an effect: the prelude verb `(blight P N)`.
            "blight" => {
                let [name, n] = pos[..] else { return err(part, "(blight NAME N)") };
                let n: u32 = n
                    .atom()
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| Error { message: "(blight NAME N): N a number".into(), span: n.span() })?;
                let set = crate::reader::read("(permanents (and creature (controlled-by you)))")
                    .ok()
                    .and_then(|v| v.into_iter().next())
                    .ok_or_else(|| Error { message: "blight: the creatures you control".into(), span: part.span() })?;
                let (from, _) = expr(&set, cx)?;
                let bind = cx.bind_name(name, Ty::Object, BindKind::Live, Blank::Allowed)?;
                c.parts.push(CostPart::Blight { bind, from, n });
            }
            //: (collect-evidence N)
            //: "Collect evidence N" (701.59a): the payer exiles any number of cards from their graveyard with total
            //: mana value N or greater, chosen one at a time as it's paid (once they are enough, they may stop or
            //: go on). N is a number or an expression read as the cost is paid (a spell's targets are chosen by
            //: then: "where X is the total mana value of the permanents this spell targets"). A player who can't
            //: can't choose to (701.59b): neither an optional cost (`(optional-cost … :as collect-evidence)`, "As
            //: an additional cost …, you may collect evidence 6", read by `(cast-via collect-evidence)`: "if evidence
            //: was collected", 701.59c) nor `(pay … :optional)` ("you may collect evidence 4. If you do") is
            //: offered then. Paying it is collecting evidence: `(acts p you :action collect-evidence)` triggers.
            //: The exiled cards are linked to the object the cost was paid for (`(linked)`, 607.2a, 607.2q).
            //: Ward—Collect evidence 4 is `(keyword ward (cost (collect-evidence 4)))`.
            "collect-evidence" => {
                let [n] = pos[..] else { return err(part, "(collect-evidence N)") };
                let (e, t) = expr(n, cx)?;
                expect(n, t, &[Ty::Int], "a number")?;
                c.parts.push(CostPart::CollectEvidence(e));
            }
            //: (behold PRED [:exile])
            //: "Behold a [quality]" (701.4a): the payer reveals a card matching PRED from their hand or chooses a
            //: permanent matching PRED they control; with neither, it can't be paid (nor chosen as an optional
            //: cost). The quality is judged as the player beholds (701.4b): "if a Dragon was beheld" is the
            //: optional cost's `(cast-via NAME)` (`(optional-cost (cost (behold (subtype dragon))) :as behold)`),
            //: whatever the object is later. `:exile`: "behold a [quality] and exile it": the card or permanent
            //: is exiled, linked to the object the cost was paid for: a spell's link passes to the permanent it
            //: becomes, which reads it with `(linked)` ("return the exiled card to its owner's hand", 607.2q).
            //: "Behold a Kithkin or pay {2}" is `(one-of (cost (behold (subtype kithkin))) (cost {2}))`.
            "behold" => {
                let [p] = pos[..] else { return err(part, "(behold PRED [:exile])") };
                let span = part.span();
                let a = |s: &str| Sx::Atom(s.into(), span);
                let l = |items: Vec<Sx>| Sx::List(items, span);
                let set = l(vec![
                    a("union"),
                    l(vec![a("cards-in"), a("you"), a("hand"), p.clone()]),
                    l(vec![a("permanents"), l(vec![a("and"), p.clone(), l(vec![a("controlled-by"), a("you")])])]),
                ]);
                let (from, _) = expr(&set, cx)?;
                c.parts.push(CostPart::Behold { from, exile: named.contains_key("exile") });
            }
            //: (mana-x Q)
            //: Q generic mana more, Q an expression read when the cost is fixed: "pay {X}" during resolution,
            //: or an activation cost of a computed amount.
            "mana-x" => {
                let q = pos.first().ok_or_else(|| Error { message: "(mana-x Q)".into(), span: part.span() })?;
                let (e, t) = expr(q, cx)?;
                expect(q, t, &[Ty::Int], "a number")?;
                c.parts.push(CostPart::GenericMana(e));
            }
            k @ ("sacrifice" | "discard" | "exile-from" | "tap-untapped" | "return-to-hand") => {
                let [name, set] = pos[..] else { return err(part, format!("({k} NAME SET [:count N])")) };
                let (from, ty) = expr(set, cx)?;
                if ty != Ty::Objects {
                    return err(set, "expected a set of objects");
                }
                if k == "exile-from" {
                    super::signature::shape(part, "(exile-from NAME SET [:count N])")?;
                }
                // (exile-from NAME SET :count x): X announced as the spell is cast (601.2b).
                if k == "exile-from" && named.get("count").copied().flatten().and_then(Sx::atom) == Some("x") {
                    let bind = cx.bind_name(name, Ty::Objects, BindKind::Live, Blank::Allowed)?;
                    c.parts.push(CostPart::ExileX { bind, from });
                    continue;
                }
                let n = count(cx)?;
                // 608.2h: what was paid is read through last known information (Fling).
                let bind =
                    cx.bind_name(name, if n == 1 { Ty::Object } else { Ty::Objects }, BindKind::Live, Blank::Allowed)?;
                c.parts.push(match k {
                    //: (sacrifice NAME SET [:count N])
                    //: Sacrifice N permanents (default 1, a literal number) the payer chooses from SET (701.21a).
                    //: NAME is what was sacrificed, read as it last was (608.2h).
                    "sacrifice" => CostPart::Sacrifice { bind, from, count: n },
                    //: (discard NAME SET [:count N])
                    //: Discard N cards (default 1) the payer chooses from SET, cards in a hand (701.9a). NAME is
                    //: what was discarded.
                    "discard" => CostPart::Discard { bind, from, count: n },
                    //: (tap-untapped NAME SET [:count N])
                    //: Tap N untapped permanents (default 1) the payer chooses from SET. It isn't {T}: a creature
                    //: that just came under its controller's control can be tapped (302.6). NAME is the ones
                    //: tapped.
                    "tap-untapped" => CostPart::TapUntapped { bind, from, count: n },
                    //: (return-to-hand NAME SET [:count N])
                    //: Return N permanents (default 1) the payer chooses from SET to their owners' hands: the
                    //: cost of ninjutsu (702.49a). NAME is what was returned.
                    "return-to-hand" => CostPart::ReturnToHand { bind, from, count: n },
                    // (exile-from NAME SET [:count N | :count x]): exile N cards (default 1) the payer
                    // chooses from SET; `:count x` is "exile X cards", X announced as the spell is cast
                    // or the ability activated (601.2b, 107.3a). NAME is what was exiled. (No doc
                    // lines: the reference lists string arms, and this form is the `_` arm.)
                    _ => CostPart::ExileFrom { bind, from, count: n },
                });
            }
            other => return err(part, format!("unknown cost component `{other}`")),
        }
    }
    Ok(c)
}
