//! Expressions (arch: language.ir.families): Objects and sets: which objects, whether they exist, how they were, what they are linked to.

use super::*;

/// The list forms of this subfamily (see `expr`); `None`: not one of them.
pub(super) fn expr_objects(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<(Expr, Ty)>, Error> {
    expr_kit!(head, x, l => one, b);
    Ok(Some(match head {
        //: (emblems PLAYERS "Name")
        //: The players' emblems with that name, in the command zone (114.1). Yields objects.
        "emblems" => {
            let p = one(cx, &[Ty::Player, Ty::Players])?;
            match l.get(2) {
                Some(Sx::Str(n, _)) => (Expr::Emblems(b(p), n.clone()), Ty::Objects),
                _ => return err(x, "(emblems PLAYERS \"Name\")"),
            }
        }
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
        //: (remembered-objects OBJECT)
        //: The objects that object remembers (`(remember OBJECTS)` in its `as-enters`, 607.2), each as it last
        //: existed: `(was x PRED)` reads one. None if it remembers none. What a permanent devoured is `(devoured
        //: this)`. Yields objects.
        "remembered-objects" => (Expr::RememberedObjects(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (can-search PLAYERS)
        //: The players among them who can search libraries (701.23a): those no "can't search" rule applies to.
        //: Yields players.
        "can-search" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(can-search P)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "players")?;
            (Expr::CanSearch(b(e)), Ty::Players)
        }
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
        //: (attack-target ATTACKER)
        //: What the attacking creature attacks: a player, or the planeswalker it attacks (508.1b); of a set, what
        //: its first attacking creature attacks. Yields a player or an object.
        "attack-target" => (Expr::AttackTarget(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Target),
        //: (used-to-craft PERMANENT)
        //: "The exiled cards used to craft it" (702.167c): the cards in exile that were exiled to pay the cost of
        //: the craft ability that put the permanent onto the battlefield (`(keyword craft …)`), the same objects
        //: while they stay in exile; an exiled token, gone from exile (111.7), is none of them. None for a
        //: permanent that wasn't crafted, or once it leaves the battlefield (400.7). Yields objects.
        "used-to-craft" => (Expr::UsedToCraft(b(one(cx, &[Ty::Object])?)), Ty::Objects),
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
        _ => return Ok(None),
    }))
}
