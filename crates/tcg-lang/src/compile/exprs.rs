//! Expressions and predicates (ir-v2 §7): values, object sets, comparisons, selectors.

use super::*;

/// Whether a predicate asks for a zone.
fn zoned(p: &Pred) -> bool {
    has_pred(p, &|q| matches!(q, Pred::InZone(_)))
}

/// Whether a predicate, or one it combines with `not`, `and` or `or`, matches `f`.
pub(super) fn has_pred(p: &Pred, f: &dyn Fn(&Pred) -> bool) -> bool {
    f(p) || match p {
        Pred::Not(q) => has_pred(q, f),
        Pred::And(v) | Pred::Or(v) => v.iter().any(|q| has_pred(q, f)),
        _ => false,
    }
}

pub(super) fn expr(x: &Sx, cx: &mut Cx) -> Result<(Expr, Ty), Error> {
    super::signature::check("expressions", x)?;
    if let Some(a) = x.atom() {
        if let Ok(n) = a.parse::<i64>() {
            return Ok((Expr::Int(n), Ty::Int));
        }
        // A mana cost literal ({2}{U}).
        if a.starts_with('{') {
            return Ok((Expr::Mana(mana(x)?), Ty::Mana));
        }
        return match a {
            //: (this)
            //: Atom: the object the ability is on: this card, spell or permanent. Yields an object.
            "this" => Ok((Expr::This, Ty::Object)),
            // 107.3: X, unless a binding named `x` is in scope.
            //: (x)
            //: Atom: the value of X announced for this spell or ability, or for the spell this permanent was
            //: (107.3); a binding named `x` in scope shadows it. Yields a number.
            "x" if cx.lookup("x").is_none() => Ok((Expr::X, Ty::Int)),
            //: (it)
            //: Atom: inside the modifications of an `affect`, the object being affected, one at a time. Yields an
            //: object. In an `affect` on players it is refused: nothing sets it to the player (611.3a). Elsewhere,
            //: inside the number of a `power`, `toughness` or `mana-value` comparison: the object being checked.
            "it" if cx.it == Some(Ty::Player) => err(
                x,
                "`it` in an `affect` on players is never the player: name the players in the modification (611.3a)",
            ),
            "it" if cx.it.is_some() => Ok((Expr::It, cx.it.expect("it"))),
            //: (you)
            //: Atom: the ability's controller (109.5). Yields a player.
            "you" => Ok((Expr::You, Ty::Player)),
            //: (true)
            //: Atom: yes. Yields yes/no.
            "true" => Ok((Expr::Bool(true), Ty::Bool)),
            //: (false)
            //: Atom: no. Yields yes/no.
            "false" => Ok((Expr::Bool(false), Ty::Bool)),
            _ => {
                if let Some((b, t)) = cx.lookup(a) {
                    Ok((Expr::Var(b), t))
                } else if let Some(m) = cx.prelude.selectors.get(a).cloned() {
                    selector_call(&m, &[], x, cx)
                } else if a == "_" {
                    err(x, "`_` binds nothing and can't be read: name the binding to read it")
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
        //: (players)
        //: Every player still in the game, in turn order from the active player (101.4). Yields players.
        "players" => (Expr::Players, Ty::Players),
        //: (players-from P)
        //: Every player still in the game, in turn order starting with P ("starting with you, each player …",
        //: 101.4). Yields players.
        "players-from" => (Expr::PlayersFrom(b(one(cx, &[Ty::Player])?)), Ty::Players),
        //: (defending-players)
        //: Every defending player of this combat, in turn order: one with two players (506.2), each opponent
        //: the active player may attack otherwise (802.2). Yields players.
        "defending-players" => (Expr::DefendingPlayers, Ty::Players),
        //: (colors-among OBJECTS)
        //: The number of different colors among the objects (105.1). Yields a number.
        "colors-among" => (Expr::ColorsAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        //: (card-types-among OBJECTS)
        //: The number of different card types among the objects (205.2a). Yields a number.
        "card-types-among" => (Expr::CardTypesAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        //: (names-among OBJECTS)
        //: The number of different names among the objects, "differently named" (201.2b); an object without a
        //: name adds none. Yields a number.
        "names-among" => (Expr::NamesAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        //: (emblems PLAYERS "Name")
        //: The players' emblems with that name, in the command zone (114.1). Yields objects.
        "emblems" => {
            let p = one(cx, &[Ty::Player, Ty::Players])?;
            match l.get(2) {
                Some(Sx::Str(n, _)) => (Expr::Emblems(b(p), n.clone()), Ty::Objects),
                _ => return err(x, "(emblems PLAYERS \"Name\")"),
            }
        }
        //: (designation-value OBJECT NAME)
        //: The value the object's designation of that name was given with (701.37c: the X of "monstrosity X");
        //: 0 if it doesn't have the designation. Yields a number.
        "designation-value" => {
            let o = one(cx, &[Ty::Object, Ty::Objects])?;
            let n =
                l.get(2).ok_or_else(|| Error { message: "(designation-value OBJECT NAME)".into(), span: x.span() })?;
            (Expr::DesignationValue(b(o), atom(n, "a designation")?.to_string()), Ty::Int)
        }
        //: (counter-kinds OBJECT)
        //: The number of kinds of counters on the object (122.1). Yields a number.
        "counter-kinds" => (Expr::CounterKinds(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (party-size PLAYERS)
        //: The number of creatures in the player's party: up to one each of Cleric, Rogue, Warrior and Wizard
        //: (700.8), counted to get the highest result (700.8b); several players are summed. Yields a number.
        "party-size" => (Expr::PartySize(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Int),
        //: (devotion PLAYERS COLOR [COLOR])
        //: The player's devotion to the color, or to the two colors: the mana symbols of those colors among the
        //: mana costs of permanents they control (700.5). Yields a number.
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
        //: (when COND SET)
        //: SET (objects or players) if COND holds, else nothing: a set that exists only under a condition
        //: ("search target opponent's library", only if you can search: 701.23a). Yields SET's kind.
        "when" => {
            let c = l.get(1).ok_or_else(|| Error { message: "(when COND SET)".into(), span: x.span() })?;
            let s = l.get(2).ok_or_else(|| Error { message: "(when COND SET)".into(), span: x.span() })?;
            let (ce, ct) = expr(c, cx)?;
            expect(c, ct, &[Ty::Bool], "a condition")?;
            let (se, st) = expr(s, cx)?;
            expect(s, st, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], "objects or players")?;
            (Expr::When(b(ce), b(se)), st)
        }
        //: (except PLAYERS PLAYERS)
        //: The first players without the second, "each other opponent". Yields players.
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
        //: (opponents [PLAYER])
        //: The opponents of the player (default: you): every other player in the game (102.2). Yields players.
        "opponents" => {
            let of = if l.len() > 1 { one(cx, &[Ty::Player])? } else { Expr::You };
            (Expr::Opponents(b(of)), Ty::Players)
        }
        // A target that may be a player ("target player or planeswalker"): a player is their own
        // ("creatures controlled by that player or by that planeswalker's controller").
        //: (controller-of OBJECT)
        //: The controller of the object (110.2), as it last existed if it has left (608.2h); given a target that
        //: is a player, that player. Yields a player.
        "controller-of" => (Expr::ControllerOf(b(one(cx, &[Ty::Object, Ty::Target])?)), Ty::Player),
        //: (paired-with OBJECT)
        //: The creature the object is paired with by soulbond, none if it is unpaired (702.95b). Yields objects.
        "paired-with" => (Expr::PairedWith(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (encoded-on CARD)
        //: The creature the card is encoded on by `encode` (702.99b): none once the card has left exile or the
        //: creature the battlefield, and the same creature after it changes controller or stops being a
        //: creature (702.99c). Yields objects.
        "encoded-on" => (Expr::EncodedOn(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (saddlers OBJECT)
        //: The creatures that saddled the object this turn (702.171c). Yields objects.
        "saddlers" => (Expr::Saddlers(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (unlocked-doors OBJECTS)
        //: The number of unlocked halves (doors, 709.5j) among the Rooms (709.5c). Yields a number.
        "unlocked-doors" => (Expr::UnlockedDoors(b(one(cx, &[Ty::Objects, Ty::Object])?)), Ty::Int),
        //: (cast-before SPELL)
        //: The number of other spells cast before the spell this turn, by any player: the storm count (702.40a).
        //: Yields a number.
        "cast-before" => (Expr::CastBefore(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (mana-spent OBJECT [COLOR|colorless] [:from PRED])
        //: The amount of mana spent to cast the spell, or the spell the permanent was (601.2h, 400.7d): all of
        //: it, or only mana of that color. `:from` counts only mana whose source matched PRED when it was
        //: produced (106.3: "mana from a Treasure"). Yields a number.
        "mana-spent" => {
            let o = l.get(1).ok_or_else(|| Error { message: "(mana-spent X [COLOR])".into(), span: x.span() })?;
            let (e, t) = expr(o, cx)?;
            expect(o, t, &[Ty::Object], "an object")?;
            let (from, rest) = match l.iter().position(|a| a.atom() == Some(":from")) {
                Some(i) => {
                    let p = l.get(i + 1).ok_or_else(|| Error { message: ":from PRED".into(), span: x.span() })?;
                    (Some(source_pred(p, pred(p, cx)?)?), &l[..i])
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
        //: (excess-damage OBJECT)
        //: The excess damage most recently dealt to the permanent, "the excess damage dealt this way" (120.10):
        //: 0 when the most recent damage dealt to it had none.
        //: Yields a number.
        "excess-damage" => (Expr::ExcessDamage(b(one(cx, &[Ty::Object, Ty::Objects, Ty::Target])?)), Ty::Int),
        //: (owner-of OBJECT)
        //: The owner of the object (108.3), as it last existed if it has left (608.2h). Yields a player.
        "owner-of" => (Expr::OwnerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        //: (permanents [PRED])
        //: The permanents (110.1) matching the predicate (default: all). Yields objects.
        "permanents" => (
            Expr::Objects { zones: vec![ZoneName::Battlefield], owner: None, pred: pred_opt(l.get(1), cx)? },
            Ty::Objects,
        ),
        //: (spells [PRED])
        //: The spells on the stack (112.1) matching the predicate, topmost first; abilities on the stack are
        //: `(abilities)`. Yields objects.
        "spells" => {
            (Expr::Objects { zones: vec![ZoneName::Stack], owner: None, pred: pred_opt(l.get(1), cx)? }, Ty::Objects)
        }
        //: (cards-in PLAYERS ZONE [PRED])
        //: The cards those players own in the zone that match the predicate: a hand, library (top first) or
        //: graveyard is its owner's (400.1). Yields objects.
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
        //: (objects ZONE|any [PRED])
        //: The objects in the zone, every player's, that match the predicate; `any` is the battlefield, stack,
        //: hand, graveyard, exile and library together (a rule that applies in every zone). Yields objects.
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
        //: (chosen)
        //: The value this object remembers from a choice made as it entered (614.12a): a color, a creature type,
        //: a card name. Yields a number that `color-is`, `subtype-value`, `named` and the like read.
        "chosen" => (Expr::Chosen, Ty::Int),
        //: (linked)
        //: The objects this object exiled with its linked ability, "the exiled cards" (607.2a). Yields objects.
        "linked" => (Expr::Linked, Ty::Objects),
        //: (some-player NAME PLAYERS COND)
        //: Whether COND holds for some player of the set, each bound to NAME in turn. Yields yes/no. A player of
        //: the set who has left the game counts when COND reads turn history ("if an opponent lost life this
        //: turn", 800.4i), never for what they are now.
        //: (max-over NAME SET EXPR)
        //: The greatest value of EXPR over a set of players or objects, each bound to NAME in turn; 0 for an
        //: empty set. Yields a number.
        //: (sum-over NAME SET EXPR)
        //: The sum of EXPR over a set of players or objects, each bound to NAME in turn. Yields a number.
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
                let bind = cx.bind_name(n, elem, kind, Blank::Allowed)?;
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
        //: (active-player)
        //: The player whose turn it is (102.1). Yields a player.
        "active-player" => (Expr::ActivePlayer, Ty::Player),
        //: (your-turn)
        //: Whether you are the active player, "during your turn" (102.1). Yields yes/no.
        "your-turn" => (Expr::YourTurn, Ty::Bool),
        //: (kicked)
        //: Whether this spell was kicked, or this permanent was a kicked spell (702.33d). Yields yes/no.
        "kicked" => (Expr::Kicked, Ty::Bool),
        //: (counters-of-kind OBJECT I)
        //: How many counters there are of the object's kind of counters number I, from 0 (122.1): `(for-each i
        //: (counter-kinds X) …)` goes through them; an object that has left, as it last existed (608.2h). Yields
        //: a number.
        "counters-of-kind" => {
            let o = one(cx, &[Ty::Object])?;
            let i = l.get(2).ok_or_else(|| Error { message: "(counters-of-kind O I)".into(), span: x.span() })?;
            let (e, t) = expr(i, cx)?;
            expect(i, t, &[Ty::Int], "a number")?;
            (Expr::CountersOfKind(b(o), b(e)), Ty::Int)
        }
        //: (times-kicked)
        //: How many times this spell, or the spell this permanent was, was kicked (702.33c, 702.33d). Yields a
        //: number.
        "times-kicked" => (Expr::TimesKicked, Ty::Int),
        //: (times-resolved-this-turn)
        //: In a resolving ability: how many times this ability of this object has resolved this turn, this
        //: resolution included (608.2): "if this is the second time this ability has resolved this turn" is
        //: `(= (times-resolved-this-turn) 2)`. An ability that didn't resolve (countered, its targets illegal,
        //: 608.2b; its intervening "if" false, 603.4) isn't counted, and the object a permanent becomes after a
        //: zone change counts from none (400.7). Yields a number.
        "times-resolved-this-turn" => (Expr::TimesResolvedThisTurn, Ty::Int),
        //: (starting-life PLAYER)
        //: The player's starting life total (103.4): 20, or the variant's (40 in Commander, 103.4c). Yields a
        //: number.
        "starting-life" => (Expr::StartingLife(b(one(cx, &[Ty::Player])?)), Ty::Int),
        //: (colors-spent OBJECT)
        //: The number of colors of mana spent to cast the spell, or the spell the permanent was (105.1, 400.7d):
        //: converge and sunburst (702.44a). Yields a number.
        "colors-spent" => (Expr::ColorsSpent(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (action-times PLAYER ACTION)
        //: How many times the player takes the keyword action they would take once: 1, changed by
        //: `(repeat-action ACTION N)` (614.1a). Yields a number.
        "action-times" => {
            let p = one(cx, &[Ty::Player])?;
            let a = l.get(2).and_then(Sx::atom);
            let a = a.ok_or_else(|| Error { message: "(action-times P ACTION)".into(), span: x.span() })?;
            (Expr::ActionTimes(b(p), a.to_string()), Ty::Int)
        }
        //: (attacked-this-combat PLAYER)
        //: The players PLAYER attacked with a creature this combat (508.1b, 702.121a); attacking a planeswalker or
        //: battle isn't attacking a player. Yields players.
        "attacked-this-combat" => (Expr::AttackedThisCombat(b(one(cx, &[Ty::Player])?)), Ty::Players),
        //: (has-city-blessing PLAYER)
        //: Whether the player has the city's blessing (702.131c). Yields yes/no.
        "has-city-blessing" => (Expr::HasCityBlessing(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        //: (votes VOTE [CHOICE] [:by P])
        //: The number of votes of the vote bound by `(as v (vote …))` (701.38): for CHOICE (one of its options in
        //: words, or an object or player it was for), cast by P; with neither, all of them. "If grace gets more
        //: votes" is `(> (votes v grace) (votes v condemnation))`; "for each money vote, … the voter" is
        //: `(for-each p (players) (for-each _ (votes v money :by p) …))`. Yields a number.
        "votes" => {
            const SHAPE: &str = "(votes VOTE [CHOICE] [:by P])";
            let (v, words, kind) = vote_named(l.get(1), x, cx)?;
            let (pos, named) = super::args(&l[2..], &[]);
            let choice = match pos[..] {
                [] => None,
                [c] => Some(b(match &words {
                    Some(words) => {
                        let w = atom(c, "an option of the vote")?;
                        let i = words.iter().position(|o| o == w).ok_or_else(|| Error {
                            message: format!("`{w}` isn't an option of the vote: {}", words.join(", ")),
                            span: c.span(),
                        })?;
                        Expr::Int(i as i64)
                    }
                    None => {
                        let (e, t) = expr(c, cx)?;
                        expect(c, t, &[kind], "what the vote is for")?;
                        e
                    }
                })),
                _ => return err(x, SHAPE),
            };
            let by = match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(b(e))
                }
                None => None,
            };
            named.finish(x)?;
            (Expr::VotesFor { votes: b(v), choice, by }, Ty::Int)
        }
        //: (most-voted VOTE)
        //: The objects or players with the most votes, or tied for the most, in a vote for objects or players
        //: (701.38): "each permanent with the most votes or tied for most votes". Yields objects or players.
        "most-voted" => {
            let (v, words, kind) = vote_named(l.get(1), x, cx)?;
            if words.is_some() || l.len() != 2 {
                return err(
                    x,
                    "(most-voted VOTE): of a vote for objects or players (options are compared with `votes`)",
                );
            }
            (Expr::MostVoted(b(v)), if kind == Ty::Player { Ty::Players } else { Ty::Objects })
        }
        //: (cost-opponent OBJECT NAME)
        //: The opponent chosen as the optional cost NAME (`:opponent`) was paid for the spell, or the permanent
        //: it became (702.174a); no player if it wasn't. Yields a player.
        "cost-opponent" => {
            let o = one(cx, &[Ty::Object])?;
            let name =
                l.get(2).ok_or_else(|| Error { message: "(cost-opponent OBJECT NAME)".into(), span: x.span() })?;
            (Expr::CostOpponent(b(o), atom(name, "a cost name")?.to_string()), Ty::Player)
        }
        //: (times-paid OBJECT NAME)
        //: How many times the optional cost NAME (`:repeatable`) was paid for the spell, or the spell the permanent
        //: was (702.157a); 0 if it wasn't. Yields a number.
        "times-paid" => {
            let o = one(cx, &[Ty::Object])?;
            let name = l.get(2).ok_or_else(|| Error { message: "(times-paid OBJECT NAME)".into(), span: x.span() })?;
            (Expr::TimesPaid(b(o), atom(name, "a cost name")?.to_string()), Ty::Int)
        }
        //: (remembered-objects OBJECT)
        //: The objects that object remembers (`(remember OBJECTS)` in its `as-enters`, 607.2), each as it last
        //: existed: `(was x PRED)` reads one. None if it remembers none. What a permanent devoured is `(devoured
        //: this)`. Yields objects.
        "remembered-objects" => (Expr::RememberedObjects(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (is-monarch PLAYER)
        //: Whether the player is the monarch (726.1). Yields yes/no.
        "is-monarch" => (Expr::IsMonarch(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        //: (is-day)
        //: Whether it is day (732.1): false while it is neither day nor night, as the game starts. "If it's neither
        //: day nor night" is `(not (or (is-day) (is-night)))`. Yields yes/no.
        "is-day" => (Expr::IsDayNight(false), Ty::Bool),
        //: (is-night)
        //: Whether it is night (732.1); false while it is neither. Yields yes/no.
        "is-night" => (Expr::IsDayNight(true), Ty::Bool),
        //: (mana-cost-of OBJECT)
        //: The object's mana cost (202.1); no value if it has none. Yields a mana cost.
        "mana-cost-of" => (Expr::ManaCostOf(b(one(cx, &[Ty::Object])?)), Ty::Mana),
        //: (mana-times COST N)
        //: The mana cost N times over, as one cost: "[cost] for each age counter" (702.24a). Yields a mana cost.
        "mana-times" => {
            let (m, n) = (l.get(1), l.get(2));
            let (Some(m), Some(n)) = (m, n) else { return err(x, "(mana-times COST N)") };
            let (me, mt) = expr(m, cx)?;
            expect(m, mt, &[Ty::Mana], "a mana cost")?;
            let (ne, nt) = expr(n, cx)?;
            expect(n, nt, &[Ty::Int], "a number")?;
            (Expr::ManaTimes(b(me), b(ne)), Ty::Mana)
        }
        //: (can-search PLAYERS)
        //: The players among them who can search libraries (701.23a): those no "can't search" rule applies to.
        //: Yields players.
        "can-search" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(can-search P)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "players")?;
            (Expr::CanSearch(b(e)), Ty::Players)
        }
        //: (defending-player [ATTACKER])
        //: The player the attacker (default: this creature) attacks or was attacking, or who controls the
        //: planeswalker it attacks (506.2, 802.2a). Without an attacker and with this not attacking: the only
        //: defending player, none if there are several; in a spell, which never attacks, it is refused at load.
        //: Yields a player.
        "defending-player" if l.len() > 1 => (Expr::DefendingPlayerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        "defending-player" => (Expr::DefendingPlayer, Ty::Player),
        //: (library-until PLAYER PRED | :total-mana-value N)
        //: The cards of the player's library from the top down to and including the first one matching the
        //: predicate, all of them if none does: "reveal cards until …". Yields objects. `:total-mana-value N`:
        //: instead down to the card that brings their total mana value to N or greater ("exile cards until you
        //: exile cards with total mana value 4 or greater"), all of them if it never does.
        "library-until" if l.get(2).and_then(Sx::atom) == Some(":total-mana-value") => {
            let p = one(cx, &[Ty::Player])?;
            let a = l
                .get(3)
                .ok_or_else(|| Error { message: "(library-until P :total-mana-value N)".into(), span: x.span() })?;
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            (Expr::LibraryUntilTotal(b(p), b(n)), Ty::Objects)
        }
        "library-until" => {
            let p = one(cx, &[Ty::Player])?;
            let q =
                pred(l.get(2).ok_or_else(|| Error { message: "(library-until P PRED)".into(), span: x.span() })?, cx)?;
            (Expr::LibraryUntil(b(p), q), Ty::Objects)
        }
        //: (this-turn PATTERN [:total EXPR])
        //: The number of this turn's events matching the event pattern, written as a trigger's is ("creatures
        //: that died this turn"); the names it binds are local to it. Yields a number. `:total EXPR`: instead,
        //: the sum of EXPR over those events, with the pattern's names bound to each event's objects as the
        //: event found them (608.2i): "the total mana value of other spells you've cast this turn" is
        //: `(this-turn (casts s (not (is this)) :by you) :total (mana-value s))`, a spell's {X} counted as
        //: chosen (202.3e).
        "this-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(this-turn PATTERN)".into(), span: x.span() })?;
            match l.get(2).and_then(Sx::atom) {
                Some(":total") => {
                    let ex = l
                        .get(3)
                        .ok_or_else(|| Error { message: "(this-turn PATTERN :total EXPR)".into(), span: x.span() })?;
                    let (p, e) = cx.scoped(|cx| {
                        let p = pattern(pat, cx)?;
                        pattern_used(pat, &p, PatternUse::Count)?;
                        let (e, t) = expr(ex, cx)?;
                        expect(ex, t, &[Ty::Int], "a number")?;
                        Ok((p, e))
                    })?;
                    (Expr::ThisTurnTotal(Box::new(p), Box::new(e)), Ty::Int)
                }
                Some(o) => return err(x, format!("(this-turn PATTERN [:total EXPR]): unknown option {o}")),
                None => {
                    let p = cx.scoped(|cx| pattern(pat, cx))?;
                    pattern_used(pat, &p, PatternUse::Count)?;
                    (Expr::ThisTurn(Box::new(p)), Ty::Int)
                }
            }
        }
        //: (this-game PATTERN)
        //: The number of this game's events matching the event pattern, from its first turn ("you've cast
        //: another spell named … this game"); the names it binds are local to it. Yields a number.
        "this-game" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(this-game PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            pattern_used(pat, &p, PatternUse::Count)?;
            (Expr::ThisGame(Box::new(p)), Ty::Int)
        }
        //: (last-turn PATTERN)
        //: The number of the previous turn's events matching the event pattern; the names it binds are local to
        //: it. Yields a number. On the first turn there is no previous turn: a comparison with it is false.
        "last-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(last-turn PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            pattern_used(pat, &p, PatternUse::Count)?;
            (Expr::LastTurn(Box::new(p)), Ty::Int)
        }
        //: (attack-target ATTACKER)
        //: What the attacking creature attacks: a player, or the planeswalker it attacks (508.1b); of a set, what
        //: its first attacking creature attacks. Yields a player or an object.
        "attack-target" => (Expr::AttackTarget(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Target),
        //: (paid-with SPELL)
        //: The objects the alternative cost the spell was cast with was paid with (the creature returned, the
        //: cards exiled), as they were then (118.9, 601.2h); on the permanent the spell became too. None if it
        //: wasn't cast with one. `(attack-target (paid-with this))` is what the returned creature attacked.
        //: Yields objects.
        "paid-with" => (Expr::PaidWith(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (used-to-craft PERMANENT)
        //: "The exiled cards used to craft it" (702.167c): the cards in exile that were exiled to pay the cost of
        //: the craft ability that put the permanent onto the battlefield (`(keyword craft …)`), the same objects
        //: while they stay in exile; an exiled token, gone from exile (111.7), is none of them. None for a
        //: permanent that wasn't crafted, or once it leaves the battlefield (400.7). Yields objects.
        "used-to-craft" => (Expr::UsedToCraft(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (mana-potential PLAYER)
        //: An upper bound on the mana the player could have now: their mana pool (106.4) plus one activation of
        //: each mana ability they can activate. The maximum of a "you may pay {X}" choice. Yields a number.
        "mana-potential" => (Expr::ManaPotential(b(one(cx, &[Ty::Player])?)), Ty::Int),
        //: (during STEP)
        //: Whether the current step or main phase is the named one (500.1). Yields yes/no.
        "during" => {
            let st = l.get(1).ok_or_else(|| Error { message: "(during STEP)".into(), span: x.span() })?;
            (Expr::During(step_named(st)?), Ty::Bool)
        }
        //: (life-gained-this-turn PLAYERS)
        //: The total life those players gained this turn (119.3). Yields a number.
        "life-gained-this-turn" => (Expr::LifeThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?), true), Ty::Int),
        //: (life-lost-this-turn PLAYERS)
        //: The total life those players lost this turn (119.3), damage dealt to them included (120.3a). Yields a
        //: number.
        "life-lost-this-turn" => (Expr::LifeThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?), false), Ty::Int),
        //: (dealt-damage-this-turn PLAYERS)
        //: Whether any of those players was dealt damage this turn (bloodthirst, 702.54a). Yields yes/no.
        "dealt-damage-this-turn" => (Expr::DealtDamageThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Bool),
        //: (players-or OBJECTS [PLAYERS])
        //: A set of targets to choose from: any player (of PLAYERS), or one of the objects ("any target", 115.4;
        //: "target player or planeswalker"; "target opponent or …" with `(opponents)`). Yields targets. Only a
        //: `target` slot's set: anywhere else its players would be dropped, and it is refused.
        "players-or" => {
            // 115.4: only a target slot reads the players; as a value they would be dropped.
            if !cx.target_set {
                return err(x, "`players-or` is a set of targets: only a `target` slot reads its players (115.4)");
            }
            let a = l.get(1).ok_or_else(|| Error { message: "(players-or OBJECTS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Objects], "objects")?;
            if let Some(p) = l.get(2) {
                let (players, t) = expr(p, cx)?;
                expect(p, t, &[Ty::Player, Ty::Players], "players")?;
                return Ok((Expr::PlayersAmongOr { players: b(players), objects: b(e) }, Ty::Targets));
            }
            (Expr::PlayersOrObjects { players: true, objects: b(e) }, Ty::Targets)
        }
        //: (commanders-of PLAYERS)
        //: Those players' commanders, in whatever zone they are (903.3e). Yields objects.
        "commanders-of" => (Expr::CommandersOf(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Objects),
        //: (commander-casts PLAYERS-OR-OBJECTS)
        //: How many times those players have cast their commanders from the command zone this game (903.8), or,
        //: given commanders, how many times those have been cast from it (702.124d). Yields a number.
        "commander-casts" => {
            (Expr::CommanderCasts(b(one(cx, &[Ty::Player, Ty::Players, Ty::Object, Ty::Objects])?)), Ty::Int)
        }
        //: (top-of-library PLAYER N)
        //: The top N cards of the player's library, top first; fewer if it has fewer. Yields objects.
        "top-of-library" => {
            let (p, pt) = expr(&l[1], cx)?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) =
                expr(l.get(2).ok_or_else(|| Error { message: "(top-of-library P N)".into(), span: x.span() })?, cx)?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            (Expr::TopOfLibrary(b(p), b(n)), Ty::Objects)
        }
        //: (life-can-change PLAYER)
        //: Whether the player's life total can change: no "life total can't change" rule applies to them. An
        //: exchange involving a life total needs it (119.7, 119.8, 701.12a). Yields yes/no.
        "life-can-change" => (Expr::LifeCanChange(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        //: (life-can-become PLAYER N)
        //: Whether the player's life total can become N: equal to it now, or the life it takes to get
        //: there can be gained (no "can't gain life", 119.7) or lost (no "can't lose life", 119.8),
        //: and their life total can change. An exchange of life totals needs it for both players
        //: (701.12a, 701.12c, 701.12g). Yields yes/no.
        "life-can-become" => {
            let (p, pt) = expr(
                l.get(1).ok_or_else(|| Error { message: "(life-can-become PLAYER N)".into(), span: x.span() })?,
                cx,
            )?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) = expr(
                l.get(2).ok_or_else(|| Error { message: "(life-can-become PLAYER N)".into(), span: x.span() })?,
                cx,
            )?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            if l.len() > 3 {
                return Err(Error { message: "(life-can-become PLAYER N) takes two arguments".into(), span: x.span() });
            }
            (Expr::LifeCanBecome(b(p), b(n)), Ty::Bool)
        }
        //: (bottom-of-library PLAYER N)
        //: The bottom N cards of the player's library, bottom first; fewer if it has fewer. Yields objects.
        "bottom-of-library" => {
            let (p, pt) = expr(&l[1], cx)?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) =
                expr(l.get(2).ok_or_else(|| Error { message: "(bottom-of-library P N)".into(), span: x.span() })?, cx)?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            (Expr::BottomOfLibrary(b(p), b(n)), Ty::Objects)
        }
        //: (count SET)
        //: The number of objects, players or targets in the set; a single player or object is a set of one
        //: (`(count (when COND q))`: 1 if COND holds for q, else 0). Yields a number.
        "count" => {
            (Expr::Count(b(one(cx, &[Ty::Objects, Ty::Players, Ty::Targets, Ty::Player, Ty::Object])?)), Ty::Int)
        }
        //: (power OBJECT)
        //: The object's power (208.1), as it last existed if it has left (608.2h); 0 if it has none. Yields a
        //: number.
        "power" => (Expr::Power(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (toughness OBJECT)
        //: The object's toughness (208.1), as it last existed if it has left (608.2h); 0 if it has none. Yields a
        //: number.
        "toughness" => (Expr::Toughness(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (mana-value OBJECT)
        //: The object's mana value (202.3), as it last existed if it has left (608.2h). Yields a number.
        "mana-value" => (Expr::ManaValue(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (life PLAYER)
        //: The player's life total. Yields a number.
        "life" => (Expr::Life(b(one(cx, &[Ty::Player])?)), Ty::Int),
        //: (exists X)
        //: Whether a set of objects, players or targets is nonempty, or a single player or object is there (a
        //: target that is still legal, say). Yields yes/no.
        "exists" => {
            (Expr::Exists(b(one(cx, &[Ty::Objects, Ty::Players, Ty::Targets, Ty::Player, Ty::Object])?)), Ty::Bool)
        }
        //: (enchanted)
        //: The object this Aura or Equipment is attached to: "enchanted creature", "equipped creature" (303.4m,
        //: 301.5a); none if it is unattached. Yields an object.
        "enchanted" => (Expr::Enchanted, Ty::Object),
        //: (enchanted-player)
        //: The player this Aura is attached to (303.4b); none if there is none. Yields a player.
        "enchanted-player" => (Expr::EnchantedPlayer, Ty::Player),
        //: (counters OBJECT-OR-PLAYER KIND)
        //: The number of counters of that kind on the object or the player (122.1), on an object that has left
        //: as it last existed (608.2h); the kind `any` counts every kind. Yields a number.
        "counters" => {
            let o = one(cx, &[Ty::Object, Ty::Player])?;
            let k = atom(
                l.get(2).ok_or_else(|| Error { message: "(counters OBJ KIND)".into(), span: x.span() })?,
                "counter kind",
            )?;
            (Expr::Counters(b(o), k.to_string()), Ty::Int)
        }
        //: (new-object OBJECT)
        //: The new object the object became by its last zone change (400.7), in a public zone
        //: (400.7e, 400.7j); none if it has not moved, or into a hidden zone. Yields an object.
        "new-object" => (Expr::NewObject(b(one(cx, &[Ty::Object])?)), Ty::Object),
        //: (holds OBJECT PRED)
        //: Whether the object still exists as that object (400.7) and matches the predicate now. Yields yes/no.
        "holds" => {
            let o = one(cx, &[Ty::Object])?;
            let p = pred(l.get(2).ok_or_else(|| Error { message: "(holds OBJECT PRED)".into(), span: x.span() })?, cx)?;
            (Expr::Holds(b(o), p), Ty::Bool)
        }
        //: (was OBJECT PRED)
        //: Whether the object matches the predicate as it is now or, if it has left, as it last existed (608.2h):
        //: "if the sacrificed creature was legendary". An `in-zone` inside is refused (an object that left is in no
        //: zone): use `holds`. Yields yes/no.
        "was" => {
            let o = one(cx, &[Ty::Object])?;
            let p = pred(l.get(2).ok_or_else(|| Error { message: "(was OBJECT PRED)".into(), span: x.span() })?, cx)?;
            // An object that left is in no zone (400.7): the test would always fail.
            if zoned(&p) {
                return err(
                    x,
                    "in-zone inside was: an object that left is in no zone; ask (holds X (in-zone Z)) about the object \
                     as it is, or (holds (new-object X) (in-zone Z)) about what it became",
                );
            }
            // 702.95b: a pairing isn't part of what is remembered of an object that left.
            if has_pred(&p, &|q| matches!(q, Pred::Paired)) {
                return err(
                    x,
                    "`paired` inside `was`: a pairing isn't remembered once the creature left (702.95b, 608.2h)",
                );
            }
            (Expr::Was(b(o), p), Ty::Bool)
        }
        //: (not COND)
        //: Whether the condition is false. Yields yes/no.
        "not" => (Expr::Not(b(one(cx, &[Ty::Bool])?)), Ty::Bool),
        //: (share TARGETS T)
        //: The part of a divided amount announced for the target T, one of the divided target slot TARGETS
        //: (601.2d). Yields a number.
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
        //: (abilities [activated|triggered] [PRED])
        //: The activated and triggered abilities on the stack (113.1c), or those of one kind, that match
        //: the predicate, topmost first. An ability's controller is the player who put it on the stack
        //: (113.8): "target activated or triggered ability you don't control" is
        //: `(abilities (not (controlled-by you)))`. "Target spell or ability" is
        //: `(union (spells) (abilities))`. Yields objects.
        "abilities" => {
            let (k, rest) = match l.get(1).and_then(|a| a.atom()) {
                Some("activated") => (1, 2),
                Some("triggered") => (2, 2),
                _ => (0, 1),
            };
            if l.len() > rest + 1 {
                return err(x, "(abilities [activated|triggered] [PRED])");
            }
            (Expr::StackAbilities(k, Box::new(pred_opt(l.get(rest), cx)?)), Ty::Objects)
        }
        //: (union OBJECTS…)
        //: The objects of every set, in the order given, each once (an object in several sets is in it once).
        //: Yields objects.
        "union" => {
            let mut parts = Vec::new();
            for a in &l[1..] {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Objects], "objects")?;
                parts.push(e);
            }
            (Expr::Union(parts), Ty::Objects)
        }
        //: (and COND…)
        //: Whether every condition is true. Yields yes/no.
        //: (or COND…)
        //: Whether at least one condition is true. Yields yes/no.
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
    let body = expand(m, args_, at, &mut cx.fresh, cx.prelude)?;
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
    super::signature::check("predicates", x)?;
    if let Some(a) = x.atom() {
        // A keyword's predicate parameter shadows a built-in predicate of the same name (a
        // parameter named `other` once silently meant "other than this").
        if let Some((b, Ty::Pred)) = cx.lookup(a) {
            return Ok(Pred::Param(Box::new(Expr::Var(b))));
        }
        return Ok(match a {
            //: (any)
            //: Atom: matches every object.
            "any" => Pred::Any,
            //: (tapped)
            //: Atom: a tapped permanent (110.5).
            "tapped" => Pred::Tapped,
            //: (face-down)
            //: Atom: a face-down permanent or spell (708.2), read as it last existed for one that left
            //: ("whenever a face-down creature you control dies"). `(not face-down)`: a face-up one.
            "face-down" => Pred::FaceDown,
            //: (prepared)
            //: Atom: a permanent with the prepared designation (723.3a).
            "prepared" => Pred::Prepared,
            //: (paired)
            //: Atom: a creature paired with another by soulbond (702.95b), read on the battlefield now: refused
            //: in `was`, a leaves-the-battlefield pattern and a count.
            "paired" => Pred::Paired,
            //: (saddled)
            //: Atom: a saddled permanent; it stays saddled until end of turn (702.171b).
            "saddled" => Pred::Saddled,
            //: (foretold)
            //: Atom: a foretold card in exile, or a spell that was a foretold card, however it was cast
            //: (702.143c).
            "foretold" => Pred::Foretold,
            //: (plotted)
            //: Atom: a plotted card in exile (702.170a).
            "plotted" => Pred::Plotted,
            //: (warped)
            //: Atom: a warped card in exile (702.185b).
            "warped" => Pred::Warped,
            //: (damaged-this-turn)
            //: Atom: an object that was dealt damage this turn, by any source.
            "damaged-this-turn" => Pred::DamagedThisTurn,
            //: (colorless)
            //: Atom: an object with no color (105.2c).
            "colorless" => Pred::ColorCount(0, 0),
            //: (monocolored)
            //: Atom: an object of exactly one color (105.2a).
            "monocolored" => Pred::ColorCount(1, 1),
            //: (multicolored)
            //: Atom: an object of two or more colors (105.2b).
            "multicolored" => Pred::ColorCount(2, 5),
            //: (phyrexian-mana)
            //: Atom: an object with a Phyrexian mana symbol in its mana cost (107.4f).
            "phyrexian-mana" => Pred::PhyrexianMana,
            //: (token)
            //: Atom: a token (111.1); `(not token)` is "nontoken".
            "token" => Pred::Token,
            //: (transformed)
            //: Atom: a transformed permanent: double-faced, on the battlefield with its back face up (701.27h); one
            //: that left, as it last existed there (608.2h).
            "transformed" => Pred::Transformed,
            //: (untapped)
            //: Atom: an untapped permanent (110.5).
            "untapped" => Pred::Untapped,
            //: (drawn-this-turn)
            //: Atom: a card that was drawn this turn.
            "drawn-this-turn" => Pred::DrawnThisTurn,
            //: (other)
            //: Atom: any object but this one: "another", "other".
            "other" => Pred::Other,
            //: (enchanted)
            //: Atom: an enchanted permanent: an Aura is attached to it (303.4b). An Equipment doesn't count.
            "enchanted" => Pred::Enchanted,
            //: (modified)
            //: Atom: a modified permanent: it has a counter on it, is equipped, or is enchanted by an Aura its
            //: controller controls (700.9).
            "modified" => Pred::Modified,
            //: (unblocked)
            //: Atom: an unblocked creature: attacking, with blockers declared and none declared for it (509.1h).
            "unblocked" => Pred::Unblocked,
            //: (spell)
            //: Atom: a spell: a card or a copy on the stack, not an ability (112.1); one that has left the stack,
            //: as it last existed there (608.2h).
            "spell" => Pred::Spell,
            //: (commander)
            //: Atom: a commander, in any zone: the designation stays with the card (903.3).
            "commander" => Pred::Commander,
            //: (attacking [PLAYERS])
            //: An attacking creature (508.1k). `(attacking PLAYERS)`: one attacking one of those players, not a
            //: planeswalker or battle they control ("each creature that's attacking one of your opponents",
            //: 508.1b); one removed from combat attacks nothing (506.4).
            "attacking" => Pred::Attacking,
            //: (blocking [OBJECTS])
            //: A blocking creature (509.1g). `(blocking OBJECTS)`: one blocking one of those creatures ("the
            //: creature it's blocking" is `(permanents (blocked-by this))`).
            "blocking" => Pred::Blocking,
            //: (equipped)
            //: Atom: an equipped permanent: an Equipment is attached to it (301.5a). An Aura doesn't count.
            "equipped" => Pred::Equipped,
            //: (x-in-mana-cost)
            //: Atom: an object with {X} in its mana cost (107.3, 202.1); a spell's X chosen as cast doesn't change
            //: that.
            "x-in-mana-cost" => Pred::XInManaCost,
            //: (creature)
            //: Atom: an object with the card type creature (205.2a).
            //: (land)
            //: Atom: an object with the card type land (205.2a).
            //: (artifact)
            //: Atom: an object with the card type artifact (205.2a).
            //: (enchantment)
            //: Atom: an object with the card type enchantment (205.2a).
            //: (instant)
            //: Atom: an object with the card type instant (205.2a).
            //: (sorcery)
            //: Atom: an object with the card type sorcery (205.2a).
            //: (planeswalker)
            //: Atom: an object with the card type planeswalker (205.2a).
            //: (battle)
            //: Atom: an object with the card type battle (205.2a).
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
        //: (type TYPE)
        //: An object with that card type (205.2a); the long form of the type atoms, for any card type.
        "type" => Pred::Type(
            CardType::parse(atom(arg(1)?, "type")?)
                .ok_or_else(|| Error { message: "unknown card type".into(), span: x.span() })?,
        ),
        //: (supertype SUPERTYPE)
        //: An object with that supertype: basic, legendary, ongoing, snow or world (205.4a).
        "supertype" => Pred::Supertype(
            Supertype::parse(atom(arg(1)?, "supertype")?)
                .ok_or_else(|| Error { message: "unknown supertype".into(), span: x.span() })?,
        ),
        //: (subtype SUBTYPE)
        //: An object with that subtype (205.3a): a creature type, a land type, Aura, Equipment, …
        "subtype" => Pred::Subtype(atom(arg(1)?, "subtype")?.to_lowercase()),
        //: (attached-to OBJECTS-OR-PLAYERS)
        //: An Aura, Equipment or Fortification attached to the object, to any of the set, or to one of the
        //: players (301.5a, 303.4b); to an object that has left, what was attached to it then, and an attachment
        //: that has left, what it was attached to then (608.2h).
        "attached-to" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], "objects or players")?;
            Pred::AttachedTo(b(e))
        }
        //: (came-under-control-since-last-upkeep PLAYER)
        //: A permanent that came under the player's control since the beginning of their last upkeep (702.30a,
        //: echo): it entered, or its control changed to them, after that upkeep began. Read in the player's
        //: upkeep, "last" is the previous one; with no earlier upkeep of theirs, every permanent they control.
        "came-under-control-since-last-upkeep" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Player], "a player")?;
            Pred::ControlSinceLastUpkeep(b(e))
        }
        //: (controlled-by PLAYERS)
        //: An object controlled by the player, or by one of the players (110.2).
        //: (owned-by PLAYERS)
        //: An object owned by the player, or by one of the players (108.3).
        "controlled-by" | "owned-by" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Player, Ty::Players], "players")?;
            if head == "controlled-by" { Pred::ControlledBy(b(e)) } else { Pred::OwnedBy(b(e)) }
        }
        //: (is OBJECTS)
        //: That very object, or any object of the set: `(is this)`, `(is t)`.
        //: (same-name-as OBJECT)
        //: An object with a name in common with the object, or with one of the set (201.2a), read as it last
        //: existed if it has left.
        "is" | "same-name-as" => {
            let (e, t) = expr(arg(1)?, cx)?;
            // `is` tests membership: one object, or any of a set.
            expect(arg(1)?, t, &[Ty::Object, Ty::Target, Ty::Objects, Ty::Targets], "an object or a set")?;
            if head == "is" { Pred::Is(b(e)) } else { Pred::SameNameAs(b(e)) }
        }
        //: (power OP N)
        //: An object whose power compares so to N (OP: `<` `<=` `=` `>=` `>`); never one without a power (208.1).
        //: In N, `it` is the object being checked, so "toughness greater than its power" is `(toughness > (power
        //: it))`; inside the modifications of an `affect`, `it` is the affected object there too (skulk).
        //: (toughness OP N)
        //: An object whose toughness compares so to N, `it` as in `power`; never one without a toughness (208.1).
        //: (mana-value OP N | even | odd)
        //: An object whose mana value compares so to N (202.3), `it` as in `power`; `even` or `odd`: whose mana value is even (zero
        //: is) or odd.
        "power" | "toughness" | "mana-value" => {
            // 202.3: "an even mana value" (zero is even), "an odd mana value".
            if head == "mana-value" && l.len() == 2 {
                return Ok(match atom(arg(1)?, "even or odd")? {
                    "even" => Pred::ManaValueEven(true),
                    "odd" => Pred::ManaValueEven(false),
                    _ => return err(x, "(mana-value OP N | even | odd)"),
                });
            }
            let op = cmp(atom(arg(1)?, "comparison")?);
            // `it` in the number is the object being checked, where it isn't an `affect`'s already (the kernel
            // reads it by the same rule).
            let saved = cx.it;
            cx.it = saved.or(Some(Ty::Object));
            let n = expr(arg(2)?, cx);
            cx.it = saved;
            let (e, t) = n?;
            expect(arg(2)?, t, &[Ty::Int], "a number")?;
            match head {
                "power" => Pred::Power(op, b(e)),
                "toughness" => Pred::Toughness(op, b(e)),
                _ => Pred::ManaValue(op, b(e)),
            }
        }
        "attacking" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Player, Ty::Players], "players")?;
            Pred::AttackingPlayers(b(e))
        }
        //: (blocked-by OBJECTS)
        //: A creature blocked by one of those creatures (509.1g-h): "blocking or blocked by a Goblin" is `(or
        //: (blocking G) (blocked-by G))`.
        "blocking" | "blocked-by" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects, Ty::Target, Ty::Targets], "objects")?;
            if head == "blocking" { Pred::BlockingAny(b(e)) } else { Pred::BlockedBy(b(e)) }
        }
        //: (and PRED…)
        //: An object matching every predicate.
        //: (or PRED…)
        //: An object matching at least one predicate.
        "and" | "or" => {
            let parts = l[1..].iter().map(|p| pred(p, cx)).collect::<Result<Vec<_>, _>>()?;
            if head == "and" { Pred::And(parts) } else { Pred::Or(parts) }
        }
        //: (not PRED)
        //: An object that doesn't match the predicate: `(not token)`, `(not creature)`.
        "not" => Pred::Not(Box::new(pred(arg(1)?, cx)?)),
        //: (counters KIND OP N)
        //: An object whose number of counters of that kind compares so to N (122.1); the kind `any` counts every
        //: kind.
        "counters" => {
            let k = atom(arg(1)?, "counter kind")?.to_string();
            let op = cmp(atom(arg(2)?, "comparison")?);
            let (e, t) = expr(arg(3)?, cx)?;
            expect(arg(3)?, t, &[Ty::Int], "a number")?;
            Pred::Counters(k, op, b(e))
        }
        //: (has KEYWORD)
        //: An object with that keyword ability, a keyword the prelude defines: `(has flying)`.
        "has" => {
            let k = atom(arg(1)?, "keyword")?;
            if !cx.prelude.is_keyword(k) {
                return err(x, format!("unknown keyword `{k}`"));
            }
            Pred::Has(k.to_string())
        }
        //: (arrived-this-turn [:from ZONE] [:discarded])
        //: An object put this turn into the zone it is in (a token created this turn included): "a card put into
        //: your graveyard from the battlefield this turn". `:from` asks that it came from that zone;
        //: `:discarded`, that it was discarded (701.9a).
        "arrived-this-turn" => {
            let (pos, named) = args(&l[1..], &["discarded"]);
            if !pos.is_empty() {
                return err(x, "(arrived-this-turn [:from ZONE] [:discarded])");
            }
            let from = named.get("from").copied().flatten().map(zone).transpose()?;
            Pred::ArrivedThisTurn { from, discarded: named.contains_key("discarded") }
        }
        //: (color COLOR)
        //: An object of that color (105.2); it may be of other colors too.
        "color" => Pred::Color(colors(&l[1..2])?[0]),
        //: (name "Card Name")
        //: An object with that name (201.2a).
        "name" => match l.get(1) {
            Some(Sx::Str(n, _)) => Pred::NameIs(n.clone()),
            _ => return err(x, "(name \"Card Name\")"),
        },
        //: (targets PRED)
        //: A spell or ability with a target that is an object matching the predicate, as that object is now
        //: (115.9b); a spell or ability that has left the stack, by its targets then (608.2h).
        "targets" => Pred::Targets(Box::new(pred(arg(1)?, cx)?)),
        //: (targets-player PLAYERS)
        //: A spell or ability with a target that is one of those players, still in the game (115.9b): "target
        //: spell that targets you"; one that has left the stack, by its targets then (608.2h).
        "targets-player" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Player, Ty::Players], "players")?;
            Pred::TargetsPlayer(b(e))
        }
        //: (targets-only PRED)
        //: A spell or ability whose targets are one single object, however many times it targets it, and that
        //: object matches the predicate (115.9c); one that has left the stack, by its targets then (608.2h).
        "targets-only" => Pred::TargetsOnly(Box::new(pred(arg(1)?, cx)?)),
        //: (as-spell PRED)
        //: A card that could be cast as a spell matching the predicate: the card itself, its Adventure, a modal
        //: double-faced card's back face, a half of a split card, its prototype (601.3e; no land). For choosing a
        //: card to `play-free` with `:as-spell`.
        "as-spell" => Pred::AsSpell(Box::new(pred(arg(1)?, cx)?)),
        //: (could-target SPELL)
        //: An object the spell on the stack could target: a legal choice for one of its targets (115.1).
        "could-target" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object], "a spell")?;
            Pred::CouldTarget(b(e))
        }
        //: (shares-type-with OBJECTS)
        //: An object that has a card type in common with the object, or with one of the set (205.2a).
        "shares-type-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects], "objects")?;
            Pred::SharesTypeWith(b(e))
        }
        //: (shares-creature-type-with OBJECTS)
        //: An object that has a creature type in common with the object, or with one of the set (205.3m).
        "shares-creature-type-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects], "objects")?;
            Pred::SharesCreatureTypeWith(b(e))
        }
        //: (shares-color-with OBJECT)
        //: An object that has a color in common with the object (105.2; intimidate, 702.13b).
        "shares-color-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object], "an object")?;
            Pred::SharesColorWith(b(e))
        }
        //: (type-value V)
        //: An object with the permanent type a choice stored in V (110.4): `choose-permanent-type` yields it.
        "type-value" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Int], "a chosen type")?;
            Pred::TypeValue(b(e))
        }
        //: (subtype-value V)
        //: An object with the creature type a choice stored in V (205.3m): `choose-creature-type`, `(chosen)`.
        //: (dealt-damage-by OBJECT)
        //: An object that was dealt damage this turn by the object (one object; V of `subtype-value` is a number).
        "subtype-value" | "dealt-damage-by" => {
            let a = arg(1)?;
            let (e, t) = expr(a, cx)?;
            // A choice of creature type is a number; the damage source one object.
            if head == "subtype-value" {
                expect(a, t, &[Ty::Int], "a chosen creature type")?;
                Pred::SubtypeValue(b(e))
            } else {
                expect(a, t, &[Ty::Object], "an object")?;
                Pred::DealtDamageBy(b(e))
            }
        }
        //: (in-zone ZONE)
        //: An object that is in that zone now (400.1).
        "in-zone" => Pred::InZone(zone(arg(1)?)?),
        //: (designated DESIGNATION)
        //: A permanent with that designation (701.37b: monstrous), given by `designate`.
        "designated" => Pred::Designated(atom(arg(1)?, "a designation")?.to_string()),
        //: (cast-via COST-NAME)
        //: A spell cast by paying the alternative cost of that name (118.9) or the optional cost of that name, or
        //: the permanent it became: `(cast-via evoke)`.
        "cast-via" => Pred::CastVia(atom(arg(1)?, "a cost name")?.to_string()),
        //: (cast-from ZONE)
        //: A spell that was cast from that zone (601.2a): "if you cast it from your hand". A copy that wasn't
        //: cast matches none.
        "cast-from" => Pred::CastFrom(zone(arg(1)?)?),
        //: (mana-cost-is MANA)
        //: Its mana cost is exactly MANA (202.1a), not only its mana value; what has no mana cost (a land) doesn't
        //: match `{0}`.
        "mana-cost-is" => Pred::ManaCostIs(Box::new(mana(arg(1)?)?)),
        //: (color-is V)
        //: An object of the color a choice stored in V (105.1): `choose-color`, `(chosen)`.
        //: (named V)
        //: An object with the card name a choice stored in V (201.4), one name in common being enough (201.2a):
        //: `choose-card-name`, `(chosen)`.
        "color-is" | "named" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Int], "a value")?;
            if head == "color-is" { Pred::ColorIs(b(e)) } else { Pred::Named(b(e)) }
        }
        other => return err(x, format!("unknown predicate `{other}`")),
    })
}

/// 701.38: the vote `x` names (bound by `(as v (vote …))`): its binding as an expression, its options in
/// words if it has them, and what a vote is for.
fn vote_named(x: Option<&Sx>, at: &Sx, cx: &mut Cx) -> Result<(Expr, Option<Vec<String>>, Ty), Error> {
    let x = x.ok_or_else(|| Error { message: "a vote, bound by (as v (vote …))".into(), span: at.span() })?;
    let (e, t) = expr(x, cx)?;
    let found = match &e {
        Expr::Var(b) if t == Ty::Votes => cx.votes.iter().find(|(v, ..)| v == b).cloned(),
        _ => None,
    };
    let (_, words, kind) =
        found.ok_or_else(|| Error { message: "a vote, bound by (as v (vote …))".into(), span: x.span() })?;
    Ok((e, words, kind))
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

/// 106.3: what mana's source is remembered by: only its types, supertypes and subtypes can be asked.
pub(super) fn source_pred(x: &Sx, p: Pred) -> Result<Pred, Error> {
    fn ok(p: &Pred) -> bool {
        match p {
            Pred::Any | Pred::Type(_) | Pred::Supertype(_) | Pred::Subtype(_) => true,
            Pred::Not(q) => ok(q),
            Pred::And(ps) | Pred::Or(ps) => ps.iter().all(ok),
            _ => false,
        }
    }
    if ok(&p) { Ok(p) } else { err(x, "a mana source's types, supertypes and subtypes (nothing else is kept)") }
}
