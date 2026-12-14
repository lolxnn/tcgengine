//! Predicates (arch: language.ir.families): conditions on objects and players.

use super::*;

/// Whether a predicate asks for a zone.
pub(super) fn zoned(p: &Pred) -> bool {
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
/// arch: language.ir.families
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
