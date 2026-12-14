//! Verbs (arch: language.ir.families): Zones: moving objects, and what an entering permanent is given (400, 614.1c).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_zones(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (move OBJECTS :to ZONE [:position top|bottom|N] [:under P] [:tapped] [:attacking] [:attacks TARGET]
        //:   [:transformed] [:attached-to X] [:with-counters KIND N] [:is (MOD…)] [:face-down] [:cause exile])
        //: Every zone change (400.7). Onto the battlefield: under the control of `:under P`, by default you, the
        //: player the effect instructs to put it there (110.2a, 608.2c); `:under owner`: each object under its
        //: own owner's control ("under its owner's control", "under their owners' control", also "each player
        //: puts their own cards"), one object or a set, all at once; tapped (110.5b), attacking (508.4; `:attacking` and
        //: `:attacks` put it there tapped too), back face up (712.11a), an Aura attached to X (303.4f), with counters (122.6); into exile with counters too
        //: (702.62a), face down (406.3: known to those who knew the card; foretell, 702.143a). Into a library,
        //: `:position N` is Nth from the top, or the bottom if it has fewer than N - 1 cards (401; "third from the
        //: top"): no other card moves (400.5). With `:position top|bottom`, two or more cards going to one library
        //: are arranged by its owner (401.4), unless OBJECTS is the name of an ordered choice (`choose …
        //: :in-order`, `choose-random`), whose order they keep; without `:position` (the cards of a library about
        //: to be shuffled, or of an ordered choice) nobody is asked. `:position` is only for a library, and
        //: `:tapped`, `:under` and
        //: `:transformed` only for the battlefield: elsewhere they are refused. `:cause exile`: the move is an
        //: exile (701.13a), the cause the `exile` verb gives it. `as` binds the objects they became.
        //: `:is (MOD…)`, onto the battlefield: what the text says the permanent "is" or "has" ("It's a black
        //: Zombie in addition to its other colors and types", "It has flying"), true as it enters, so what looks at it
        //: entering sees it (611.2e), and for as long as it stays. What it "becomes" or "gains" comes after it has
        //: entered: an `(effect …)` on what `as` binds. Only modifications of characteristics (613.1) are allowed.
        //: `:face-down` onto the battlefield: turned face down before it enters (708.3), a 2/2 creature (708.2a), or
        //: with `:is`, exactly what the effect lists, its copiable values (708.2): `set-types` (required),
        //: `set-subtypes`, `set-colors` and `set-base-pt` with numbers, nothing else. It isn't manifested: only a
        //: morph or disguise cost turns it face up (708.7).
        "move" => {
            let to = zone(
                named
                    .get("to")
                    .copied()
                    .flatten()
                    .ok_or_else(|| Error { message: "(move OBJECTS :to ZONE …)".into(), span: x.span() })?,
            )?;
            // 400.3, 110.5: options of a destination are refused elsewhere (they would do nothing).
            for (opt, zone_ok, rule) in [
                ("position", to == ZoneName::Library, "401.4"),
                ("tapped", to == ZoneName::Battlefield, "110.5b"),
                ("under", to == ZoneName::Battlefield, "110.2a"),
                ("transformed", to == ZoneName::Battlefield, "712.11a"),
            ] {
                if named.contains_key(opt) && !zone_ok {
                    return err(x, format!(":{opt} doesn't apply to that destination ({rule})"));
                }
            }
            // An unknown position is an error, not "top" (a macro binding named like the value
            // once turned `:position bottom` into top silently).
            let place = match named.get("position").copied().flatten() {
                None => Place::Top,
                Some(v) => match v.atom() {
                    Some("top") => Place::Top,
                    Some("bottom") => Place::Bottom,
                    Some(n) if to == ZoneName::Library && n.parse::<u8>().is_ok_and(|n| n >= 2) => {
                        Place::FromTop(n.parse().unwrap_or(2))
                    }
                    _ => return err(v, ":position top, bottom, or N >= 2 (Nth from the top of a library)"),
                },
            };
            // 110.2a: onto the battlefield under the control of the player the effect instructs to put
            // it there: with no `:under`, the ability's controller (`you`). The kernel's own default (the
            // owner) is for rule-driven moves (610.3c), not for a card's move; `:under owner` asks for it
            // ("under its owner's control"): each object under its own owner, the IR's `None`.
            let under = match named.get("under").copied().flatten() {
                Some(p) if p.atom() == Some("owner") => None,
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None if to == ZoneName::Battlefield => Some(Expr::You),
                None => None,
            };
            let cause = match named.get("cause").copied().flatten() {
                None => MoveCause::Effect,
                Some(c) if c.atom() == Some("exile") => MoveCause::Exile,
                Some(c) => return err(c, ":cause exile (701.13: the move is an exile)"),
            };
            // (move X :to battlefield :attacks TARGET): attacking that player or planeswalker.
            let attacks = attacks_opt(named, cx)?;
            let attacking = named.contains_key("attacking") || attacks.is_some();
            if attacking && to != ZoneName::Battlefield {
                return err(x, ":attacking is for a move onto the battlefield (508.4)");
            }
            // 303.4f: (move AURA :to battlefield :attached-to X), X an object or a player.
            let attached_to = match named.get("attached-to").copied().flatten() {
                Some(a) => {
                    if to != ZoneName::Battlefield {
                        return err(a, ":attached-to is for a move onto the battlefield (303.4f)");
                    }
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object, Ty::Objects, Ty::Player], "an object or a player")?;
                    Some(e)
                }
                None => None,
            };
            // 122.6: (move X :to battlefield :with-counters KIND N); 702.62a: exiled with counters.
            let with_counters = match named.get("with-counters").copied().flatten() {
                Some(k) => {
                    if !matches!(to, ZoneName::Battlefield | ZoneName::Exile) {
                        return err(
                            k,
                            ":with-counters is for a move onto the battlefield (122.6) or into exile (702.62a)",
                        );
                    }
                    super::counter_kind_supported(k)?;
                    let n = pos.get(1).ok_or_else(|| Error {
                        message: "(move X :to battlefield :with-counters KIND N)".into(),
                        span: x.span(),
                    })?;
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    Some((atom(k, "counter kind")?.to_string(), e))
                }
                None => None,
            };
            let objs = objs(0, cx)?;
            // 401.4: cards put at the top or bottom of a library together are arranged by their owner,
            // unless their order was chosen already (an ordered choice, or a random one). A move with
            // no `:position` is one into a library that is then shuffled (or of an ordered choice).
            let chosen = match &objs {
                Expr::Var(b) => cx.ordered.contains(b),
                _ => false,
            };
            let order = to == ZoneName::Library
                && named.contains_key("position")
                && matches!(place, Place::Top | Place::Bottom)
                && !chosen;
            let face_down = named.contains_key("face-down");
            if face_down && !matches!(to, ZoneName::Exile | ZoneName::Battlefield) {
                return err(x, ":face-down is for a move into exile (406.3) or onto the battlefield (708.3)");
            }
            if face_down && to == ZoneName::Battlefield && named.contains_key("transformed") {
                return err(x, "a permanent enters face down or transformed, not both (708.2a, 712.11a)");
            }
            let (mut is, mut down_as) = (Vec::new(), None);
            if named.contains_key("is") {
                let m =
                    named.get("is").copied().flatten().filter(|m| m.head().is_none()).ok_or_else(|| Error {
                        message: "(move X :to battlefield :is (MOD…))".into(),
                        span: x.span(),
                    })?;
                let mods = list(m, "(MOD…)")?;
                if to != ZoneName::Battlefield || mods.is_empty() {
                    return err(m, ":is (MOD…) is for a move onto the battlefield (611.2e)");
                }
                if face_down {
                    down_as = Some(Box::new(listed(m, mods, cx)?));
                } else {
                    is.push(entering_as(mods, cx)?);
                }
            }
            Verb::Move {
                objs,
                to,
                place,
                tapped: named.contains_key("tapped") || attacking,
                under,
                cause,
                attacking,
                attacks,
                transformed: named.contains_key("transformed"),
                attached_to,
                with_counters,
                face_down,
                order,
                is,
                down_as,
            }
        }
        //: (destroy OBJECTS [:no-regenerate])
        //: Destroy them (701.8a); `:no-regenerate` is "can't be regenerated" (701.19c).
        "destroy" => Verb::Destroy { objs: objs(0, cx)?, regenerate: !named.contains_key("no-regenerate") },
        //: (exile-until OBJECTS)
        //: Exile them until this object leaves the battlefield; they return then, each to the zone it was
        //: exiled from (610.3). Not in a spell, which is never on the battlefield (refused at load).
        "exile-until" => Verb::ExileUntil(objs(0, cx)?),
        //: (reveal OBJECTS)
        //: Reveal them to every player (701.20a).
        "reveal" => Verb::Reveal(objs(0, cx)?),
        //: (look-at P OBJECTS)
        //: The player looks at them (701.20e).
        "look-at" => Verb::LookAt { who: typed(0, &[Ty::Player], cx)?, objs: objs(1, cx)? },
        //: (sacrifice OBJECTS)
        //: Their controller sacrifices them (701.21a).
        "sacrifice" => Verb::Sacrifice(objs(0, cx)?),
        //: (discard CARDS)
        //: Their owner discards them (701.9a).
        "discard" => Verb::Discard(objs(0, cx)?),
        //: (draw P N)
        //: The player draws N cards (121.1).
        "draw" => Verb::Draw { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        //: (exile-linked OBJECTS [:face-down])
        //: Exile them, linked to this object's other abilities, which read them with `(linked)` (607.1);
        //: `:face-down` exiles them face down (406.3).
        "exile-linked" => Verb::ExileLinked { objs: objs(0, cx)?, face_down: named.contains_key("face-down") },
        //: (shuffle P)
        //: The player shuffles their library (701.24a).
        "shuffle" => Verb::Shuffle(typed(0, &[Ty::Player], cx)?),
        //: (enter-tapped)
        //: Inside `as-enters`: the permanent enters tapped ("As this land enters, you may pay 2 life. If you
        //: don't, it enters tapped", 614.1c, 614.12a).
        "enter-tapped" if cx.as_enters => Verb::EnterTapped,
        "enter-tapped" => return err(x, "(enter-tapped) is for `as-enters` (614.12a)"),
        //: (enter-with-counters KIND N)
        //: Inside `as-enters`: the permanent enters with N counters of that kind (614.1c, 122.6), N computed from
        //: what the statements before it did: "this permanent enters with a +1/+1 counter on it for each creature
        //: sacrificed this way" (702.82a). A number that needs no choice as it enters is `(modify (with-counters
        //: KIND N))`. `(as r (enter-with-counters …))` binds whether the counters will be put: false on a permanent
        //: that can't have them (122.1; riot: "if you don't, it gains haste" then gives haste, its rulings).
        "enter-with-counters" if cx.as_enters => {
            let k =
                pos.first().ok_or_else(|| Error { message: "(enter-with-counters KIND N)".into(), span: x.span() })?;
            super::counter_kind_supported(k)?;
            Verb::EnterWithCounters(atom(k, "counter kind")?.to_string(), typed(1, &[Ty::Int], cx)?)
        }
        "enter-with-counters" => return err(x, "(enter-with-counters KIND N) is for `as-enters` (614.12a)"),
        //: (plot CARDS)
        //: The exiled cards become plotted (702.170a).
        "plot" => Verb::Plot(objs(0, cx)?),
        //: (warp CARDS)
        //: The exiled cards become warped (702.185a-b): from a later turn, their owner may cast each for as long
        //: as it remains exiled, at its normal timing and cost.
        "warp" => Verb::Warp(objs(0, cx)?),
        //: (foretell CARDS)
        //: The exiled cards become foretold (702.143a, 702.143d): from a later turn, their owner may cast each
        //: for its printed foretell cost, as an alternative cost (601.2b, 601.2f-h), at its normal timing.
        "foretell" => Verb::Foretell(objs(0, cx)?),
        _ => return Ok(None),
    }))
}
