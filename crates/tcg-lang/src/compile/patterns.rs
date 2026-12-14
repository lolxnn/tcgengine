//! Event patterns (arch: language.ir.families): what a triggered ability, a replacement or a count of events
//! looks for.

use super::*;

pub(super) fn head_is(x: &Sx, h: &str) -> bool {
    x.head() == Some(h)
}

//: (PATTERN … [:when COND])
//: Every event pattern takes `:when COND`: a condition judged as the event happens, when the
//: trigger event is checked (603.2), with the pattern's names bound, and never again: the ability
//: triggers if COND holds then, and resolves whether or not it still does. A trigger's `:if` is an
//: intervening "if", checked as the event happens and again on resolution (603.4). "Whenever you
//: attack with this and another legendary creature" is `(attacks _ (is this) :when (exists
//: (permanents (and creature (supertype legendary) attacking other))))`; "during your untap step"
//: is `:when (and (your-turn) (during untap))`. Triggered, delayed triggered abilities and trigger
//: modifiers only: a replacement, a prohibition or a count of past events refuses it.
/// An event pattern (arch: language.ir.families). Names it binds are visible to the rest of the rule. Positional
/// arguments: `(draws [NAME] PLAYERS)`, `(moves NAME [PRED] :from Z :to Z)`,
/// `(dealt-damage [:source (NAME PRED)] [:to-player (NAME PLAYERS)] [:to-object (NAME PRED)] [:amount NAME])`.
pub(super) fn pattern(x: &Sx, cx: &mut Cx) -> Result<EventPattern, Error> {
    let l = list(x, "an event pattern")?;
    super::signature::check("patterns", x)?;
    let head = x.head().unwrap_or("");
    // Flags take no value: one missing here would swallow the next item as its value.
    let (pos, named) = args(
        &l[1..],
        &[
            "untap-step",
            "for-mana",
            "tapped-for-mana",
            "combat",
            "noncombat",
            "resolves",
            "or-planeswalkers",
            "alone",
            "last",
            "effect",
            "except-first-in-draw-step",
            "each-counter",
            "regeneration",
        ],
    );
    let players_kind = |k: EventKind, cx: &mut Cx, amount: bool| -> Result<EventPattern, Error> {
        let mut p = EventPattern::new(k);
        let (name, set) = match pos[..] {
            [n, s] => (Some(n), Some(s)),
            [s] => (None, Some(s)),
            [] => (None, None),
            _ => return err(x, format!("({head} [NAME] PLAYERS)")),
        };
        if let Some(s) = set {
            let (e, t) = expr(s, cx)?;
            expect(s, t, &[Ty::Player, Ty::Players], "players")?;
            p.players = Some(e);
        }
        if let Some(n) = name {
            p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Refused)?);
        }
        if amount && let Some(a) = named.get("amount").copied().flatten() {
            p.amount = Some(cx.bind_name(a, Ty::Int, BindKind::Result, Blank::Refused)?);
        }
        Ok(p)
    };
    let object_kind = |mut p: EventPattern, cx: &mut Cx| -> Result<EventPattern, Error> {
        let name = pos.first().ok_or_else(|| Error { message: format!("({head} NAME [PRED] …)"), span: x.span() })?;
        p.object_pred = match pos.get(1) {
            Some(q) => Some(pred(q, cx)?),
            None => None,
        };
        p.object = Some(cx.bind_name(name, Ty::Object, BindKind::Live, Blank::Allowed)?);
        // Zones are read for zone changes, and :from for a cast (the zone it was cast from);
        // anywhere else they'd be silently ignored, so they're rejected.
        // (`performs` reads its own `:from`, for the zone a card was played from.)
        if let Some(z) = named.get("from").copied().flatten().filter(|_| p.kind != EventKind::KeywordAction) {
            if !matches!(p.kind, EventKind::Move | EventKind::Cast) {
                return err(z, ":from applies to zone changes and casts");
            }
            // A set of zones: `(or Z…)`, "from your library and/or your graveyard"; `(not Z…)`, "from
            // anywhere other than your hand" (601.2a, 603.6).
            match z.head() {
                Some(h @ ("or" | "not")) => {
                    let zs =
                        list(z, "(or ZONE…) | (not ZONE…)")?[1..].iter().map(zone).collect::<Result<Vec<_>, _>>()?;
                    if zs.is_empty() {
                        return err(z, "(or ZONE…) | (not ZONE…)");
                    }
                    // Leaving the battlefield is read as it last existed (603.10a): one zone.
                    if p.kind == EventKind::Move && (h == "not" || zs.contains(&tcg_ir::ZoneName::Battlefield)) {
                        return err(
                            z,
                            "a set of zones on a zone change is `(or ZONE…)` without the battlefield (603.10a)",
                        );
                    }
                    p.from_set = Some(Box::new(if h == "or" {
                        tcg_ir::ZoneSet::AnyOf(zs)
                    } else {
                        tcg_ir::ZoneSet::NoneOf(zs)
                    }));
                }
                _ => p.from = Some(zone(z)?),
            }
        }
        if let Some(z) = named.get("to").copied().flatten() {
            if p.kind != EventKind::Move {
                return err(z, ":to applies to zone changes");
            }
            // A set of zones: `(not graveyard)` after `:from battlefield`, "leaves the battlefield
            // without dying" (700.4); `(or Z…)`. Never the battlefield itself (an entering is one zone).
            match z.head() {
                Some(h @ ("or" | "not")) => {
                    let zs =
                        list(z, "(or ZONE…) | (not ZONE…)")?[1..].iter().map(zone).collect::<Result<Vec<_>, _>>()?;
                    if zs.is_empty() || zs.contains(&tcg_ir::ZoneName::Battlefield) {
                        return err(z, "(or ZONE…) | (not ZONE…), without the battlefield");
                    }
                    p.to_set = Some(Box::new(if h == "or" {
                        tcg_ir::ZoneSet::AnyOf(zs)
                    } else {
                        tcg_ir::ZoneSet::NoneOf(zs)
                    }));
                }
                _ => p.to = Some(zone(z)?),
            }
        }
        Ok(p)
    };
    // `(NAME FILTER)`: NAME is `_` when nothing reads it (the filter alone matters).
    let named_pair = |key: &str, cx: &mut Cx| -> Result<Option<(&Sx, &Sx)>, Error> {
        match named.get(key).copied().flatten() {
            None => Ok(None),
            Some(v) => {
                let vl = list(v, "(NAME FILTER)")?;
                match vl {
                    [n, f] => {
                        atom(n, "name")?;
                        Ok(Some((n, f)))
                    }
                    _ => {
                        let _ = cx;
                        err(v, "(NAME FILTER)")
                    }
                }
            }
        }
    };
    // `:action ACTION` or `:action (or ACTION…)` on `performs` and `acts`.
    let action_names = |p: &mut EventPattern, a: Option<&Sx>, x: &Sx, shape: &str| -> Result<(), Error> {
        let a = a.ok_or_else(|| Error { message: shape.into(), span: x.span() })?;
        let mut names = match a.head() {
            Some("or") => list(a, "(or ACTION…)")?[1..]
                .iter()
                .map(|n| atom(n, "an action").map(str::to_string))
                .collect::<Result<Vec<_>, _>>()?,
            _ => vec![atom(a, "an action")?.to_string()],
        };
        if names.is_empty() {
            return err(a, "(or ACTION…) names at least one action");
        }
        // An option where the action's name should be (`:action :by …`) is a mistake, not a name.
        if names.iter().any(|n| n.starts_with(':')) {
            return err(a, "an action's name, not an option");
        }
        p.action = Some(names.remove(0));
        p.or_actions = names;
        Ok(())
    };
    // `:with (Y PRED)` and `:amount N` on `performs` and `acts`.
    let action_with_amount = |p: &mut EventPattern, cx: &mut Cx| -> Result<(), Error> {
        if let Some((n, f)) = named_pair("with", cx)? {
            p.source_pred = Some(pred(f, cx)?);
            p.source = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
        }
        if let Some(a) = named.get("amount").copied().flatten() {
            p.amount = Some(cx.bind_name(a, Ty::Int, BindKind::Result, Blank::Refused)?);
        }
        Ok(())
    };
    let p = match head {
        //: (draws [[NAME] PLAYERS] [:card (C PRED)] [:except-first-in-draw-step])
        //: A player among PLAYERS (any player if left out) draws a card; NAME is that player. Each card drawn is
        //: an event of its own (121.2). A trigger sees only a draw that took a card; a replacement sees each
        //: draw that would happen (121.6). `:except-first-in-draw-step`: not the first card the player draws in
        //: their own draw step (504.1: that step's draw, or the first of an effect's if one came before it):
        //: "whenever an opponent draws a card except the first one they draw in each of their draw steps".
        //: `:card`: the card drawn matches PRED, bound as C (triggers only; the trigger option `:nth` still counts
        //: every card the player drew: `:nth 1` is "the first card you draw each turn").
        "draws" => {
            let mut p = players_kind(EventKind::Draw, cx, false)?;
            if let Some((n, f)) = named_pair("card", cx)? {
                p.object_pred = Some(pred(f, cx)?);
                p.object = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }
            if named.contains_key("except-first-in-draw-step") {
                p.cause = Some(tcg_ir::PatCause::NotFirstInDrawStep);
            }
            p
        }
        //: (performs NAME [PRED] :action ACTION [:by PLAYERS] [:actor P] [:with (Y PRED)] [:amount N]
        //:   [:from ZONE | (or ZONE…) | (not ZONE…)])
        //: An object matching PRED performs the keyword action ACTION (`connive`: the name a `keyword-action`
        //: statement raises with that object), judged as it last existed (701.50b, 701.50f); NAME is the
        //: object. Triggers only. `:action resolve`: a spell resolves (608.2, after 608.2b's check; 608.3),
        //: performed by the spell, its controller the player: "the first time a spell you control with this
        //: name has resolved this game" is `(= (this-game (performs x (and (same-name-as this)
        //: (controlled-by you)) :action resolve)) 1)` as it resolves. `(or ACTION…)`: any of them. `:by`:
        //: only when the action's player (who scried, played, countered) is among PLAYERS; `:actor` binds that
        //: player as P ("whenever a player plays a land, that player draws a card"). `:with`: the
        //: other object the action involved matches PRED, bound as Y, as it last existed: the creature an
        //: exploit sacrificed (702.110b), the creature an Aura or Equipment became attached to (701.3a), the
        //: card an explore revealed (701.44a), the creature a creature fought (701.14a). `:amount`: the
        //: action's number (a die's result). `:from` (`play` only): the zone the card was played from.
        //: Actions the kernel raises (each where it does the action; the object, then its player):
        //: - `play` (glossary "Play"): a land is played (305.1, 116.2a; the land, its controller) or a spell
        //:   is cast (601.2i; the spell, its caster): "whenever you play a land" is `(performs x land
        //:   :action play :by you)`, "whenever you play a land or cast a spell" `(performs x any :action
        //:   play :by you)`;
        //: - `transform`: a permanent transforms, read as the face it turned to (701.27f: "transforms into
        //:   [a back face]" is `(and (is this) transformed)`);
        //: - `attach`: an Aura, Equipment or Fortification becomes attached to a permanent (701.3a), `:with`
        //:   that permanent;
        //: - `fully-unlock`: the second door of a Room is unlocked (709.5i; the Room, its controller);
        //: - `counter`: a spell or ability is countered (701.6a; the countered one, the controller of the
        //:   spell or ability that countered it);
        //: - `mill` (701.17a, one per card milled; the card where it went), `explore` (701.44b, `:with`
        //:   the revealed card), `fight` (701.14a, each creature, `:with` the other), `exploit`,
        //:   `foretell` (702.143a; the card, its owner), raised by the prelude's definitions.
        "performs" => {
            if pos.len() > 2 {
                return err(x, "(performs NAME [PRED] :action ACTION …)");
            }
            let mut p = object_kind(EventPattern::new(EventKind::KeywordAction), cx)?;
            action_names(&mut p, named.get("action").copied().flatten(), x, "(performs NAME PRED :action ACTION)")?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            if let Some(n) = named.get("actor").copied().flatten() {
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Refused)?);
            }
            if let Some(z) = named.get("from").copied().flatten() {
                if p.action.as_deref() != Some("play") || !p.or_actions.is_empty() {
                    return err(
                        z,
                        "(performs … :from ZONE) reads the zone a card was played from: `:action play` only",
                    );
                }
                match z.head() {
                    Some(h @ ("or" | "not")) => {
                        let zs = list(z, "(or ZONE…) | (not ZONE…)")?[1..]
                            .iter()
                            .map(zone)
                            .collect::<Result<Vec<_>, _>>()?;
                        if zs.is_empty() {
                            return err(z, "(or ZONE…) | (not ZONE…)");
                        }
                        p.from_set = Some(Box::new(if h == "or" {
                            tcg_ir::ZoneSet::AnyOf(zs)
                        } else {
                            tcg_ir::ZoneSet::NoneOf(zs)
                        }));
                    }
                    _ => p.from = Some(zone(z)?),
                }
            }
            action_with_amount(&mut p, cx)?;
            p
        }
        //: (acts [[NAME] PLAYERS] :action ACTION [:with (Y PRED)] [:amount N])
        //: A player among PLAYERS finishes the keyword action ACTION (`scry`, `surveil`: the name a
        //: `keyword-action` statement raises); NAME is that player (701.22d, 701.25d). Triggers only.
        //: `(or ACTION…)`: any of them ("whenever you scry or surveil"). `:with` and `:amount` as on
        //: `performs`. Besides those `performs` lists (their player), the kernel raises for players:
        //: - `roll-die`: a die is rolled (706.1, one event per die), `:amount` its result (706.2);
        //: - `win-flip`, `lose-flip`: the player who flipped a coin wins or loses the flip (705.2);
        //: - `become-monarch`: the player becomes the monarch (726.3);
        //: - `commit-crime`: the player casts a spell, activates an ability or puts a triggered ability on
        //:   the stack that targets an opponent, a permanent, spell or ability an opponent controls, or a
        //:   card in an opponent's graveyard (700.13: once for each spell or ability);
        //: - `waterbend`: the player pays a cost with a `(waterbend N)` part, however they paid it (701.67c);
        //: - `blight`: the player pays a `(blight NAME N)` cost part, `:with` the blighted creature (701.68d; the
        //:   prelude verb raises it too);
        //: - `collect-evidence`: the player pays a `(collect-evidence N)` cost part (701.59c).
        "acts" => {
            let mut p = players_kind(EventKind::KeywordAction, cx, false)?;
            action_names(&mut p, named.get("action").copied().flatten(), x, "(acts NAME PLAYERS :action ACTION)")?;
            action_with_amount(&mut p, cx)?;
            p
        }
        //: (gains-life [[NAME] PLAYERS] [:amount N])
        //: A player among PLAYERS (any player if left out) gains life: NAME is that player, N the life gained in
        //: that one event. Matches as a trigger (119.9) and as a replacement of life that would be gained
        //: (119.10).
        "gains-life" => players_kind(EventKind::LifeGain, cx, true)?,
        //: (loses-life [[NAME] PLAYERS] [:amount N])
        //: A player among PLAYERS (any player if left out) loses life: NAME is that player, N the life lost in
        //: that one event (119.3). Damage dealt to a player is also a loss of that much life (120.3a).
        "loses-life" => players_kind(EventKind::LifeLoss, cx, true)?,
        //: (loses-game [[NAME] PLAYERS])
        //: A player among PLAYERS (any player if left out) loses the game (104.3); NAME is that player. Under
        //: `forbid`, those players can't lose the game.
        "loses-game" => players_kind(EventKind::LoseGame, cx, false)?,
        //: (wins-game [[NAME] PLAYERS])
        //: For `forbid` only: the players among PLAYERS (every player if left out) can't win the game (104.2b,
        //: 101.2). No trigger matches it: a card with a trigger on it is refused.
        "wins-game" => players_kind(EventKind::WinGame, cx, false)?,
        //: (moves NAME [PRED] [:from ZONE | (or ZONE…)] [:to ZONE | (or ZONE…) | (not ZONE…)] [:resolves])
        //: An object matching PRED changes zones (603.6), from and to the zones named (either left out: any
        //: zone); it is bound as NAME. Leaving the battlefield, NAME and PRED are the permanent as it last
        //: existed there (603.10a), and with no `:to` a permanent leaving the game with its owner matches too
        //: (603.6c); from any other zone they are the object it became in the new zone, and so they are from
        //: anywhere, `:to` with no `:from` ("put into a graveyard from anywhere", 603.6c). `:from (or ZONE…)`: from
        //: one of them ("from your library and/or your graveyard"), the battlefield not among them (603.10a:
        //: written alone). `:to (or ZONE…)`/`(not ZONE…)`: to one of them, or to none ("leave the battlefield
        //: without dying" is `:from battlefield :to (not graveyard)`, 700.4). `:resolves`: only a spell put there as the last step of its own
        //: resolution (608.2n). Under `replace`, NAME is the object that would move.
        "moves" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            // 608.2n: (moves NAME PRED :from stack :resolves): put somewhere as it resolves.
            if named.contains_key("resolves") {
                p.cause = Some(PatCause::Resolve);
            }
            p
        }
        //: (enters NAME [PRED] [:from ZONE] [:under (P PLAYERS)])
        //: A permanent matching PRED enters the battlefield (from ZONE, when given); NAME and PRED are the
        //: permanent it became, tokens included (603.6a). Under `replace` it is the object about to enter, with
        //: the characteristics it would have on the battlefield (614.12). `:under`: only under the control of a
        //: player among PLAYERS, bound as P: "that player" of "a land an opponent controls enters", whoever
        //: controls the permanent later (603.10). `:under` isn't usable under `replace` or `forbid`.
        "enters" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            p.to = Some(ZoneName::Battlefield);
            if let Some((n, f)) = named_pair("under", cx)? {
                let (e, t) = expr(f, cx)?;
                expect(f, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?);
            }
            p
        }
        //: (sacrificed NAME [PRED])
        //: A permanent matching PRED is sacrificed, as a cost or by an effect (701.21a). NAME and PRED are the
        //: permanent as it last existed on the battlefield (603.10a), so "you sacrifice" is `(controlled-by
        //: you)` in PRED. Wherever the permanent goes: a sacrifice a replacement effect exiles instead is
        //: still a sacrifice. Not usable under `replace` or `forbid` (the cause isn't checked there).
        "sacrificed" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            // Wherever it goes: a sacrifice a replacement sends to exile is still one (Rest in
            // Peace and It That Betrays; found by XMage).
            (p.from, p.to, p.cause) = (Some(ZoneName::Battlefield), None, Some(PatCause::Sacrifice));
            p
        }
        //: (cycles NAME [PRED])
        //: A card matching PRED is cycled: discarded from a hand to pay a cycling cost (702.29c); NAME is the
        //: card where it ended up. "Cycles or discards" is `discarded` alone, which matches a cycled card once
        //: (702.29d).
        "cycles" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to, p.cause) = (Some(ZoneName::Hand), None, Some(PatCause::Cycle));
            p
        }
        //: (discarded NAME [PRED] [:effect] [:to ZONE])
        //: A card matching PRED is discarded from a hand, by an effect, to pay a cost (cycling included) or down
        //: to the maximum hand size (514.1), wherever it goes (701.9a; a madness card goes to exile, 702.35a).
        //: `:effect`: only a discard an effect causes, "if an effect causes you to discard a card" (Library of
        //: Leng's ruling: not one that pays a cost). `:to`: only when it goes to that zone. NAME is the card in
        //: the zone it went to; under `replace`, the card still in hand.
        "discarded" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            // 701.9a: a discard wherever the card goes (a madness card is exiled instead, 702.35a,
            // and is still discarded: census r3).
            let cause = if named.contains_key("effect") { PatCause::DiscardByEffect } else { PatCause::Discard };
            // (`:to` was read by `object_kind`.)
            (p.from, p.cause) = (Some(ZoneName::Hand), Some(cause));
            p
        }
        //: (dies NAME [PRED])
        //: A permanent matching PRED is put into a graveyard from the battlefield (700.4), creature or not:
        //: "a creature dies" is `(dies x creature)`, "this creature dies" `(dies x (is this))`. NAME and PRED
        //: are the permanent as it last existed on the battlefield (603.10a).
        "dies" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to) = (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard));
            p
        }
        //: (state COND)
        //: A state trigger: the ability triggers as soon as the condition COND is true, and not again while it
        //: is waiting to go on the stack or is on it (603.8). Only a triggered ability's, on the battlefield, with
        //: no trigger option; it binds nothing.
        "state" => {
            let c = pos.first().ok_or_else(|| Error { message: "(state COND)".into(), span: x.span() })?;
            let (e, t) = expr(c, cx)?;
            expect(c, t, &[Ty::Bool], "a condition")?;
            let mut p = EventPattern::new(EventKind::State);
            p.state = Some(e);
            p
        }
        //: (step-begins STEP [:of PLAYERS] [:in PHASE])
        //: The step or phase STEP begins ("at the beginning of", 603.2b; see Step names). `:of PLAYERS`: only in
        //: the turn of a player among PLAYERS ("your upkeep" is `upkeep :of you`); left out, in each player's
        //: turn. `:in PHASE`: only in that added phase ("at the beginning of that combat"), bound by `as` from
        //: `additional-phases` (500.8); not in a count (`this-turn` …), which doesn't keep the phase. Triggers only.
        "step-begins" => {
            let mut p = EventPattern::new(EventKind::StepBegan);
            let st =
                pos.first().ok_or_else(|| Error { message: "(step-begins STEP [:of P])".into(), span: x.span() })?;
            p.step = Some(step_named(st)?);
            if let Some(of) = named.get("of").copied().flatten() {
                let (e, t) = expr(of, cx)?;
                expect(of, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            if let Some(ph) = named.get("in").copied().flatten() {
                let (e, t) = expr(ph, cx)?;
                expect(ph, t, &[Ty::Int], "an added phase")?;
                p.phase = Some(Box::new(e));
            }
            p
        }
        //: (attacks NAME [PRED] [:defender (P PLAYERS)] [:or-planeswalkers] [:alone])
        //: A creature matching PRED is declared as an attacker, bound as NAME: once for each attacker, never for
        //: a creature put onto the battlefield attacking (508.1, 508.3a). `:defender`: only one attacking a
        //: player among PLAYERS, bound as P; `:or-planeswalkers` (read only with `:defender`) counts an attack
        //: on a planeswalker that player controls too. Under `one-or-more` with `:defender` it triggers once for
        //: each player attacked (508.3b). `:alone`: it is the only creature declared as an attacker (506.5), in a
        //: triggered or delayed triggered ability only. Triggers only.
        "attacks" => {
            let mut p = object_kind(EventPattern::new(EventKind::AttackerDeclared), cx)?;
            if let Some((n, f)) = named_pair("defender", cx)? {
                let (e, t) = expr(f, cx)?;
                expect(f, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?);
                if named.contains_key("or-planeswalkers") {
                    p.cause = Some(PatCause::OrPlaneswalkers);
                }
            }
            if named.contains_key("alone") {
                if p.cause.is_some() {
                    return err(x, ":alone with :or-planeswalkers isn't supported");
                }
                p.cause = Some(PatCause::Alone);
            }
            p
        }
        //: (gains-control NAME [PRED])
        //: A permanent already on the battlefield comes under another player's control; NAME is the permanent
        //: and PRED reads it under its new controller ("you gain control of" is `(controlled-by you)` in PRED).
        //: Raised once for each permanent whose controller changed. Triggers only.
        "gains-control" => object_kind(EventPattern::new(EventKind::ControlChanged), cx)?,
        //: (loses-control NAME [PRED] [:by PLAYERS])
        //: A permanent's controller changes away from a player among PLAYERS (any player if left out); NAME is
        //: the permanent and PRED reads it after the change. Leaving the battlefield isn't matched: "when you
        //: lose control of this" needs a second trigger, `(moves _ (is this) :from battlefield)`. Triggers only.
        "loses-control" => {
            let mut p = object_kind(EventPattern::new(EventKind::ControlLost), cx)?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            p
        }
        //: (counters-put NAME [PRED] [:by PLAYERS] [:kind KIND] [:amount N] [:each-counter])
        //: Counters are put on an object matching PRED, the counters a permanent enters with included (122.6):
        //: NAME is the object, N the number put on it in that one event. Under `replace`, an object entering is
        //: matched as the permanent it will be: "a permanent" is `(in-zone battlefield)` (614.12). `:kind`: only counters of that kind. `:by`: only
        //: put by a player among PLAYERS ("if you would put …"): an effect's or cost's player, the source's
        //: controller for damage (120.3), the controller of a permanent that enters with them (122.6a).
        //: `:each-counter`: a trigger triggers once for each counter put ("whenever a +1/+1 counter is put on
        //: this creature": two put at once, or entering with two, trigger it twice; 603.2c, 122.6), not once
        //: for the event ("one or more counters"). Triggers only.
        "counters-put" => {
            let mut p = object_kind(EventPattern::new(EventKind::PutCounters), cx)?;
            if let Some(b) = named.get("by").copied().flatten() {
                let (e, t) = expr(b, cx)?;
                expect(b, t, &[Ty::Player, Ty::Players], "players")?;
                p.by = Some(Box::new(e));
            }
            p.counter = named.get("kind").copied().flatten().and_then(Sx::atom).map(str::to_string);
            if let Some(a) = named.get("amount").copied().flatten() {
                p.amount = Some(cx.bind_name(a, Ty::Int, BindKind::Result, Blank::Refused)?);
            }
            p.each_counter = named.contains_key("each-counter");
            p
        }
        //: (counters-removed NAME [PRED] [:kind KIND] [:amount N] [:last])
        //: Counters are removed from an object matching PRED, in any zone (122.1): NAME is the object, N the
        //: number removed in that one event. `:kind`: only counters of that kind; `:last`: only a removal that
        //: left none of that kind on it ("when the last time counter is removed", 702.62a). Triggers only.
        "counters-removed" => {
            let mut p = object_kind(EventPattern::new(EventKind::RemoveCounters), cx)?;
            p.counter = named.get("kind").copied().flatten().and_then(Sx::atom).map(str::to_string);
            if let Some(a) = named.get("amount").copied().flatten() {
                p.amount = Some(cx.bind_name(a, Ty::Int, BindKind::Result, Blank::Refused)?);
            }
            if named.contains_key("last") {
                if p.counter.is_none() {
                    return err(x, "(counters-removed NAME PRED :kind KIND :last): `:last` needs a kind");
                }
                p.cause = Some(PatCause::LastCounter);
            }
            p
        }
        //: (player-counters-put [[NAME] PLAYERS] [:by PLAYERS] [:kind KIND] [:amount N])
        //: Counters are put on a player among PLAYERS (122.1; "you get {E}", 107.14): NAME is that player, N the
        //: number put in that one event. `:kind`: only counters of that kind. Under `replace`, "if you would get
        //: one or more {E}" (614.1a). `:by`: only put by a player among those.
        "player-counters-put" => {
            let mut p = players_kind(EventKind::PutPlayerCounters, cx, true)?;
            if let Some(b) = named.get("by").copied().flatten() {
                let (e, t) = expr(b, cx)?;
                expect(b, t, &[Ty::Player, Ty::Players], "players")?;
                p.by = Some(Box::new(e));
            }
            p.counter = named.get("kind").copied().flatten().and_then(Sx::atom).map(str::to_string);
            p
        }
        //: (tokens-created [[NAME] PLAYERS] [:amount N] [:of PRED] [:token (T PRED)])
        //: Tokens are created (701.7a) under the control of a player among PLAYERS (any player if left out):
        //: NAME is that player, N the number of tokens of that one event. `:of`: only tokens matching PRED,
        //: judged from what the event would create, before they exist ("if one or more Treasure tokens would be
        //: created", 614.1a; one event creates tokens of one definition). `:token`: one event for each token
        //: created, the token bound as T and matching PRED as it enters (111.1, 603.2c: "whenever you create
        //: a token" triggers once for each token; "a Blood token" is `(_ (subtype blood))`); with it, `:amount`
        //: and `:of` are refused, and a replacement can't use it.
        "tokens-created" => {
            let mut p = players_kind(EventKind::CreateTokens, cx, true)?;
            if let Some(f) = named.get("of").copied().flatten() {
                p.object_pred = Some(pred(f, cx)?);
            }
            if let Some((n, f)) = named_pair("token", cx)? {
                if p.amount.is_some() || p.object_pred.is_some() {
                    return err(x, "(tokens-created … :token (T PRED)) is one event per token: no :amount, no :of");
                }
                p.object_pred = Some(pred(f, cx)?);
                p.object = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }
            p
        }
        //: (becomes-tapped NAME [PRED] [:for-mana] [:by (P PLAYERS)])
        //: A permanent matching PRED on the battlefield becomes tapped, bound as NAME; entering tapped doesn't
        //: count (603.2e). `:for-mana`: only when tapped to pay the cost of one of its mana abilities (106.12).
        //: `:by` (with `:for-mana` only): only tapped by a player among PLAYERS, bound as P: the one who
        //: activated the ability, its controller then (602.2). Triggers only.
        "becomes-tapped" => {
            let mut p = object_kind(EventPattern::new(EventKind::Tap), cx)?;
            if named.contains_key("for-mana") {
                p.cause = Some(PatCause::TapForMana);
            }
            if let Some((n, f)) = named_pair("by", cx)? {
                if p.cause != Some(PatCause::TapForMana) {
                    return err(x, "becomes-tapped reads :by only with :for-mana");
                }
                let (e, t) = expr(f, cx)?;
                expect(f, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?);
            }
            p
        }
        //: (adds-mana [[NAME] PLAYERS] [:amount N] [:tapped-for-mana])
        //: Mana is added to the pool of a player among PLAYERS (any player if left out): NAME is that player, N
        //: the amount of that one event. `:tapped-for-mana`: only mana a permanent tapped for mana produces, not
        //: a triggered mana ability's (106.12, 106.12b).
        "adds-mana" => {
            let mut p = players_kind(EventKind::AddMana, cx, true)?;
            if named.contains_key("tapped-for-mana") {
                p.cause = Some(PatCause::TapForMana);
            }
            p
        }
        //: (turned-face-up NAME [PRED])
        //: A face-down permanent matching PRED is turned face up, bound as NAME (708.8); "when this is turned
        //: face up" is `(turned-face-up x (is this))`. Triggers only.
        "turned-face-up" => object_kind(EventPattern::new(EventKind::TurnedFaceUp), cx)?,
        //: (door-unlocked NAME [PRED])
        //: Written in a half of a Room: that half's door is unlocked, as the Room enters or later (709.5h); NAME
        //: is the Room and PRED must match it ("when you unlock this door" is `(door-unlocked x (is this))`).
        //: Triggers only.
        "door-unlocked" => object_kind(EventPattern::new(EventKind::DoorUnlocked), cx)?,
        //: (day-night-changes [:to day|night])
        //: Day becomes night or night becomes day (732.1a): "whenever day becomes night or night becomes day". The
        //: game's first designation, from neither, isn't a change and doesn't match. `:to`: only to that one
        //: ("whenever day becomes night" is `:to night`). Binds nothing. Triggers only.
        "day-night-changes" => {
            let mut p = EventPattern::new(EventKind::DayNight);
            if let Some(t) = named.get("to").copied().flatten() {
                match t.atom() {
                    Some(a @ ("day" | "night")) => p.action = Some(a.to_string()),
                    _ => return err(t, "(day-night-changes :to day|night)"),
                }
            }
            p
        }
        //: (becomes-plotted NAME [PRED])
        //: A card matching PRED becomes plotted, by the plot action or by an effect (702.170a, 702.170c); NAME
        //: is the card in exile. Triggers only.
        "becomes-plotted" => object_kind(EventPattern::new(EventKind::Plotted), cx)?,
        //: (untaps NAME [PRED] [:untap-step | :untap-step-of PLAYERS])
        //: A permanent matching PRED untaps, bound as NAME. `:untap-step` is for `forbid` and `replace`: only
        //: the untapping of the untap step of the permanent's controller (502.3: "doesn't untap during its
        //: controller's untap step"); `:untap-step-of`, of the untap step of one of PLAYERS, whoever controls
        //: it ("creatures don't untap during target player's next untap step"; an exerted creature, 701.43a,
        //: under another player's control again, untaps in theirs). A trigger reads neither: they are refused
        //: there.
        "untaps" => {
            let mut p = object_kind(EventPattern::new(EventKind::Untap), cx)?;
            if named.contains_key("untap-step") {
                p.cause = Some(PatCause::UntapStep);
            }
            if let Some(f) = named.get("untap-step-of").copied().flatten() {
                let (e, t) = expr(f, cx)?;
                expect(f, t, &[Ty::Player, Ty::Players], "players")?;
                p.cause = Some(PatCause::UntapStep);
                p.players = Some(e);
            }
            p
        }
        //: (becomes-target [NAME [PRED]] [:player (P PLAYERS)] [:by (S PRED)])
        //: An object matching PRED becomes a target of a spell or ability (115.1), when its targets are chosen
        //: or changed: NAME is the object, and `:by` requires that spell or ability to match and binds it as S.
        //: `:player`: a player among PLAYERS becoming a target matches too, bound as P; with no NAME, only a
        //: player does ("whenever you become the target of a spell" is `(becomes-target :player (_ you) :by
        //: (_ spell))`; "whenever you or a permanent you control becomes the target …" `(becomes-target _
        //: (controlled-by you) :player (_ you) :by (s …))`). Without `:player` a player never matches.
        //: Triggers only.
        "becomes-target" => {
            let mut p = if pos.is_empty() && named.contains_key("player") {
                EventPattern::new(EventKind::BecomesTarget)
            } else {
                object_kind(EventPattern::new(EventKind::BecomesTarget), cx)?
            };
            if let Some((n, f)) = named_pair("player", cx)? {
                let (e, t) = expr(f, cx)?;
                expect(f, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?);
            }
            if let Some((n, f)) = named_pair("by", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }
            p
        }
        //: (destroyed NAME [PRED] [:regeneration])
        //: A permanent matching PRED is destroyed: put into a graveyard from the battlefield by destruction, not
        //: by sacrifice or for 0 toughness (701.8a); NAME is the permanent as it last existed there. It matches
        //: every destruction, also one that can't be regenerated ("would be destroyed, instead …": umbra armor,
        //: 702.89a). `:regeneration`, in a `replace` only: the replacement is a regeneration (701.19a), which
        //: never applies to a destruction that can't be regenerated (701.19c).
        "destroyed" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            let regeneration = named.contains_key("regeneration");
            let cause = if regeneration { PatCause::Regenerable } else { PatCause::Destroy };
            (p.from, p.to, p.cause) = (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard), Some(cause));
            p
        }
        //: (blocks NAME [PRED] [:attacker (A PRED)])
        //: A creature matching PRED is declared as a blocker, bound as NAME: once each combat, however many
        //: creatures it blocks (509.3a). With `:attacker`, once for each attacker matching that PRED it blocks,
        //: bound as A (509.3b). Triggers only.
        //: (blocked-by NAME [PRED] [:blocker (B PRED)])
        //: The attacking creature NAME, matching PRED, becomes blocked by a creature: once for each creature
        //: declared as a blocker for it, bound as B when `:blocker` is given and its PRED matches (509.3d).
        //: Triggers only.
        "blocks" | "blocked-by" => {
            let kind = match (head, named.contains_key("attacker")) {
                ("blocks", false) => EventKind::Blocks,
                ("blocks", true) => EventKind::BlockerDeclared,
                _ => EventKind::BlockedBy,
            };
            let mut p = object_kind(EventPattern::new(kind), cx)?;
            let other = if head == "blocks" { "attacker" } else { "blocker" };
            if let Some((n, f)) = named_pair(other, cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }
            p
        }
        //: (unattached NAME [PRED] [:host (H PRED)])
        //: An Aura, Equipment or Fortification matching PRED stops being attached to a permanent: it is
        //: unattached, attached to something else, or leaves the battlefield while attached (701.3d). NAME is
        //: the attachment and H the permanent it was attached to, both read as they were before. Triggers only.
        "unattached" => {
            let mut p = object_kind(EventPattern::new(EventKind::Unattached), cx)?;
            if let Some((n, f)) = named_pair("host", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }
            p
        }
        //: (becomes-blocked NAME [PRED])
        //: An attacking creature matching PRED becomes blocked, bound as NAME: once each combat, however many
        //: creatures block it (509.3c). Triggers only.
        "becomes-blocked" => object_kind(EventPattern::new(EventKind::AttackerBlocked), cx)?,
        //: (not-blocked NAME [PRED])
        //: "Attacks and isn't blocked": as blockers are declared, no creature is declared as a blocker for the
        //: attacking creature NAME, matching PRED, so it becomes an unblocked creature (509.1h). Triggers only.
        "not-blocked" => object_kind(EventPattern::new(EventKind::AttackerUnblocked), cx)?,
        //: (casts NAME [PRED] [:by PLAYERS] [:caster P] [:from ZONE | (or ZONE…) | (not ZONE…)])
        //: A spell matching PRED becomes cast, bound as NAME (601.2i). `:by`: only when the player casting it is
        //: among PLAYERS; `:caster`: binds that player as P, "that player", whoever controls the spell later;
        //: `:from`: only when it was cast from that zone (601.2a), or one of a set: `(or ZONE…)` one of them,
        //: `(not ZONE…)` none of them, a hand in a set being the caster's own ("from anywhere other than
        //: your hand" is `(not hand)`: a card cast from another player's hand or from outside the game
        //: counts). Triggers only.
        "casts" => {
            let mut p = object_kind(EventPattern::new(EventKind::Cast), cx)?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            if let Some(n) = named.get("caster").copied().flatten() {
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Refused)?);
            }
            p
        }
        //: (copies NAME [PRED] [:by PLAYERS] [:copier P])
        //: A copy of a spell matching PRED is put on the stack, bound as NAME, the copy (707.10; a copy isn't cast,
        //: so `casts` doesn't see it). `:by`: only when the player who controls the copy, who copied it, is among
        //: PLAYERS; `:copier` binds that player as P. A copied ability isn't a spell and never matches. "Whenever
        //: you cast or copy …" (magecraft) is two triggered abilities, `casts` and `copies`. Triggers only.
        "copies" => {
            let mut p = object_kind(EventPattern::new(EventKind::SpellCopied), cx)?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            if let Some(n) = named.get("copier").copied().flatten() {
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Refused)?);
            }
            p
        }
        //: (activates NAME [:by PLAYERS] [:activator P] [:source (S PRED)] [:loyalty] [:exhaust] [:power-up])
        //: An ability is activated, bound as NAME, the ability on the stack (602.2b, 601.2i): "copy that ability". Only
        //: abilities that use the stack: a mana ability never matches (605.3a), so "that isn't a mana ability" is
        //: said by writing nothing. `:by`: only when the player activating it is among PLAYERS; `:activator` binds
        //: that player as P. `:source`: its source is a permanent matching PRED (109.2: "an ability of an
        //: artifact" is a permanent's, never a card's in a hand or a graveyard, as cycling, ninjutsu or unearth
        //: are), read as it last existed (one sacrificed to activate it), bound as S. `:loyalty`: only loyalty
        //: abilities (606.3); `:exhaust`: only exhaust abilities (702.177a: "whenever you activate an exhaust
        //: ability"); `:power-up`: only power-up abilities (702.193a); one of these flags at most, written last.
        //: Triggers only, and not counted (`this-turn` …, `:nth`): an ability that has resolved no longer matches.
        "activates" => {
            let name = pos.first().ok_or_else(|| Error { message: "(activates NAME …)".into(), span: x.span() })?;
            if pos.len() > 1 {
                return err(x, "(activates NAME …): filter the source with :source (S PRED)");
            }
            let mut p = EventPattern::new(EventKind::Activated);
            p.object = Some(cx.bind_name(name, Ty::Object, BindKind::Live, Blank::Allowed)?);
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            if let Some(n) = named.get("activator").copied().flatten() {
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Refused)?);
            }
            if let Some((n, f)) = named_pair("source", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }
            let kinds: Vec<&str> =
                ["loyalty", "exhaust", "power-up"].into_iter().filter(|k| named.contains_key(k)).collect();
            if kinds.len() > 1 {
                return err(x, "(activates …): one of :loyalty, :exhaust, :power-up");
            }
            p.action = kinds.first().map(|k| (*k).into());
            p
        }
        //: (dealt-damage [:source (S PRED)] [:to-player (P PLAYERS)] [:to-object (O PRED)]
        //:   [:amount N] [:combat] [:noncombat])
        //: Damage is dealt (120.1): one event for each source and each player or permanent it damages; N is that
        //: event's amount. `:source`: the source matches and is bound as S. `:to-player`: damage to a player
        //: among PLAYERS, bound as P; `:to-object`: damage to a permanent matching PRED, bound as O; with both,
        //: either; with neither, any damage. `:combat`: only combat damage (120.2a); `:noncombat`: only other
        //: damage (120.2b). Under `replace` and `prevent` it is damage that would be dealt (615.1).
        "dealt-damage" => {
            let mut p = EventPattern::new(EventKind::Damage);
            if let Some((n, f)) = named_pair("source", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }
            if let Some((n, f)) = named_pair("to-player", cx)? {
                let (e, t) = expr(f, cx)?;
                // A target ("any target") matches when it's a player.
                expect(f, t, &[Ty::Player, Ty::Players, Ty::Target], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?);
            }
            if let Some((n, f)) = named_pair("to-object", cx)? {
                p.object_pred = Some(pred(f, cx)?);
                p.object = Some(cx.bind_name(n, Ty::Object, BindKind::Live, Blank::Allowed)?);
            }

            p.combat = named.contains_key("combat");
            // 120.2b: (dealt-damage … :noncombat).
            p.noncombat = named.contains_key("noncombat");
            if p.combat && p.noncombat {
                return err(x, ":combat and :noncombat together match nothing");
            }
            if let Some(a) = named.get("amount").copied().flatten() {
                p.amount = Some(cx.bind_name(a, Ty::Int, BindKind::Result, Blank::Refused)?);
            }
            p
        }
        other => return err(x, format!("unknown event pattern `{other}`")),
    };
    // `:when COND`, the option every pattern takes (documented above `fn pattern`): compiled after
    // the pattern's own names are bound, so COND can read them.
    let mut p = p;
    if let Some(c) = named.get("when").copied().flatten() {
        if p.kind == EventKind::State {
            return err(c, "`state` takes no `:when`: its COND is the condition (603.8)");
        }
        let (e, t) = expr(c, cx)?;
        expect(c, t, &[Ty::Bool], "a condition")?;
        p.when = Some(Box::new(e));
    }
    // An option no pattern form read is an error: `(step-begins upkeep :player you)` compiled and
    // triggered in every upkeep (the option is `:of`; two cards had it).
    named.finish(x)?;
    Ok(p)
}
