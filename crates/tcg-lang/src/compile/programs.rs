//! Programs (ir-v2 §6) and costs (ir-v2 §10): blocks, statements, targets, and the forms that
//! nest them.

use super::*;

pub(super) fn mana(x: &Sx) -> Result<ManaCost, Error> {
    let a = atom(x, "mana cost like {1}{R}")?;
    ManaCost::parse(a).ok_or_else(|| Error { message: format!("unsupported mana cost {a}"), span: x.span() })
}

pub(super) fn program(items: &[Sx], _extra: Option<()>, prelude: &Prelude) -> Result<Program, Error> {
    let mut cx = Cx::new(prelude, HashMap::new());
    let p = program_in(items, &mut cx)?;
    cx.unread()?;
    Ok(p)
}

/// (target NAME SET [:up-to N | :count N | :any-number | :if COND] [:min N] [:divide Q | :divide-evenly Q]
/// [:other-than EARLIER]): one target slot (601.2c).
pub(super) fn target_form(f: &Sx, cx: &mut Cx, earlier: &[Bind]) -> Result<Target, Error> {
    let l = list(f, "(target NAME SET …)")?;
    let (name, set) = match l {
        [_, n, s, ..] => (atom(n, "target name")?, s),
        _ => return err(f, "(target NAME SET …)"),
    };
    let (pos_, named) = args(&l[3..], &["any-number", "different-names"]);
    if !pos_.is_empty() {
        return err(f, "(target NAME SET [:up-to N | :count N | :any-number] [:min N] [:divide Q])");
    }
    let num = |k: &str| named.get(k).copied().flatten().and_then(Sx::atom).and_then(|a| a.parse::<u32>().ok());
    // 601.2c: a computed number of targets, `:up-to EXPR` or `:count EXPR` ("up to X target
    // creatures", "X target creatures"), evaluated as the targets are chosen. (Before it was
    // supported, a computed `:up-to` was silently read as one target: Nyssa of Traken, c1.)
    let mut count = None;
    // 601.2c (702.113b, 702.174a, 702.194c): `:if COND`, a target chosen only if COND holds as targets are chosen
    // ("if this spell's awaken cost was paid, … target land you control"): one target, else none. The same
    // program as `:count (count (when COND you))`.
    if let Some(c) = named.get("if").copied().flatten() {
        if named.contains_key("count") || named.contains_key("up-to") || named.contains_key("any-number") {
            return err(c, ":if is one target or none: not with :count, :up-to or :any-number");
        }
        let s = c.span();
        let when = Sx::List(vec![Sx::Atom("when".into(), s), c.clone(), Sx::Atom("you".into(), s)], s);
        let (e, t) = expr(&Sx::List(vec![Sx::Atom("count".into(), s), when], s), cx)?;
        expect(c, t, &[Ty::Int], "a condition")?;
        count = Some((e, true));
    }
    for (k, exact) in [("up-to", false), ("count", true)] {
        if let Some(v) = named.get(k).copied().flatten()
            && num(k).is_none()
        {
            let (e, t) = expr(v, cx)?;
            expect(v, t, &[Ty::Int], "a number of targets")?;
            count = Some((e, exact));
        }
    }
    if let Some(v) = named.get("min").copied().flatten()
        && num("min").is_none()
    {
        return err(v, ":min takes a number");
    }
    let (mut min, max) = if count.is_some() {
        (0, 255)
    } else if let Some(n) = num("up-to") {
        (0, n)
    } else if let Some(n) = num("count") {
        (n, n)
    } else if named.contains_key("any-number") {
        (0, 255)
    } else {
        (1, 1)
    };
    if let Some(m) = num("min") {
        min = m;
    }
    let outer = std::mem::replace(&mut cx.target_set, true);
    let from = expr(set, cx);
    cx.target_set = outer;
    let (from, ty) = from?;
    let (one, many) = match ty {
        Ty::Objects => (Ty::Object, Ty::Objects),
        Ty::Targets => (Ty::Target, Ty::Targets),
        Ty::Players => (Ty::Player, Ty::Players),
        _ => return err(set, "a target comes from a set of objects or players"),
    };
    let (divide, evenly) = match (named.get("divide").copied().flatten(), named.get("divide-evenly").copied().flatten())
    {
        (Some(q), None) | (None, Some(q)) => {
            let (e, t) = expr(q, cx)?;
            expect(q, t, &[Ty::Int], "a number")?;
            (Some(e), named.contains_key("divide-evenly"))
        }
        (None, None) => (None, false),
        _ => return err(f, ":divide and :divide-evenly are exclusive"),
    };
    // "another target" (115.3): excludes what an earlier target slot chose.
    let other_than = match named.get("other-than").copied().flatten() {
        Some(o) => {
            let n = atom(o, "an earlier target's name")?;

            match cx.lookup(n) {
                Some((b, _)) if earlier.contains(&b) => vec![b],
                _ => return err(o, ":other-than names an earlier target of this ability"),
            }
        }
        None => Vec::new(),
    };
    let bind = cx.bind_name(&l[1], if max == 1 && min == 1 { one } else { many }, BindKind::Live, Blank::Refused)?;
    let shares = divide.as_ref().map(|_| {
        let s = cx.bind(&format!("{name}%shares"), Ty::Int, BindKind::Result);
        cx.shares.push((bind, s));
        s
    });
    // (… :one-each controller|owner): "for each player, up to one target … that player controls
    // (owns)"; `different-controllers`: "… controlled by different players" (Protector of the
    // Wastes). 608.2b: each target's player as it was targeted is kept (`whose`), for the recheck.
    let one_each = match named
        .get("one-each")
        .copied()
        .flatten()
        .map(|v| atom(v, "controller, owner or different-controllers"))
        .transpose()?
    {
        None => 0,
        Some("controller") => 1,
        Some("owner") => 2,
        Some("different-controllers") => 3,
        Some(_) => return err(f, ":one-each controller | owner | different-controllers"),
    };
    let whose = (one_each != 0).then(|| cx.bind(&format!("{name}%whose"), Ty::Players, BindKind::Result));
    let total = total_option(&named, f, cx)?;
    let among = among_options(&named, cx)?;
    if !among.is_empty() && (many != Ty::Objects || (min == 1 && max == 1 && count.is_none())) {
        return err(f, ":distinct, :same and :different-names relate the objects of a slot of several targets");
    }
    // An unknown option was once silently dropped (`:if` on Unstable Footing's target).
    named.finish(f)?;
    Ok(Target {
        bind,
        from,
        min,
        max,
        divide,
        evenly,
        shares,
        other_than,
        mode: None,
        count,
        one_each,
        whose,
        total,
        among,
    })
}

/// Header forms first (targets, additional costs), then the body.
pub(super) fn program_in(items: &[Sx], cx: &mut Cx) -> Result<Program, Error> {
    let mut header = Header::default();
    let mut i = 0;
    while let Some(f) = items.get(i) {
        match f.head() {
            // (target NAME SET [:up-to N | :count N | :any-number] [:min N] [:divide Q | :divide-evenly Q])
            Some("target") => {
                let earlier: Vec<Bind> = header.targets.iter().map(|t| t.bind).collect();
                header.targets.push(target_form(f, cx, &earlier)?);
            }
            // "Spend only [color] mana on X".
            Some("x-color") => {
                super::signature::shape(f, "(x-color COLOR)")?;
                let l = list(f, "(x-color COLOR)")?;
                header.x_color = Some(colors(&l[1..2])?[0]);
            }
            Some("extra-generic") => {
                super::signature::shape(f, "(extra-generic Q)")?;
                let l = list(f, "(extra-generic Q)")?;
                let q = l.get(1).ok_or_else(|| Error { message: "(extra-generic Q)".into(), span: f.span() })?;
                let (e, t) = expr(q, cx)?;
                expect(q, t, &[Ty::Int], "a number")?;
                header.extra_generic = Some(e);
            }
            Some("additional-cost") => {
                super::signature::shape(f, "(additional-cost (cost))")?;
                let l = list(f, "(additional-cost (cost …))")?;
                if header.additional_cost.is_some() {
                    return err(f, "a second `additional-cost`: write the costs as one (601.2f)");
                }
                // 601.2b: "sacrifice a creature or discard a card", one of them.
                cx.one_of = true;
                let c = cost(l.get(1).unwrap_or(f), cx);
                cx.one_of = false;
                let c = c?;
                // 107.5, 118.3: a spell's cost can't tap or remove counters from "this permanent": it is
                // a spell, and the part would act on the spell.
                if c.parts
                    .iter()
                    .any(|p| matches!(p, CostPart::Tap | CostPart::Exert | CostPart::RemoveCounters { .. }))
                {
                    return err(
                        f,
                        "a spell's cost can't tap, exert or remove counters from this permanent: it is a spell (107.5, 601.2f)",
                    );
                }
                header.additional_cost = Some(c);
            }
            _ => break,
        }
        i += 1;
    }
    let body = block(&items[i..], cx)?;
    header.targets.append(&mut cx.mode_targets);
    if let Some((n, b)) = cx.modes.take() {
        header.modes = n;
        header.mode = Some(b);
        header.modes_any = std::mem::take(&mut cx.modes_any);
        header.modes_any_if = cx.modes_any_if.take();
        header.modes_all_if = cx.modes_all_if.take();
        header.modes_count = cx.modes_count.take();
        header.modes_up_to = cx.modes_up_to.take();
        header.entwine = std::mem::take(&mut cx.entwine);
        let more = std::mem::take(&mut cx.mode_more);
        header.mode_of = more.mode_of;
        header.pawprints = more.pawprints;
        header.pawprint_total = more.pawprint_total;
        header.mode_costs = more.mode_costs;
        header.unchosen = more.unchosen;
    }
    Ok(Program { header, body, binds: std::mem::take(&mut cx.kinds) })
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

pub(super) fn block(items: &[Sx], cx: &mut Cx) -> Result<Vec<Stmt>, Error> {
    let mut out = Vec::new();
    for x in items {
        stmt(x, cx, &mut out)?;
    }
    // What the next statement does with a choice's objects: the question says it ("Discard 2
    // cards", "Sacrifice a permanent").
    for i in 1..out.len() {
        let on = |e: &Expr| match e {
            Expr::Var(b) => Some(*b),
            _ => None,
        };
        let done = match &out[i] {
            Stmt::Verb(Verb::Discard(e)) => on(e).map(|b| (b, tcg_ir::Purpose::Discard)),
            Stmt::Verb(Verb::Sacrifice(e)) => on(e).map(|b| (b, tcg_ir::Purpose::Sacrifice)),
            Stmt::Verb(Verb::Destroy { objs, .. }) => on(objs).map(|b| (b, tcg_ir::Purpose::Destroy)),
            Stmt::Verb(Verb::ExileLinked { objs, .. }) => on(objs).map(|b| (b, tcg_ir::Purpose::Exile)),
            Stmt::Verb(Verb::Move { objs, to: ZoneName::Exile, .. }) => on(objs).map(|b| (b, tcg_ir::Purpose::Exile)),
            Stmt::Verb(Verb::Move { objs, to, .. }) => on(objs).map(|b| (b, tcg_ir::Purpose::PutInto(*to))),
            Stmt::Verb(Verb::Tap(e)) => on(e).map(|b| (b, tcg_ir::Purpose::Tap)),
            Stmt::Verb(Verb::Untap(e)) => on(e).map(|b| (b, tcg_ir::Purpose::Untap)),
            Stmt::Verb(Verb::Reveal(e)) => on(e).map(|b| (b, tcg_ir::Purpose::Reveal)),
            _ => None,
        };
        if let (Some((b, what)), Stmt::Choose { bind, purpose, .. }) = (done, &mut out[i - 1])
            && *bind == b
        {
            *purpose = Some(what);
        }
    }
    // 401.4: an ordered choice whose objects the next statement puts onto a library records
    // which end (the player is shown the order as it will be).
    for i in 1..out.len() {
        let place = match &out[i] {
            Stmt::Verb(Verb::Move { objs: Expr::Var(b), to: ZoneName::Library, place, .. }) => Some((*b, *place)),
            _ => None,
        };
        if let (Some((b, p)), Stmt::Choose { bind, ordered: true, onto, .. }) = (place, &mut out[i - 1])
            && *bind == b
        {
            *onto = Some(p);
        }
    }
    Ok(out)
}

pub(super) fn nested(items: &[Sx], cx: &mut Cx) -> Result<Vec<Stmt>, Error> {
    cx.nest += 1;
    let r = cx.scoped(|cx| block(items, cx));
    cx.nest -= 1;
    r
}

pub(super) fn expect(x: &Sx, ty: Ty, want: &[Ty], what: &str) -> Result<(), Error> {
    if want.contains(&ty) { Ok(()) } else { err(x, format!("expected {what}, found {ty:?}")) }
}

/// Whether a block pays a cost.
fn pays(body: &[Stmt]) -> bool {
    body.iter().any(|s| match s {
        Stmt::Pay { .. } => true,
        Stmt::As { stmt, .. } => pays(core::slice::from_ref(stmt)),
        Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => pays(body),
        Stmt::If { then, otherwise, .. } => pays(then) || pays(otherwise),
        _ => false,
    })
}

/// Compile one statement; prelude verbs may expand to several.
pub(super) fn stmt(x: &Sx, cx: &mut Cx, out: &mut Vec<Stmt>) -> Result<(), Error> {
    let l = list(x, "a statement")?;
    let head = x.head().ok_or_else(|| Error { message: "statement".into(), span: x.span() })?;
    if let Some(m) = cx.prelude.verbs.get(head).cloned() {
        cx.enter(x)?;
        let expanded = expand(&m, &l[1..], x, &mut cx.fresh, cx.prelude)?;
        for e in &expanded {
            stmt(e, cx, out)?;
        }
        cx.depth -= 1;
        return Ok(());
    }
    super::signature::check("statements", x)?;
    super::signature::check("verbs", x)?;
    let (pos, named) = args(
        &l[1..],
        &[
            "hidden",
            "optional",
            "tapped",
            "attacking",
            "transformed",
            "no-regenerate",
            "unpreventable",
            "face-down",
            "different-names",
        ],
    );
    // These parse their options by position and reject unknown ones themselves.
    if matches!(head, "effect" | "delayed" | "if" | "choose-one") {
        named.all_read();
    }
    // (move-counters FROM TO [N] [:kind K | :kind-number I]) (122.5): all counters, or N of kind K (of the kind
    // number I, as `counters-of-kind` counts them), or N of a kind the controller chooses among FROM's (a
    // hidden choice first).
    if head == "move-counters" {
        let usage = "(move-counters FROM TO [N] [:kind K | :kind-number I])";
        let (Some(f0), Some(t0)) = (pos.first(), pos.get(1)) else { return err(x, usage) };
        if pos.len() > 3 {
            return err(x, usage);
        }
        let (from, ft) = expr(f0, cx)?;
        expect(f0, ft, &[Ty::Object], "an object")?;
        let (to, tt) = expr(t0, cx)?;
        expect(t0, tt, &[Ty::Object], "an object")?;
        let n = match pos.get(2) {
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Int], "a number")?;
                Some(e)
            }
            None => None,
        };
        let kind = match named.get("kind").copied().flatten() {
            Some(k) => match atom(k, "a counter kind")? {
                a if a.starts_with(':') => return err(x, usage),
                a => Some(a.to_string()),
            },
            None => None,
        };
        let number = match named.get("kind-number").copied().flatten() {
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Int], "a number")?;
                if n.is_none() || kind.is_some() {
                    return err(x, usage);
                }
                Some(e)
            }
            None => None,
        };
        named.finish(x)?;
        let kind_index = if number.is_some() {
            number
        } else if n.is_some() && kind.is_none() {
            cx.fresh += 1;
            let name = format!("%kind{}", cx.fresh);
            let bind = cx.bind(&name, Ty::Int, BindKind::Result);
            out.push(Stmt::ChooseNumber {
                bind,
                by: Expr::You,
                max: Expr::Sub(Box::new(Expr::CounterKinds(Box::new(from.clone()))), Box::new(Expr::Int(1))),
                counters: None,
                options: Vec::new(),
            });
            Some(Expr::Var(bind))
        } else {
            None
        };
        out.push(Stmt::Verb(Verb::MoveCounters { from, to, n, kind, kind_index }));
        return Ok(());
    }
    let s = match head {
        //: (as NAME STATEMENT)
        //: Run the statement and bind its result to NAME. A verb or a `together`: the objects it moved or made,
        //: as they became (400.7), drew, tapped, untapped or put counters on (not what moved because of that, 610.3); damage, life gained or lost: the amount; a coin flip: whether it was won; a
        //: die: the number rolled; `may`, `pay`: whether it was done; `for-each`: the objects its body yielded.
        //: Inside `together`, `as` on a verb other than a cast is refused: its events join the one event (101.4).
        "as" if pos.get(1).and_then(|i| i.head()) == Some("each-may") => each_may(pos[1], Some(pos[0]), cx)?,
        //: (each-may NAME PLAYERS BODY…)
        //: "Each opponent may …": each player of PLAYERS, in turn order starting with the active player, chooses
        //: whether to do the body (NAME is that player), then all who chose to do it at once (101.4: choices first,
        //: then the actions, as one event). `as` binds the players who chose to: "for each opponent who does" is
        //: `(count ys)`, "each opponent who doesn't" `(except (opponents) ys)`. A payment in the body is refused
        //: (it would be paid before the others choose).
        "each-may" => each_may(x, None, cx)?,
        "as" if pos.get(1).and_then(|i| i.head()) == Some("vote") => {
            let stmts = vote(pos[1], pos[0], cx)?;
            named.finish(x)?;
            out.extend(stmts);
            return Ok(());
        }
        //: (vote [:from P] (:options (WORD…) | :for SET) [:secret])
        //: 701.38a: each player, starting with P and in turn order, votes for one of the options (words naming
        //: the effects that follow) or one of the objects or players of SET (read for each voter, `you` being the
        //: vote's controller). 701.38d: a player with additional votes (`extra-vote`) casts them as they vote.
        //: Each vote is made known as it is cast (the voters after know it); `:secret` ("each player secretly
        //: votes, then those votes are revealed"): no player starts it (the active player is asked first) and the
        //: votes are revealed together once all have voted. Bound by `as`: `(as v (vote …))`, read by `votes`
        //: and `most-voted`.
        "vote" => return err(x, "a vote is read through what it binds: (as v (vote …)) (701.38)"),
        "as" => {
            let [name, inner] = pos[..] else { return err(x, "(as NAME STATEMENT)") };
            let mut inner_out = Vec::new();
            cx.yield_into = inner.head() == Some("for-each");
            let compiled = stmt(inner, cx, &mut inner_out);
            cx.yield_into = false;
            compiled?;
            let [s] = <[Stmt; 1]>::try_from(inner_out)
                .map_err(|_| Error { message: "`as` binds one statement".into(), span: inner.span() })?;
            // 101.4: inside a `together`, a verb's events join the one event: nothing binds them alone
            // (a cast isn't one of them).
            if cx.together && matches!(&s, Stmt::Verb(v) if !matches!(v, Verb::PlayFree(..) | Verb::CastPaying(..))) {
                return err(x, "`as` on a verb inside `together` is never bound: bind the `together` itself (101.4)");
            }
            let (ty, kind) = match &s {
                Stmt::Verb(Verb::Damage { .. } | Verb::GainLife { .. } | Verb::LoseLife { .. }) => {
                    (Ty::Int, BindKind::Result)
                }
                Stmt::Verb(Verb::CopySpell { .. } | Verb::CopyCard(_)) => (Ty::Object, BindKind::Moved),
                Stmt::Verb(Verb::FlipCoin(_) | Verb::EnterWithCounters(..)) => (Ty::Bool, BindKind::Result),
                Stmt::Verb(Verb::RollDie(..) | Verb::AddPhases(_)) => (Ty::Int, BindKind::Result),
                Stmt::Verb(_) | Stmt::Together(_) => (Ty::Objects, BindKind::Moved),
                Stmt::ForEach { .. } => (Ty::Objects, BindKind::Live),
                Stmt::May { .. } | Stmt::Pay { .. } => (Ty::Bool, BindKind::Result),
                _ => return err(inner, "`as` binds a verb, may, pay, together or for-each"),
            };
            let bind = cx.bind_name(name, ty, kind, Blank::Refused)?;
            Stmt::As { bind, stmt: Box::new(s) }
        }
        //: (let NAME EXPR)
        //: Bind NAME to the value the expression has now.
        "let" => {
            let [name, e] = pos[..] else { return err(x, "(let NAME EXPR)") };
            let (expr, ty) = expr(e, cx)?;
            let kind = if matches!(ty, Ty::Object | Ty::Objects) { BindKind::Live } else { BindKind::Result };
            let bind = cx.bind_name(name, ty, kind, Blank::Refused)?;
            Stmt::Let { bind, expr }
        }
        //: (choose NAME SET :by P [:count N | :up-to N] [:total-mana-value-at-most N | :total-power-at-most N] [:distinct EXPR] [:same EXPR] [:different-names] [:hidden] [:in-order])
        //: The player chooses N objects of SET (default one; `:up-to`: N or fewer), bound to NAME. Without
        //: `:up-to`, when SET has no more than N, all of them are chosen without asking (609.3), unless their
        //: order is chosen; with `:up-to` the player is always asked. `:in-order` (written last): the order
        //: chosen matters, for cards put on a library (401.4). `:hidden`: the choice is made out of the
        //: other players' sight (a hand, a library); it is a hint for hosts, recorded and not read by the
        //: engine, since hidden information is the page's job (`docs/architectures/multiplayer.md`).
        //: `:total-…-at-most N` (with `:up-to`): "any number of … with total mana value (power) N or less"; a
        //: negative power counts as it is (107.1b). Refused: a `:hidden` `:up-to` choice of a library's cards
        //: with no predicate (a search "for a card" must find one, 701.23d: `search-any`, `search-any-of`).
        //: Relations among the chosen objects, each judged as an object is chosen against those chosen
        //: before it (601.2c), for a choice of several: `:distinct EXPR`, EXPR read on each object as `it`
        //: differs for any two ("with different mana values" is `:distinct (mana-value it)`); `:same EXPR`,
        //: it is the same for all ("from a single graveyard" is `:same (owner-of it)`); `:different-names`,
        //: each has a name and no two have one in common (201.2b; a split card has two, 201.2a). With a
        //: relation, an exact count is as many as can be chosen; a search for cards related so states a
        //: quality (701.23b).
        "choose" => {
            let [name, set] = pos[..] else { return err(x, "(choose NAME SET :by P [:count N | :up-to N] [:hidden])") };
            let (from, ty) = expr(set, cx)?;
            expect(set, ty, &[Ty::Objects], "a set of objects")?;
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let (count, one) = match (named.get("count").copied().flatten(), named.get("up-to").copied().flatten()) {
                (Some(n), None) => {
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    let one = e == Expr::Int(1);
                    (Count::Exactly(e), one)
                }
                (None, Some(n)) => {
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    (Count::UpTo(e), false)
                }
                (None, None) => (Count::Exactly(Expr::Int(1)), true),
                _ => return err(x, ":count and :up-to are exclusive"),
            };
            // 701.23d: a hidden choice of up to N cards of a library with no stated quality is a search
            // "simply for a quantity of cards", which must find that many (or as many as there are).
            // Up to N is never what such a search means: `search-any` (`search-any-of`) says it.
            // ("Cards with different names" states a quality, 701.23b.)
            if named.contains_key("hidden")
                && matches!(count, Count::UpTo(_))
                && matches!(&from, Expr::Objects { zones, pred: Pred::Any, .. } if zones[..] == [ZoneName::Library])
                && !["distinct", "same", "different-names"].iter().any(|k| named.contains_key(k))
            {
                return err(
                    x,
                    "a search of a library for up to N cards with no stated quality: a search simply for a \
                     number of cards must find that many (701.23d); write (search-any NAME P N), or \
                     (search-any-of NAME P OWNER N) for another player's library",
                );
            }
            let total = total_option(&named, x, cx)?;
            let among = among_options(&named, cx)?;
            if !among.is_empty() && one {
                return err(x, ":distinct, :same and :different-names relate several chosen objects");
            }
            let bind =
                cx.bind_name(name, if one { Ty::Object } else { Ty::Objects }, BindKind::Live, Blank::Refused)?;
            if named.contains_key("in-order") {
                cx.ordered.push(bind);
            }
            Stmt::Choose {
                bind,
                from,
                by,
                count,
                hidden: named.contains_key("hidden"),
                ordered: named.contains_key("in-order"),
                onto: None,
                total,
                purpose: None,
                among,
            }
        }
        //: (may :by P BODY…)
        //: The player chooses whether to do the body, as the effect is applied (608.2d). `as` binds whether
        //: they did.
        "may" => {
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let body_items: Vec<Sx> = pos.iter().map(|s| (*s).clone()).collect();
            Stmt::May { by, body: nested(&body_items, cx)? }
        }
        //: (if COND THEN… [:else ELSE…])
        //: Do THEN if the condition holds now, ELSE otherwise.
        "if" => {
            let cond_sx = pos.first().ok_or_else(|| Error { message: "(if COND …)".into(), span: x.span() })?;
            let (cond, t) = expr(cond_sx, cx)?;
            expect(cond_sx, t, &[Ty::Bool], "a condition")?;
            let else_at = l.iter().position(|i| i.atom() == Some(":else")).unwrap_or(l.len());
            let then_items: Vec<Sx> = l[2..else_at].to_vec();
            let else_items: Vec<Sx> = l.get(else_at + 1..).map(<[Sx]>::to_vec).unwrap_or_default();
            Stmt::If { cond, then: nested(&then_items, cx)?, otherwise: nested(&else_items, cx)? }
        }
        //: (for-each NAME SET BODY…)
        //: Do the body once for each player, object or target of SET, bound to NAME, in the set's order. SET may
        //: be a number N: N times, NAME counting from 1. `as` binds the objects the body yields.
        "for-each" => {
            let (name, set) = match l {
                [_, n, s, ..] => (n, s),
                _ => return err(x, "(for-each NAME SET BODY…)"),
            };
            let (over, ty) = expr(set, cx)?;
            let elem = match ty {
                Ty::Players => Ty::Player,
                Ty::Objects => Ty::Object,
                Ty::Targets => Ty::Target,
                // (for-each i N BODY…): N times, i = 1..N.
                Ty::Int => Ty::Int,
                _ => return err(set, "for-each ranges over players, objects or a number"),
            };
            let body_items: Vec<Sx> = l[3..].to_vec();
            // Bound by `as`: its body (and a `for-each` inside it) may yield. One a prelude definition
            // writes may be bound where the definition is used.
            let outer = cx.yields;
            cx.yields |= std::mem::take(&mut cx.yield_into) || cx.depth > 0;
            let s = cx.scoped(|cx| {
                let kind = if elem == Ty::Object { BindKind::Live } else { BindKind::Result };
                let bind = cx.bind_name(name, elem, kind, Blank::Allowed)?;
                Ok(Stmt::ForEach { bind, over, body: block(&body_items, cx)? })
            });
            cx.yields = outer;
            s?
        }
        //: (yield OBJECTS)
        //: In a `for-each` bound by `as`: add these objects to the set that `as` binds. Anywhere else it is refused
        //: (a `for-each` a prelude definition writes counts as bound: it may be where the definition is used).
        "yield" => {
            let [e] = pos[..] else { return err(x, "(yield EXPR)") };
            if !cx.yields {
                return err(x, "`yield` outside a `for-each` bound by `as` adds to nothing");
            }
            let (v, t) = expr(e, cx)?;
            expect(e, t, &[Ty::Object, Ty::Objects], "objects")?;
            Stmt::Yield(v)
        }
        //: (together BODY…)
        //: The body's choices are made in order, then what it does happens at the same time, as one event (101.4,
        //: 608.2e). `as` binds the objects moved. `exile-linked` and `exile-until` are refused inside it (their
        //: links would be lost): collect the objects first, then exile them at once. So is `pay`, which would be
        //: paid before the others choose: make the choices first (`choose … :up-to 1`), then act together. Cards
        //: are drawn after the rest, one at a time (121.2). One inside another is part of its event.
        "together" => {
            let outer = std::mem::replace(&mut cx.together, true);
            let body = nested(&l[1..], cx);
            cx.together = outer;
            let body = body?;
            let text = format!("{body:?}");
            if text.contains("ExileLinked {") || text.contains("ExileUntil(") {
                return err(x, "exile-linked and exile-until inside together would lose their links");
            }
            // 101.4: every choice comes before the actions; a payment would be paid at once.
            if pays(&body) {
                return err(
                    x,
                    "pay (or unless-pays) inside together would be paid at once, before the others choose (101.4): \
                     make the choices first, then do what was chosen in a together",
                );
            }
            Stmt::Together(body)
        }
        //: (choose-color NAME :by P)
        //: The player chooses one of the five colors (105.1), bound to NAME. As a permanent enters, with
        //: `remember` (614.12a).
        //: (choose-card-name NAME :by P [:of PRED])
        //: The player chooses the name of a card, not of a token (201.4), bound to NAME; `:of` restricts the
        //: cards by type ("a nonland card name").
        //: (choose-creature-type NAME :by P)
        //: The player chooses a creature type (205.3m), bound to NAME.
        //: (choose-permanent-type NAME :by P)
        //: The player chooses one of the six permanent types (110.4), bound to NAME.
        "choose-color" | "choose-card-name" | "choose-creature-type" | "choose-permanent-type" => {
            let [name] = pos[..] else { return err(x, format!("({head} NAME :by P)")) };
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let domain = match head {
                "choose-color" => ValueDomain::Color,
                "choose-card-name" => ValueDomain::CardName,
                "choose-permanent-type" => ValueDomain::PermanentType,
                _ => ValueDomain::CreatureType,
            };
            // (choose-card-name NAME :by P [:of PRED]): PRED on card types ("a nonland card name").
            let of = match named.get("of").copied().flatten() {
                Some(p) if head == "choose-card-name" => Some(pred(p, cx)?),
                Some(p) => return err(p, ":of is for choose-card-name"),
                None => None,
            };
            let bind = cx.bind_name(name, Ty::Int, BindKind::Result, Blank::Refused)?;
            Stmt::ChooseValue { bind, domain, by, of }
        }
        //: (choose-one [:one-or-more | :one-or-more-if COND | :all-if COND | :up-to N | :count N | :pawprints N | :spree] [:entwine] [:repeat] [:unchosen | :unchosen-this-turn] (mode [:cost (cost …)] [:pawprints N] (target …)… BODY…) …)
        //: A modal spell or ability (700.2): one mode is chosen as it is cast, activated (700.2a) or put on the
        //: stack (700.2b), with the targets of that mode only. `:count N`: N different modes (700.2d);
        //: `:one-or-more`: any number of them, at least one; `:one-or-more-if COND`: the same if COND holds as
        //: the modes are chosen, else one. `:all-if COND`, "choose one; if COND, choose both instead": every mode
        //: if COND holds as the modes are chosen, else one; an optional cost it reads, `(cast-via NAME)`, is
        //: announced before the modes (601.2b). `:up-to N`: "choose up to N" (N the number of modes: "choose any
        //: number"), at most N different modes; a triggered ability may choose none and is then removed from
        //: the stack (700.2b), a spell or activated ability chooses at least one. `:entwine` (702.42a, with the prelude's `(keyword entwine COST)`):
        //: one mode (N with `:count N`), or all of them paying the entwine cost, which `(cast-via entwine)`
        //: reads. Chosen modes run in the order written (702.42b). It is the whole body.
        //: `:repeat`, "you may choose the same mode more than once" (700.2d), with `:count`, `:up-to` or
        //: `:pawprints`: a mode chosen twice runs twice in sequence, each time with its own targets. `:pawprints
        //: N`, "choose up to N {P} worth of modes" (700.2i): each mode says its pawprints, `(mode :pawprints 2 …)`,
        //: and the chosen ones total at most N (at least one mode). `:spree` (702.172a, with `(keyword spree)`):
        //: one or more modes, each with its additional cost `(mode :cost (cost {2}) …)`, paid for each chosen
        //: (700.2h); a mode's `:cost` is also allowed without it. `:unchosen`, "choose one that hasn't been
        //: chosen": a mode this object's ability chose before can't be chosen again (a new object starts over,
        //: 400.7; a mode chosen for an ability that was countered still counts); `:unchosen-this-turn`: chosen
        //: this turn. With no mode left, a triggered ability is removed from the stack.
        "choose-one" => {
            // 700.2: modes are chosen as the spell or ability is put on the stack, so they're the
            // whole body's; a choice made on resolution is a `may` or an `if`, not modes.
            if cx.nest > 0 {
                return err(
                    x,
                    "(choose-one …) must be the whole body: modes are chosen as it's put on the stack (700.2)",
                );
            }
            const USAGE: &str = "(choose-one [:one-or-more | :one-or-more-if COND | :all-if COND | :up-to N | :count N | :pawprints N | :spree] [:entwine] [:repeat] [:unchosen | :unchosen-this-turn] (mode …) …)";
            let number = |i: usize, at_least: u8| -> Result<u8, Error> {
                l.get(i)
                    .and_then(Sx::atom)
                    .and_then(|n| n.parse::<u8>().ok())
                    .filter(|&n| n >= at_least)
                    .ok_or_else(|| Error { message: format!("a number, at least {at_least}: {USAGE}"), span: x.span() })
            };
            let (mut one_or_more, mut entwine, mut spree, mut repeat) = (false, false, false, false);
            let (mut cond_any, mut count, mut up_to, mut pawprints, mut unchosen) = (None, None, None, None, None);
            let mut cond_all = None;
            let mut i = 1;
            while let Some(a) = l.get(i).and_then(Sx::atom) {
                match a {
                    // 700.2d: any number of the modes, at least one; each chosen mode runs, in order.
                    ":one-or-more" => one_or_more = true,
                    // One or more if COND holds as the modes are chosen, else one ("choose one; if you
                    // control a commander, you may choose both instead").
                    ":one-or-more-if" => {
                        let c = l.get(i + 1).ok_or_else(|| Error { message: USAGE.into(), span: x.span() })?;
                        let (e, t) = expr(c, cx)?;
                        expect(c, t, &[Ty::Bool], "a condition")?;
                        cond_any = Some(e);
                        i += 1;
                    }
                    // Every mode if COND holds as the modes are chosen, else one ("choose one; if this
                    // spell was cast using teamwork, choose both instead").
                    ":all-if" => {
                        let c = l.get(i + 1).ok_or_else(|| Error { message: USAGE.into(), span: x.span() })?;
                        let (e, t) = expr(c, cx)?;
                        expect(c, t, &[Ty::Bool], "a condition")?;
                        cond_all = Some(e);
                        i += 1;
                    }
                    // 700.2: "choose two": exactly N different modes.
                    ":count" => {
                        count = Some(number(i + 1, 2)?);
                        i += 1;
                    }
                    // 700.2, 700.2b: "choose up to N": at most N modes.
                    ":up-to" => {
                        up_to = Some(number(i + 1, 1)?);
                        i += 1;
                    }
                    ":pawprints" => {
                        pawprints = Some(number(i + 1, 1)?);
                        i += 1;
                    }
                    // 702.42a: one mode, or all of them paying the spell's optional cost named `entwine`
                    // (the prelude's keyword); then each mode runs in the order written (702.42b).
                    ":entwine" => entwine = true,
                    ":spree" => spree = true,
                    ":repeat" => repeat = true,
                    ":unchosen" => unchosen = Some(false),
                    ":unchosen-this-turn" => unchosen = Some(true),
                    _ => return err(&l[i], format!("unknown option `{a}`: {USAGE}")),
                }
                i += 1;
            }
            let kinds = [
                one_or_more,
                cond_any.is_some(),
                cond_all.is_some(),
                count.is_some(),
                up_to.is_some(),
                pawprints.is_some(),
                spree,
            ];
            if kinds.iter().filter(|k| **k).count() > 1 {
                return err(
                    x,
                    format!(
                        "one of :one-or-more, :one-or-more-if, :all-if, :count, :up-to, :pawprints, :spree: {USAGE}"
                    ),
                );
            }
            if cond_all.is_some() && (entwine || repeat || unchosen.is_some()) {
                return err(x, ":all-if with :entwine, :repeat or :unchosen");
            }
            if repeat && count.or(up_to).or(pawprints).is_none() {
                return err(
                    x,
                    ":repeat needs :count, :up-to or :pawprints: how many times a mode may be chosen (700.2d)",
                );
            }
            if unchosen.is_some() && (repeat || entwine) {
                return err(x, ":unchosen with :repeat or :entwine");
            }
            cx.entwine = entwine;
            cx.modes_count = count;
            cx.modes_up_to = up_to;
            cx.modes_any_if = cond_any.clone();
            cx.modes_all_if = cond_all.clone();
            let any = kinds.iter().any(|k| *k) || entwine;
            let modes = &l[i..];
            // Each mode's options and its number of copies (700.2d).
            let mut opts: Vec<(Option<tcg_ir::Cost>, Option<u8>, usize)> = Vec::new();
            for m in modes {
                if m.head() != Some("mode") {
                    return err(m, "(mode [:cost (cost …)] [:pawprints N] BODY…)");
                }
                let items = &list(m, "(mode BODY…)")?[1..];
                let (mut cost_of, mut paws, mut k) = (None, None, 0);
                while let Some(a) = items.get(k).and_then(Sx::atom) {
                    let v = items
                        .get(k + 1)
                        .ok_or_else(|| Error { message: format!("{a} needs a value"), span: m.span() })?;
                    match a {
                        ":cost" => {
                            let c = cost(v, cx)?;
                            if binds_of(&c.parts).any(|b| cx.names.iter().any(|(_, n, _)| *n == b)) {
                                return err(v, "a mode's cost binds nothing yet: write `_` for its name");
                            }
                            cost_of = Some(c);
                        }
                        ":pawprints" => {
                            paws = Some(v.atom().and_then(|n| n.parse::<u8>().ok()).filter(|&n| n >= 1).ok_or_else(
                                || Error { message: "(mode :pawprints N …), N at least 1".into(), span: v.span() },
                            )?)
                        }
                        _ => {
                            return err(
                                m,
                                format!("unknown mode option `{a}`: (mode [:cost (cost …)] [:pawprints N] BODY…)"),
                            );
                        }
                    }
                    k += 2;
                }
                if spree && cost_of.is_none() {
                    return err(m, "a spree mode has a cost: (mode :cost (cost …) …) (702.172a)");
                }
                if pawprints.is_some() != paws.is_some() {
                    return err(m, "(choose-one :pawprints N …) and (mode :pawprints N …) go together (700.2i)");
                }
                if paws.zip(pawprints).is_some_and(|(p, total)| p > total) {
                    return err(m, "a mode with more pawprints than may be chosen");
                }
                opts.push((cost_of, paws, k));
            }
            let copies: Vec<usize> = opts
                .iter()
                .map(|(_, paws, _)| match (repeat, pawprints, paws) {
                    (false, ..) => 1,
                    (true, Some(total), Some(p)) => usize::from(total / p),
                    (true, ..) => usize::from(count.or(up_to).unwrap_or(1)),
                })
                .collect();
            let total: usize = copies.iter().sum();
            if any && total > 16 {
                return err(x, "more than 16 ways to choose modes (each copy of a repeated mode counts)");
            }
            if count.or(up_to).is_some_and(|c| usize::from(c) > total) {
                return err(x, "more modes to choose than there are");
            }
            let more = &mut cx.mode_more;
            more.unchosen = unchosen;
            more.pawprint_total = pawprints;
            for (w, ((c, paws, _), n)) in opts.iter().zip(&copies).enumerate() {
                for _ in 0..*n {
                    if repeat {
                        more.mode_of.push(w as u8 + 1);
                    }
                    if let Some(p) = paws {
                        more.pawprints.push(*p);
                    }
                    more.mode_costs.push(c.clone());
                }
            }
            if more.mode_costs.iter().all(Option::is_none) {
                more.mode_costs.clear();
            }
            let n = total as u32;
            let bind = cx.bind("%mode", Ty::Int, BindKind::Result);
            cx.modes = Some((n, bind));
            cx.modes_any = any;
            if any {
                // Bit i of the chosen set: (m / 2^i) − 2·(m / 2^(i+1)) = 1.
                // 700.2d: each copy of a mode that may be chosen again is a mode of its own, with its own
                // targets, run in sequence with the others of its run.
                let mut out = Vec::new();
                let copies_of =
                    modes.iter().zip(&opts).zip(&copies).flat_map(|((m, o), n)| (0..*n).map(move |_| (m, o.2)));
                for (i, (m, skip)) in copies_of.collect::<Vec<_>>().into_iter().enumerate() {
                    let items = &list(m, "(mode BODY…)")?[1 + skip..];
                    let k = items.iter().take_while(|x| x.head() == Some("target")).count();
                    for t in &items[..k] {
                        let earlier: Vec<Bind> = cx.mode_targets.iter().map(|t| t.bind).collect();
                        let mut slot = target_form(t, cx, &earlier)?;
                        slot.mode = Some(i as u32 + 1);
                        cx.mode_targets.push(slot);
                    }
                    let then = nested(&items[k..], cx)?;
                    let var = || Box::new(Expr::Var(bind));
                    let low = Expr::Div(var(), Box::new(Expr::Int(1 << i)));
                    let high = Expr::Mul(
                        Box::new(Expr::Int(2)),
                        Box::new(Expr::Div(var(), Box::new(Expr::Int(1 << (i + 1))))),
                    );
                    let bit = Expr::Sub(Box::new(low), Box::new(high));
                    let cond = Expr::Compare(Cmp::Eq, Box::new(bit), Box::new(Expr::Int(1)));
                    out.push(Stmt::If { cond, then, otherwise: Vec::new() });
                }
                // In order, as one statement.
                Stmt::If { cond: Expr::Bool(true), then: out, otherwise: Vec::new() }
            } else {
                let mut otherwise: Vec<Stmt> = Vec::new();
                for (i, m) in modes.iter().enumerate().rev() {
                    // 700.2, 601.2c: targets at the start of a mode are that mode's.
                    let items = &list(m, "(mode BODY…)")?[1 + opts[i].2..];
                    let k = items.iter().take_while(|x| x.head() == Some("target")).count();
                    for t in &items[..k] {
                        let earlier: Vec<Bind> = cx.mode_targets.iter().map(|t| t.bind).collect();
                        let mut slot = target_form(t, cx, &earlier)?;
                        slot.mode = Some(i as u32 + 1);
                        cx.mode_targets.push(slot);
                    }
                    let then = nested(&items[k..], cx)?;
                    let cond = Expr::Compare(Cmp::Eq, Box::new(Expr::Var(bind)), Box::new(Expr::Int(i as i64 + 1)));
                    otherwise = vec![Stmt::If { cond, then, otherwise }];
                }
                otherwise.pop().expect("a mode")
            }
        }
        //: (delayed PATTERN [:once] [:this-turn] [:next-turn] [:forever] [:if COND] (target …)… BODY…)
        //: Create a delayed triggered ability, which keeps this program's bindings (603.7). Its lifetime is
        //: always stated (603.7b: once, unless the text states a duration): `:once`: it triggers the next time
        //: only; `:this-turn`: each time until this turn ends; `:next-turn`: during the next turn only (with
        //: `:once`, the first time in it); `:forever`: each time, for the rest of the game (alone). With none of
        //: them it is refused. `:if`: an
        //: intervening "if" (603.4): it triggers only if COND holds as the event happens (a `:once` ability that
        //: didn't trigger keeps waiting), and does nothing if COND doesn't hold as it resolves. Its targets are
        //: chosen as it is put on the stack (603.3d).
        "delayed" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(delayed PATTERN …)".into(), span: x.span() })?;
            cx.scoped(|cx| {
                let pattern = pattern(pat, cx)?;
                pattern_used(pat, &pattern, PatternUse::Delayed)?;
                let mut i = 2;
                let (mut once, mut this_turn, mut next_turn, mut forever) = (false, false, false, false);
                let mut cond = None;
                while let Some(a) = l.get(i).and_then(Sx::atom) {
                    match a {
                        ":once" => once = true,
                        ":this-turn" => this_turn = true,
                        ":next-turn" => next_turn = true,
                        ":forever" => forever = true,
                        ":if" => {
                            let c =
                                l.get(i + 1).ok_or_else(|| Error { message: ":if COND".into(), span: l[i].span() })?;
                            let (e, t) = expr(c, cx)?;
                            expect(c, t, &[Ty::Bool], "a condition")?;
                            cond = Some(e);
                            i += 1;
                        }
                        _ => return err(&l[i], ":once, :this-turn, :next-turn, :forever or :if"),
                    }
                    i += 1;
                }
                if forever && (once || this_turn || next_turn) {
                    return err(
                        x,
                        "(delayed …): `:forever` is the whole lifetime: not with :once, :this-turn or :next-turn",
                    );
                }
                if !(forever || once || this_turn || next_turn) {
                    return err(
                        x,
                        "(delayed …) states its lifetime: :once, :this-turn, :next-turn or :forever (603.7b: a delayed \
                         triggered ability triggers only once unless it has a stated duration)",
                    );
                }
                let mut header = Header { cond, ..Header::default() };
                while let Some(f) = l.get(i).filter(|f| f.head() == Some("target")) {
                    let earlier: Vec<Bind> = header.targets.iter().map(|t| t.bind).collect();
                    header.targets.push(target_form(f, cx, &earlier)?);
                    i += 1;
                }
                // (Its body runs later, when `this` is what the object became: not `as-enters`'.)
                let outer = std::mem::replace(&mut cx.as_enters, false);
                let body = block(&l[i..], cx);
                cx.as_enters = outer;
                let body = body?;
                let program = std::sync::Arc::new(Program { header, body, binds: cx.kinds.clone() });
                Ok(Stmt::Delayed { pattern, once, this_turn, next_turn, program })
            })?
        }
        //: (reflexive (target …)… BODY…)
        //: A reflexive triggered ability, "when you do" (603.12): it triggers as this statement runs, so it is
        //: written where the action is known to have been done (inside the `if` that tests it). Its targets are
        //: chosen as it is put on the stack.
        "reflexive" => cx.scoped(|cx| {
            let mut header = Header::default();
            let mut i = 1;
            while let Some(f) = l.get(i).filter(|f| f.head() == Some("target")) {
                let earlier: Vec<Bind> = header.targets.iter().map(|t| t.bind).collect();
                header.targets.push(target_form(f, cx, &earlier)?);
                i += 1;
            }
            let body = block(&l[i..], cx)?;
            let program = std::sync::Arc::new(Program { header, body, binds: cx.kinds.clone() });
            Ok(Stmt::Reflexive { program })
        })?,
        //: (choose-number NAME :by P (:max Q [:counters-of OBJECT I] | :options ("WORDS" …)))
        //: The player chooses a number from 0 to Q, bound to NAME. `:counters-of`: it is a number of the object's
        //: counters of its kind number I (as `counters-of-kind` counts them), which the choice shows. `:options`:
        //: the choice is among these, said in words ("your choice of a +1/+1 counter or two charge counters":
        //: `("a +1/+1 counter" "two charge counters")`), the first being 0; the player sees the words.
        "choose-number" => {
            let (Some(name), None) = (pos.first().copied(), pos.get(2)) else {
                return err(x, "(choose-number NAME :by P (:max Q [:counters-of OBJECT I] | :options (\"WORDS\" …)))");
            };
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let options: Vec<String> = match named.get("options").copied().flatten() {
                Some(Sx::List(items, _)) if items.len() >= 2 => items
                    .iter()
                    .map(|i| match i {
                        Sx::Str(s, _) => Ok(s.clone()),
                        _ => err(i, "an option in words: a string"),
                    })
                    .collect::<Result<_, _>>()?,
                Some(o) => return err(o, ":options (\"WORDS\" \"WORDS\" …): two or more, in words"),
                None => Vec::new(),
            };
            let max = if options.is_empty() {
                named_expr(&named, "max", x, cx, &[Ty::Int])?
            } else if named.get("max").is_some() {
                return err(x, "choose-number: :options or :max, not both (the options say how many)");
            } else {
                Expr::Int(options.len() as i64 - 1)
            };
            let bind = cx.bind_name(name, Ty::Int, BindKind::Result, Blank::Refused)?;
            // `:counters-of OBJ I`: the number is of the object's kind of counters number I (shown with the choice).
            let counters = match (named.get("counters-of").copied().flatten(), pos.get(1)) {
                (Some(o), Some(i)) => {
                    let (oe, ot) = expr(o, cx)?;
                    expect(o, ot, &[Ty::Object], "an object")?;
                    let (ie, it) = expr(i, cx)?;
                    expect(i, it, &[Ty::Int], "a number")?;
                    Some(Box::new((oe, ie)))
                }
                (None, None) => None,
                _ => return err(x, "(choose-number NAME :by P :max Q [:counters-of OBJ I])"),
            };
            if counters.is_some() && !options.is_empty() {
                return err(x, "choose-number: :options or :counters-of, not both");
            }
            Stmt::ChooseNumber { bind, by, max, counters, options }
        }
        //: (choose-random NAME OBJECTS [:count N])
        //: N of the objects (default one) chosen at random, bound to NAME: "discards a card at random" (701.9b).
        "choose-random" => {
            let [name, set] = pos[..] else { return err(x, "(choose-random NAME OBJECTS [:count N])") };
            let (from, t) = expr(set, cx)?;
            expect(set, t, &[Ty::Objects], "objects")?;
            let count = match named.get("count").copied().flatten() {
                Some(n) => {
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    e
                }
                None => Expr::Int(1),
            };
            let bind = cx.bind_name(name, Ty::Objects, BindKind::Moved, Blank::Refused)?;
            cx.ordered.push(bind);
            Stmt::ChooseRandom { bind, from, count }
        }
        //: (cascade-actions PLAYER EXILED)
        //: 702.85b: the actions PLAYER may take "as you cascade" (each `(as-you-cascade NAME …)` rule of the
        //: effects PLAYER controls), with EXILED, the cards this cascade exiled, one after another. The
        //: prelude's cascade runs it after the last card is exiled, before the cast.
        "cascade-actions" => {
            let [p, ex] = pos[..] else { return err(x, "(cascade-actions PLAYER EXILED)") };
            let (player, t) = expr(p, cx)?;
            expect(p, t, &[Ty::Player], "a player")?;
            let (exiled, t) = expr(ex, cx)?;
            expect(ex, t, &[Ty::Objects], "objects")?;
            Stmt::CascadeActions { player, exiled }
        }
        //: (choose-random-player NAME PLAYERS)
        //: One of the players chosen at random, bound to NAME.
        "choose-random-player" => {
            let [name, set] = pos[..] else { return err(x, "(choose-random-player NAME PLAYERS)") };
            let (from, t) = expr(set, cx)?;
            expect(set, t, &[Ty::Players], "players")?;
            let bind = cx.bind_name(name, Ty::Player, BindKind::Result, Blank::Refused)?;
            Stmt::ChooseRandomPlayer { bind, from }
        }
        //: (choose-player NAME PLAYERS :by P)
        //: The player P chooses one of the players, bound to NAME; an only candidate is chosen without asking.
        "choose-player" => {
            let [name, set] = pos[..] else { return err(x, "(choose-player NAME PLAYERS :by P)") };
            let (from, t) = expr(set, cx)?;
            expect(set, t, &[Ty::Players], "players")?;
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let bind = cx.bind_name(name, Ty::Player, BindKind::Result, Blank::Refused)?;
            Stmt::ChoosePlayer { bind, from, by }
        }
        //: (choose-new-targets SPELL [:by P])
        //: You (or P) may choose new targets for the spell, target by target, leaving any of them unchanged
        //: (115.7d, 707.10c). The chooser is the effect's controller whoever controls the spell (Deflecting
        //: Swat on an opponent's spell); `:by` names another ("that player copies the spell and may choose
        //: new targets for that copy", demonstrate).
        "choose-new-targets" => {
            let [v] = pos[..] else { return err(x, "(choose-new-targets SPELL [:by P])") };
            let (e, t) = expr(v, cx)?;
            expect(v, t, &[Ty::Object], "a spell")?;
            let by = match named.get("by").copied().flatten() {
                Some(_) => Some(named_expr(&named, "by", x, cx, &[Ty::Player])?),
                None => None,
            };
            Stmt::ChooseNewTargets { spell: e, by }
        }
        //: (remember VALUE)
        //: (remember OBJECTS)
        //: This object remembers the value, a choice made as it enters (614.12a); `(chosen)` reads it. Objects
        //: (what was sacrificed as it entered, 607.2) are added to those it remembers, and read by
        //: `(remembered-objects this)`. An object remembers a value or objects, not both.
        "remember" => {
            let [v] = pos[..] else { return err(x, "(remember VALUE)") };
            let (e, t) = expr(v, cx)?;
            expect(v, t, &[Ty::Int, Ty::Object, Ty::Objects], "a value or objects")?;
            Stmt::Remember(e)
        }
        //: (effect :end-of-turn | :forever | :until-your-next-turn | :until-end-of-your-next-turn
        //:   | :until-your-next-end-step | :until-control-lost | (:during-next-turn-of P) | (:through-next-untap-of P)
        //:   | (:next-time [:this-turn]) | (:while COND) RULE…)
        //: Create a continuous effect with these rules that lasts for the duration (611.2a); the objects it
        //: affects are fixed as it begins (611.2c). `:end-of-turn` ends in the cleanup step (514.2);
        //: `:until-your-next-end-step` as your next end step begins (513.1; not the one under way);
        //: `(:next-time)` is used up the first time it applies (615.8, 701.19a), and its rules are `replace` or
        //: `prevent`; `(:while COND)` is "for as long as", and doesn't resume once COND fails (611.2b).
        //: `:until-control-lost` ends the first time no object it affects is under your control, following a
        //: spell onto the battlefield (400.7a; suspend's haste, 702.62a): one of its rules affects objects.
        "effect" => {
            let d = l.get(1).ok_or_else(|| Error { message: "(effect DURATION RULE…)".into(), span: x.span() })?;
            // A duration given as a list is checked against its shape (an option too many was ignored).
            let shape = match d.head() {
                Some(":during-next-turn-of") => Some("(:during-next-turn-of P)"),
                Some(":through-next-untap-of") => Some("(:through-next-untap-of P)"),
                Some(":next-time") => Some("(:next-time [:this-turn])"),
                Some(":while") => Some("(:while COND)"),
                _ => None,
            };
            if let Some(s) = shape {
                super::signature::shape(d, s)?;
            }
            let duration = match (d.atom(), d.head()) {
                (Some(":end-of-turn"), _) => Duration::EndOfTurn,
                (Some(":forever"), _) => Duration::Forever,
                (Some(":until-your-next-turn"), _) => Duration::UntilYourNextTurn,
                (Some(":until-end-of-your-next-turn"), _) => Duration::ThroughYourNextTurn,
                (Some(":until-control-lost"), _) => Duration::UntilControlLost,
                (Some(":until-your-next-end-step"), _) => Duration::UntilYourNextEndStep,
                (_, Some(":during-next-turn-of")) => {
                    let p = list(d, "(:during-next-turn-of P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:during-next-turn-of P)".into(), span: d.span() })?;
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Duration::DuringNextTurnOf(e)
                }
                (_, Some(":through-next-untap-of")) => {
                    let p = list(d, "(:through-next-untap-of P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:through-next-untap-of P)".into(), span: d.span() })?;
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Duration::ThroughNextUntapOf(e)
                }
                (_, Some(":next-time")) => Duration::NextTime {
                    this_turn: list(d, "(:next-time)")?[1..].iter().any(|a| a.atom() == Some(":this-turn")),
                },
                (_, Some(":while")) => {
                    let c = list(d, "(:while COND)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:while COND)".into(), span: d.span() })?;
                    let (e, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Bool], "a condition")?;
                    Duration::While(e)
                }
                _ => return err(x, "(effect :end-of-turn|:forever|(:next-time [:this-turn])|(:while COND) RULE…)"),
            };
            let mut on_objects = false;
            let rules = l[2..]
                .iter()
                .map(|r| {
                    cx.affected = None;
                    let rule = rule(r, cx);
                    on_objects |= matches!(rule, Ok(Rule::Affect { .. })) && cx.affected == Some(Ty::Object);
                    rule
                })
                .collect::<Result<Vec<_>, _>>()?;
            // 611.2c: an effect's spells would be those on the stack as it begins: "spells you cast" is a static's.
            if rules.iter().any(
                |r| matches!(r, Rule::Affect { mods, .. } if mods.iter().any(|m| matches!(m, Mod::SpellsHave(..)))),
            ) {
                return err(
                    x,
                    "`spells-have` is for a static ability: an effect's spells would be fixed as it begins (611.2c)",
                );
            }
            // 615.8, 701.19a: only a replacement or prevention is used up as it applies.
            if matches!(duration, Duration::NextTime { .. }) && !rules.iter().all(|r| matches!(r, Rule::Replace { .. }))
            {
                return err(
                    x,
                    "`(:next-time)` lasts until a replacement or prevention applies: its rules must be `replace` or `prevent` (615.8)",
                );
            }
            // 611.2a: "until you lose control of it" ends when no object it affects is yours: an
            // effect that affects no object would end at once.
            // 601.2b, 106.3: an optional cost and "spend only mana from …" are read from a card's own
            // static abilities, never from an effect.
            if rules.iter().any(|r| {
                matches!(r, Rule::Affect { mods, .. }
                    if mods.iter().any(|m| matches!(m, Mod::OptionalCost { .. } | Mod::SpendOnlyFrom(_))))
            }) {
                return err(
                    x,
                    "`optional-cost` and `spend-only-from` are read from a card's own static abilities, not an effect (601.2b, 106.3)",
                );
            }
            if duration == Duration::UntilControlLost && !on_objects {
                return err(
                    x,
                    "`:until-control-lost` needs a rule that affects objects: it ends when none is yours (611.2a)",
                );
            }
            Stmt::Effect { duration, rules }
        }
        //: (pay (cost …) :by P [:optional])
        //: The player pays the cost during resolution (118.12). `:optional`: they may pay; a player who can't
        //: isn't asked (118.3). `as` binds whether it was paid; the cost's parts bind what was sacrificed,
        //: discarded, exiled, returned or tapped (nothing if it wasn't paid).
        "pay" => {
            let [c] = pos[..] else { return err(x, "(pay (cost …) :by P [:optional])") };
            let cost = cost(c, cx)?;
            Stmt::Pay {
                cost,
                by: named_expr(&named, "by", x, cx, &[Ty::Player])?,
                optional: named.contains_key("optional"),
            }
        }
        _ => Stmt::Verb(verb(head, x, &pos, &named, cx)?),
    };
    named.finish(x)?;
    out.push(s);
    Ok(())
}

/// `(each-may NAME PLAYERS BODY…)`, bound by `as` (`name`) or not: each player of PLAYERS, in turn order from
/// the active player, chooses whether to do the body, then those who did act at once (101.4). Composed: a
/// `together` over a `for-each` whose `may` yields the player who chose to, the `as` binding those players.
fn each_may(x: &Sx, name: Option<&Sx>, cx: &mut Cx) -> Result<Stmt, Error> {
    const SHAPE: &str = "(each-may NAME PLAYERS BODY…)";
    let l = list(x, SHAPE)?;
    let [_, p, players, body @ ..] = l else { return err(x, SHAPE) };
    if body.is_empty() {
        return err(x, SHAPE);
    }
    let sp = x.span();
    let atom = |s: &str| Sx::Atom(s.into(), sp);
    let from_active = Sx::List(vec![atom("players-from"), Sx::List(vec![atom("active-player")], sp)], sp);
    // 101.4: PLAYERS in turn order, starting with the active player.
    let order = Sx::List(
        vec![atom("except"), from_active.clone(), Sx::List(vec![atom("except"), from_active, players.clone()], sp)],
        sp,
    );
    let (_, t) = expr(players, cx)?;
    expect(players, t, &[Ty::Players], "players")?;
    let (over, _) = expr(&order, cx)?;
    let ys = name.map(|n| cx.bind_name(n, Ty::Players, BindKind::Result, Blank::Refused)).transpose()?;
    let outer = std::mem::replace(&mut cx.together, true);
    let each = cx.scoped(|cx| {
        let bind = cx.bind_name(p, Ty::Player, BindKind::Result, Blank::Refused)?;
        cx.fresh += 1;
        let did = cx.bind(&format!("%did{}", cx.fresh), Ty::Bool, BindKind::Result);
        let may = Stmt::May { by: Expr::Var(bind), body: nested(body, cx)? };
        Ok(Stmt::ForEach {
            bind,
            over,
            body: vec![
                Stmt::As { bind: did, stmt: Box::new(may) },
                Stmt::If { cond: Expr::Var(did), then: vec![Stmt::Yield(Expr::Var(bind))], otherwise: Vec::new() },
            ],
        })
    });
    cx.together = outer;
    let each = each?;
    let inner = match ys {
        Some(bind) => Stmt::As { bind, stmt: Box::new(each) },
        None => each,
    };
    if pays(std::slice::from_ref(&inner)) {
        return err(x, "each-may: a payment would be made before the others choose (101.4)");
    }
    Ok(Stmt::Together(vec![inner]))
}

/// `(as NAME (vote …))` (701.38): the votes' record is reset, then each voter, in turn order from the first,
/// casts their votes one by one (701.38d: the additional ones with theirs, the optional ones each a `may`),
/// each a choice (`choose-number` among the options in words, `choose`/`choose-player` among SET) recorded
/// by `Stmt::RecordVote`.
fn vote(x: &Sx, name: &Sx, cx: &mut Cx) -> Result<Vec<Stmt>, Error> {
    const SHAPE: &str = "(vote [:from P] (:options (WORD…) | :for SET) [:secret])";
    let l = list(x, SHAPE)?;
    let (pos, named) = super::args(&l[1..], &["secret"]);
    if !pos.is_empty() {
        return err(x, SHAPE);
    }
    let secret = named.contains_key("secret");
    let sp = x.span();
    let atom_ = |s: &str| Sx::Atom(s.into(), sp);
    let first = match named.get("from").copied().flatten() {
        Some(p) => p.clone(),
        None if secret => Sx::List(vec![atom_("active-player")], sp),
        None => return err(x, "a vote says who votes first: :from P (701.38a)"),
    };
    let (_, t) = expr(&first, cx)?;
    expect(&first, t, &[Ty::Player], "a player")?;
    let (over, _) = expr(&Sx::List(vec![atom_("players-from"), first], sp), cx)?;
    let words: Option<Vec<String>> = match named.get("options").copied().flatten() {
        Some(Sx::List(items, _)) if items.len() >= 2 => {
            let mut ws = Vec::new();
            for i in items {
                let w = atom(i, "an option: a word")?;
                // (An option word is a name, never an option of the form: `:secret` inside is a mistake.)
                if w.starts_with(':') || ws.iter().any(|x: &String| x == w) {
                    return err(i, "an option: a word, each once (:options (WORD WORD …))");
                }
                ws.push(w.to_string());
            }
            Some(ws)
        }
        Some(o) => return err(o, ":options (WORD WORD …): two or more"),
        None => None,
    };
    let set = named.get("for").copied().flatten();
    let kind = match (&words, set) {
        (Some(_), None) => Ty::Int,
        (None, Some(s)) => match expr(s, cx)?.1 {
            Ty::Objects => Ty::Object,
            Ty::Players => Ty::Player,
            _ => return err(s, "a vote is for objects or players"),
        },
        _ => return err(x, "a vote is for :options (WORD …) or :for SET, one of them"),
    };
    named.finish(x)?;
    let v = cx.bind_name(name, Ty::Votes, BindKind::Result, Blank::Refused)?;
    cx.votes.push((v, words.clone(), kind));
    let each = cx.scoped(|cx| {
        cx.fresh += 1;
        let voter_name = format!("%voter{}", cx.fresh);
        let voter = cx.bind(&voter_name, Ty::Player, BindKind::Result);
        // One vote of the voter: their choice, recorded.
        let one = |cx: &mut Cx| -> Result<Vec<Stmt>, Error> {
            cx.fresh += 1;
            let choice_name = format!("%vote{}", cx.fresh);
            let mut out = Vec::new();
            match (&words, set) {
                (Some(w), _) => {
                    let bind = cx.bind(&choice_name, Ty::Int, BindKind::Result);
                    out.push(Stmt::ChooseNumber {
                        bind,
                        by: Expr::Var(voter),
                        max: Expr::Int(w.len() as i64 - 1),
                        counters: None,
                        options: w.clone(),
                    });
                }
                (None, Some(s)) => {
                    let head = if kind == Ty::Player { "choose-player" } else { "choose" };
                    let form = Sx::List(
                        vec![atom_(head), atom_(&choice_name), s.clone(), atom_(":by"), atom_(&voter_name)],
                        sp,
                    );
                    stmt(&form, cx, &mut out)?;
                }
                (None, None) => unreachable!("checked"),
            }
            let (choice, _) = expr(&atom_(&choice_name), cx)?;
            out.push(Stmt::RecordVote { into: v, voter: Expr::Var(voter), choice, secret });
            Ok(out)
        };
        cx.fresh += 1;
        let n = cx.bind(&format!("%votes{}", cx.fresh), Ty::Int, BindKind::Result);
        let votes = Stmt::ForEach { bind: n, over: Expr::VotesCast(Box::new(Expr::Var(voter)), false), body: one(cx)? };
        cx.fresh += 1;
        let m = cx.bind(&format!("%votes{}", cx.fresh), Ty::Int, BindKind::Result);
        let optional = Stmt::ForEach {
            bind: m,
            over: Expr::VotesCast(Box::new(Expr::Var(voter)), true),
            body: vec![Stmt::May { by: Expr::Var(voter), body: one(cx)? }],
        };
        Ok(Stmt::ForEach { bind: voter, over, body: vec![votes, optional] })
    })?;
    // (Anything but votes is no votes: the record starts empty.)
    let mut out = vec![Stmt::Let { bind: v, expr: Expr::Int(0) }, each];
    if secret {
        out.push(Stmt::RevealVotes(v));
    }
    Ok(out)
}

pub(super) fn named_expr(named: &Named, key: &str, at: &Sx, cx: &mut Cx, want: &[Ty]) -> Result<Expr, Error> {
    let v = named
        .get(key)
        .copied()
        .flatten()
        .ok_or_else(|| Error { message: format!(":{key} is required"), span: at.span() })?;
    let (e, t) = expr(v, cx)?;
    expect(v, t, want, &format!("{want:?}"))?;
    Ok(e)
}

pub(super) fn zone(x: &Sx) -> Result<ZoneName, Error> {
    Ok(match atom(x, "zone")? {
        "library" => ZoneName::Library,
        "hand" => ZoneName::Hand,
        "battlefield" => ZoneName::Battlefield,
        "graveyard" => ZoneName::Graveyard,
        "stack" => ZoneName::Stack,
        "exile" => ZoneName::Exile,
        "command" => ZoneName::Command,
        z => return err(x, format!("unknown zone {z}")),
    })
}

/// `:total-mana-value-at-most N` / `:total-power-at-most N` of a target slot or a `choose`: "any
/// number of … with total mana value (power) N or less" (107.1b: a negative power counts).
fn total_option(named: &Named, at: &Sx, cx: &mut Cx) -> Result<Option<(tcg_ir::TotalOf, Expr)>, Error> {
    let mv = named.get("total-mana-value-at-most").copied().flatten();
    let pw = named.get("total-power-at-most").copied().flatten();
    let (kind, v) = match (mv, pw) {
        (Some(v), None) => (tcg_ir::TotalOf::ManaValue, v),
        (None, Some(v)) => (tcg_ir::TotalOf::Power, v),
        (None, None) => return Ok(None),
        _ => return err(at, ":total-mana-value-at-most and :total-power-at-most are exclusive"),
    };
    let (e, t) = expr(v, cx)?;
    expect(v, t, &[Ty::Int], "a number")?;
    Ok(Some((kind, e)))
}

/// `:distinct EXPR`, `:same EXPR`, `:different-names` on a choice or a target slot (601.2c, 201.2b):
/// relations every two chosen objects have. EXPR is read on each object as `it`.
fn among_options(named: &Named, cx: &mut Cx) -> Result<Vec<tcg_ir::Among>, Error> {
    let mut out = Vec::new();
    for (k, same) in [("distinct", false), ("same", true)] {
        if let Some(v) = named.get(k).copied().flatten() {
            let saved = cx.it.replace(Ty::Object);
            let r = expr(v, cx);
            cx.it = saved;
            let (e, t) = r?;
            expect(v, t, &[Ty::Int, Ty::Player, Ty::Bool], "a number, a player or yes/no read on each (`it`)")?;
            out.push(if same { tcg_ir::Among::Same(e) } else { tcg_ir::Among::Distinct(e) });
        }
    }
    if named.contains_key("different-names") {
        out.push(tcg_ir::Among::DifferentNames);
    }
    Ok(out)
}
