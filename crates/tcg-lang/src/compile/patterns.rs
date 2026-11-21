//! Event patterns (ir-v2 §9): what a triggered ability, a replacement or a count of events
//! looks for.

use super::*;

pub(super) fn head_is(x: &Sx, h: &str) -> bool {
    x.head() == Some(h)
}

/// An event pattern (ir-v2 §9). Names it binds are visible to the rest of the rule. Positional
/// arguments: `(draws [NAME] PLAYERS)`, `(moves NAME [PRED] :from Z :to Z)`,
/// `(dealt-damage [:source (NAME PRED)] [:to-player (NAME PLAYERS)] [:to-object (NAME PRED)] [:amount NAME])`.
pub(super) fn pattern(x: &Sx, cx: &mut Cx) -> Result<EventPattern, Error> {
    let l = list(x, "an event pattern")?;
    let head = x.head().unwrap_or("");
    let (pos, named) = args(&l[1..], &["untap-step", "for-mana", "tapped-for-mana", "combat", "noncombat", "resolves"]);
    let players_kind = |k: EventKind, cx: &mut Cx, amount: bool| -> Result<EventPattern, Error> {
        let mut p = EventPattern::new(k);
        let (name, set) = match pos[..] {
            [n, s] => (Some(atom(n, "name")?), Some(s)),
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
            p.player = Some(cx.bind(n, Ty::Player, BindKind::Result));
        }
        if amount && let Some(a) = named.get("amount").copied().flatten() {
            p.amount = Some(cx.bind(atom(a, "name")?, Ty::Int, BindKind::Result));
        }
        Ok(p)
    };
    let object_kind = |mut p: EventPattern, cx: &mut Cx| -> Result<EventPattern, Error> {
        let name = pos.first().ok_or_else(|| Error { message: format!("({head} NAME [PRED] …)"), span: x.span() })?;
        p.object_pred = match pos.get(1) {
            Some(q) => Some(pred(q, cx)?),
            None => None,
        };
        p.object = Some(cx.bind(atom(name, "name")?, Ty::Object, BindKind::Live));
        // Zones are read for zone changes, and :from for a cast (the zone it was cast from);
        // anywhere else they'd be silently ignored, so they're rejected.
        if let Some(z) = named.get("from").copied().flatten() {
            if !matches!(p.kind, EventKind::Move | EventKind::Cast) {
                return err(z, ":from applies to zone changes and casts");
            }
            p.from = Some(zone(z)?);
        }
        if let Some(z) = named.get("to").copied().flatten() {
            if p.kind != EventKind::Move {
                return err(z, ":to applies to zone changes");
            }
            p.to = Some(zone(z)?);
        }
        Ok(p)
    };
    let named_pair = |key: &str, cx: &mut Cx| -> Result<Option<(String, &Sx)>, Error> {
        match named.get(key).copied().flatten() {
            None => Ok(None),
            Some(v) => {
                let vl = list(v, "(NAME FILTER)")?;
                match vl {
                    [n, f] => Ok(Some((atom(n, "name")?.to_string(), f))),
                    _ => {
                        let _ = cx;
                        err(v, "(NAME FILTER)")
                    }
                }
            }
        }
    };
    Ok(match head {
        "draws" => players_kind(EventKind::Draw, cx, false)?,
        // (acts NAME PLAYERS :action scry): a player performed a keyword action (701.22d).
        "acts" => {
            let mut p = players_kind(EventKind::KeywordAction, cx, false)?;
            let a = named
                .get("action")
                .copied()
                .flatten()
                .ok_or_else(|| Error { message: "(acts NAME PLAYERS :action ACTION)".into(), span: x.span() })?;
            p.action = Some(atom(a, "an action")?.to_string());
            p
        }
        "gains-life" => players_kind(EventKind::LifeGain, cx, true)?,
        "loses-life" => players_kind(EventKind::LifeLoss, cx, true)?,
        "loses-game" => players_kind(EventKind::LoseGame, cx, false)?,
        "wins-game" => players_kind(EventKind::WinGame, cx, false)?,
        "moves" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            // 608.2n: (moves NAME PRED :from stack :resolves): put somewhere as it resolves.
            if l.iter().any(|a| a.atom() == Some(":resolves")) {
                p.cause = Some(PatCause::Resolve);
            }
            p
        }
        "enters" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            p.to = Some(ZoneName::Battlefield);
            p
        }
        // 701.21a: (sacrificed NAME [PRED]): a permanent was sacrificed; "you sacrifice" is
        // (controlled-by you) on it as it last existed.
        "sacrificed" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to, p.cause) =
                (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard), Some(PatCause::Sacrifice));
            p
        }
        // 701.9a: discarded by an effect (a cost's discard has cause Cost).
        // (cycles NAME [PRED]): 702.29c, a card cycled (discarded to pay a cycling cost); the
        // trigger works from the zone it ends up in. "Cycles or discards" is `discarded` (702.29d).
        "cycles" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to, p.cause) = (Some(ZoneName::Hand), None, Some(PatCause::Cycle));
            p
        }
        "discarded" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            // 701.9a: a discard wherever the card goes (a madness card is exiled instead, 702.35a,
            // and is still discarded: census r3).
            (p.from, p.to, p.cause) = (Some(ZoneName::Hand), None, Some(PatCause::Discard));
            p
        }
        // 700.4: "dies" is put into a graveyard from the battlefield, as a creature.
        "dies" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to) = (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard));
            p.object_pred = Some(match p.object_pred.take() {
                Some(q) => Pred::And(vec![Pred::Type(CardType::Creature), q]),
                None => Pred::Type(CardType::Creature),
            });
            p
        }
        // (step-begins STEP [:of PLAYERS]): the active player is among PLAYERS (503.1a, 504.1).
        // (state COND): 603.8, triggers when the game state matches COND.
        "state" => {
            let c = pos.first().ok_or_else(|| Error { message: "(state COND)".into(), span: x.span() })?;
            let (e, t) = expr(c, cx)?;
            expect(c, t, &[Ty::Bool], "a condition")?;
            let mut p = EventPattern::new(EventKind::State);
            p.state = Some(e);
            p
        }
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
            p
        }
        // (becomes-tapped NAME [PRED] [:for-mana])
        // (attacks NAME [PRED]) (508.1, 508.3a)
        // (attacks NAME [PRED] [:defender (P PLAYERS)] [:or-planeswalkers]): 508.3b, the attacked
        // player, bound as P; with one-or-more, once per player attacked.
        "attacks" => {
            let mut p = object_kind(EventPattern::new(EventKind::AttackerDeclared), cx)?;
            if let Some((n, f)) = named_pair("defender", cx)? {
                let (e, t) = expr(f, cx)?;
                expect(f, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind(&n, Ty::Player, BindKind::Result));
                if l.iter().any(|a| a.atom() == Some(":or-planeswalkers")) {
                    p.cause = Some(PatCause::OrPlaneswalkers);
                }
            }
            if l.iter().any(|a| a.atom() == Some(":alone")) {
                if p.cause.is_some() {
                    return err(x, ":alone with :or-planeswalkers isn't supported");
                }
                p.cause = Some(PatCause::Alone);
            }
            p
        }
        // (gains-control NAME [PRED]): a permanent's controller changed (to the ability's controller
        // when it's this permanent's own ability).
        "gains-control" => object_kind(EventPattern::new(EventKind::ControlChanged), cx)?,
        // (loses-control NAME [PRED] :by PLAYERS): those players stopped controlling it.
        "loses-control" => {
            let mut p = object_kind(EventPattern::new(EventKind::ControlLost), cx)?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            p
        }
        // (counters-put NAME [PRED] [:kind K] [:amount N])
        "counters-put" => {
            let mut p = object_kind(EventPattern::new(EventKind::PutCounters), cx)?;
            p.counter = named.get("kind").copied().flatten().and_then(Sx::atom).map(str::to_string);
            if let Some(a) = named.get("amount").copied().flatten() {
                p.amount = Some(cx.bind(atom(a, "name")?, Ty::Int, BindKind::Result));
            }
            p
        }
        // (tokens-created [NAME] PLAYERS [:amount N]): the player the tokens are created under.
        "tokens-created" => players_kind(EventKind::CreateTokens, cx, true)?,
        "becomes-tapped" => {
            let mut p = object_kind(EventPattern::new(EventKind::Tap), cx)?;
            if l.iter().any(|a| a.atom() == Some(":for-mana")) {
                p.cause = Some(PatCause::TapForMana);
            }
            p
        }
        // (adds-mana [NAME] PLAYERS [:amount NAME] [:tapped-for-mana])
        "adds-mana" => {
            let mut p = players_kind(EventKind::AddMana, cx, true)?;
            if l.iter().any(|a| a.atom() == Some(":tapped-for-mana")) {
                p.cause = Some(PatCause::TapForMana);
            }
            p
        }
        // (untaps NAME [PRED] [:untap-step])
        // (turned-face-up NAME [PRED]): 708.8, a face-down permanent turned face up ("when this
        // is turned face up": (turned-face-up x (is this))).
        "turned-face-up" => object_kind(EventPattern::new(EventKind::TurnedFaceUp), cx)?,
        // 709.5h: (door-unlocked NAME [PRED]): "when you unlock this door", written in a half.
        "door-unlocked" => object_kind(EventPattern::new(EventKind::DoorUnlocked), cx)?,
        // 702.170a: (becomes-plotted x PRED)
        "becomes-plotted" => object_kind(EventPattern::new(EventKind::Plotted), cx)?,
        "untaps" => {
            let mut p = object_kind(EventPattern::new(EventKind::Untap), cx)?;
            if l.iter().any(|a| a.atom() == Some(":untap-step")) {
                p.cause = Some(PatCause::UntapStep);
            }
            p
        }
        // (becomes-target NAME [PRED] [:by (NAME PRED)]): the spell or ability is the source.
        "becomes-target" => {
            let mut p = object_kind(EventPattern::new(EventKind::BecomesTarget), cx)?;
            if let Some((n, f)) = named_pair("by", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            p
        }
        // 701.8, 701.19c: destroyed (and regenerable).
        "destroyed" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to, p.cause) = (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard), Some(PatCause::Destroy));
            p
        }
        // (blocks NAME [PRED] [:attacker (A PRED)]) (509.1, 509.3d): once per blocked attacker.
        // (blocked-by NAME [PRED] [:blocker (B PRED)]): the attacker, once per blocker (509.3d).
        // The other creature binds as the pattern's source.
        // (blocks B [PRED]): 509.3a, once each combat; (blocks B [PRED] :attacker (A PRED)):
        // 509.3b, once for each attacker it blocks.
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
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            p
        }
        // (unattached NAME [PRED] [:host (H PRED)]) (701.3): it became unattached from H.
        "unattached" => {
            let mut p = object_kind(EventPattern::new(EventKind::Unattached), cx)?;
            if let Some((n, f)) = named_pair("host", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            p
        }
        // (becomes-blocked NAME [PRED]) (509.3c): once per attacker, however many block it.
        "becomes-blocked" => object_kind(EventPattern::new(EventKind::AttackerBlocked), cx)?,
        // 509.1h: (not-blocked x PRED), "attacks and isn't blocked".
        "not-blocked" => object_kind(EventPattern::new(EventKind::AttackerUnblocked), cx)?,
        // (casts NAME [PRED] [:by PLAYERS]) (601.2i)
        "casts" => {
            let mut p = object_kind(EventPattern::new(EventKind::Cast), cx)?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            p
        }
        "dealt-damage" => {
            let mut p = EventPattern::new(EventKind::Damage);
            if let Some((n, f)) = named_pair("source", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            if let Some((n, f)) = named_pair("to-player", cx)? {
                let (e, t) = expr(f, cx)?;
                // A target ("any target") matches when it's a player.
                expect(f, t, &[Ty::Player, Ty::Players, Ty::Target], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind(&n, Ty::Player, BindKind::Result));
            }
            if let Some((n, f)) = named_pair("to-object", cx)? {
                p.object_pred = Some(pred(f, cx)?);
                p.object = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }

            p.combat = named.contains_key("combat");
            // 120.2b: (dealt-damage … :noncombat).
            p.noncombat = named.contains_key("noncombat");
            if p.combat && p.noncombat {
                return err(x, ":combat and :noncombat together match nothing");
            }
            if let Some(a) = named.get("amount").copied().flatten() {
                p.amount = Some(cx.bind(atom(a, "name")?, Ty::Int, BindKind::Result));
            }
            p
        }
        other => return err(x, format!("unknown event pattern `{other}`")),
    })
}
