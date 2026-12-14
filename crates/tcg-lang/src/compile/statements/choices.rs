//! Statements (arch: language.ir.program): Choices: players choose objects, modes, numbers, colors, names.

use super::*;

/// The statements of this subfamily (see `stmt`); `None`: not one of them.
pub(super) fn stmt_choices(
    head: &str,
    x: &Sx,
    l: &[Sx],
    pos: &[&Sx],
    named: &Named,
    cx: &mut Cx,
) -> Result<Option<Stmt>, Error> {
    Ok(Some(match head {
        //: (choose NAME SET :by P [:count N | :up-to N] [:total-mana-value-at-most N | :total-power-at-most N] [:distinct EXPR] [:same EXPR] [:different-names] [:hidden] [:in-order])
        //: The player chooses N objects of SET (default one; `:up-to`: N or fewer), bound to NAME. Without
        //: `:up-to`, when SET has no more than N, all of them are chosen without asking (609.3), unless their
        //: order is chosen; with `:up-to` the player is always asked. `:in-order` (written last): the order
        //: chosen matters, for cards put on a library (401.4). `:hidden`: the choice is made out of the
        //: other players' sight (a hand, a library); it is a hint for hosts, recorded and not read by the
        //: engine, since hidden information is the page's job (arch: web.online.hidden).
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
            let by = named_expr(named, "by", x, cx, &[Ty::Player])?;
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
            let total = total_option(named, x, cx)?;
            let among = among_options(named, cx)?;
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
            let by = named_expr(named, "by", x, cx, &[Ty::Player])?;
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
        //: (choose-number NAME :by P (:max Q [:counters-of OBJECT I] | :options ("WORDS" …)))
        //: The player chooses a number from 0 to Q, bound to NAME. `:counters-of`: it is a number of the object's
        //: counters of its kind number I (as `counters-of-kind` counts them), which the choice shows. `:options`:
        //: the choice is among these, said in words ("your choice of a +1/+1 counter or two charge counters":
        //: `("a +1/+1 counter" "two charge counters")`), the first being 0; the player sees the words.
        "choose-number" => {
            let (Some(name), None) = (pos.first().copied(), pos.get(2)) else {
                return err(x, "(choose-number NAME :by P (:max Q [:counters-of OBJECT I] | :options (\"WORDS\" …)))");
            };
            let by = named_expr(named, "by", x, cx, &[Ty::Player])?;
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
                named_expr(named, "max", x, cx, &[Ty::Int])?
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
            let by = named_expr(named, "by", x, cx, &[Ty::Player])?;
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
                Some(_) => Some(named_expr(named, "by", x, cx, &[Ty::Player])?),
                None => None,
            };
            Stmt::ChooseNewTargets { spell: e, by }
        }
        _ => return Ok(None),
    }))
}
