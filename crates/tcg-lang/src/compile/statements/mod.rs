//! Programs (arch: language.ir.program) and costs (arch: language.ir.families): blocks, statements, targets, and the forms that
//! nest them.

use super::*;

mod bindings;
mod choices;
mod control;
mod effects;

/// One subfamily's statements: `None` when `head` is none of them (then it is a verb).
type Subfamily = fn(&str, &Sx, &[Sx], &[&Sx], &Named, &mut Cx) -> Result<Option<Stmt>, Error>;

/// The subfamilies, in the order of the language reference.
const SUBFAMILIES: [Subfamily; 4] =
    [bindings::stmt_bindings, choices::stmt_choices, control::stmt_control, effects::stmt_effects];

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
    if head == "as" && pos.get(1).and_then(|i| i.head()) == Some("vote") {
        let stmts = vote(pos[1], pos[0], cx)?;
        named.finish(x)?;
        out.extend(stmts);
        return Ok(());
    }
    let s = match SUBFAMILIES.iter().try_fold(None, |s, sub| match s {
        Some(s) => Ok(Some(s)),
        None => sub(head, x, l, &pos, &named, cx),
    })? {
        Some(s) => s,
        None => Stmt::Verb(verb(head, x, &pos, &named, cx)?),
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
