//! Casting and activating, step by step (601.2a–i, 602.2): modes, X, targets one slot at a
//! time, divisions, and the answers to each of those questions.

use super::*;

impl Game {
    /// 700.2: "you may choose both instead" only if its condition holds as the modes are
    /// chosen; otherwise a single mode.
    pub(crate) fn modes_single(&self, c: &CastFrame, h: &tcg_ir::Header) -> bool {
        h.modes_any_if.as_ref().is_some_and(|e| {
            let this = c.object.unwrap_or(c.from);
            !self.eval(Ctx { this, you: c.player, it: None }, &[], e).truthy()
        })
    }

    /// 700.2: "choose one; if COND, choose both / all instead": whether COND holds as the modes are chosen
    /// (`None` without the option). An optional cost it names is announced before the modes (601.2b).
    pub(crate) fn modes_all(&self, c: &CastFrame, h: &tcg_ir::Header) -> Option<bool> {
        h.modes_all_if.as_ref().map(|e| {
            let this = c.object.unwrap_or(c.from);
            self.eval(Ctx { this, you: c.player, it: None }, &[], e).truthy()
        })
    }

    pub(crate) fn step_cast(&mut self, mut c: Box<CastFrame>) -> Next {
        match c.stage {
            // 603.3: it leaves the pending list first (outside the scope: an ability that can't
            // be put on the stack is removed, 603.3d).
            10 => {
                let index = c.trigger.as_ref().map_or(0, |t| t.0);
                c.stage = 0;
                Next::Call(Frame::Cast(c), propose(Cause::Procedure, vec![Event::TriggerStacked { index }]))
            }
            // The bindings its pattern made (arch: engine.triggers.patterns).
            11 => {
                c.stage = 2;
                let object = c.object.expect("on the stack");
                let events: Vec<Event> = c
                    .trigger
                    .as_ref()
                    .map(|t| t.1.clone())
                    .unwrap_or_default()
                    .into_iter()
                    .enumerate()
                    .filter(|(_, v)| *v != Value::None)
                    .map(|(i, value)| Event::Bound { object, slot: i as u16, value })
                    .collect();
                if events.is_empty() {
                    return Next::Keep(Frame::Cast(c));
                }
                Next::Call(Frame::Cast(c), propose(Cause::Procedure, events))
            }
            // 601.2a / 602.2a: announce; the journal scope covers everything until 601.2i.
            0 => {
                // 702.37c, 708.4: casting face down is decided before the card moves: it is turned
                // face down first, so its identity never reaches the stack.
                // 716.3b: so is casting as an Adventure (what the spell is depends on it).
                if c.ability.is_none()
                    && c.trigger.is_none()
                    && c.mode.is_none()
                    && c.modes.len() > 1
                    && c.modes.iter().any(|m| m.face_down || m.face != CastFace::Front)
                {
                    let player = c.player;
                    let max = c.modes.len() as u32 - 1;
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseNumber { reason: Reason::CastingCost, min: 0, max },
                    );
                }
                self.state.open_scope();
                c.stage = 1;
                // A one-spell permission is used up by casting a card it covers (rolled back with
                // the cast if it's abandoned).
                if c.ability.is_none()
                    && c.trigger.is_none()
                    && let Some(id) = self.once_permission(c.player, c.from, c.mode.as_ref())
                {
                    let batch = self.state.new_batch();
                    let env = self.state.envelope(batch, Cause::Procedure, Event::EndEffect { id });
                    let _ = self.state.apply(&self.db, env);
                }
                // 702.127a: an aftermath half cast from a graveyard, by any permission or effect, is exiled
                // instead of going anywhere else as it leaves the stack (the rider of flashback's way).
                if c.ability.is_none()
                    && c.trigger.is_none()
                    && self.state.object(c.from).is_some_and(|x| x.zone == Zone::Graveyard)
                    && let Some(h) = self.aftermath_half(c.key.card)
                    && let Some(m) = c.mode.as_mut().filter(|m| m.face == CastFace::Half(h))
                {
                    m.exile = true;
                }
                let face_down = c.ability.is_none() && c.mode.as_ref().is_some_and(|m| m.face_down);
                // 716.3b: an Adventure's spell is the Adventure's own; 712.8a: a back face's, its own.
                let other = match c.mode.as_ref().map(|m| m.face) {
                    Some(CastFace::Adventure) => self.db.adventure_of(c.key.card),
                    Some(CastFace::Back) => self.db.back_of(c.key.card),
                    Some(CastFace::Bestow) => self.db.bestow_of(c.key.card),
                    Some(CastFace::Half(h)) => self.db.halves_of(c.key.card).map(|(l, r)| if h == 0 { l } else { r }),
                    _ => None,
                };
                let back = c.mode.as_ref().is_some_and(|m| m.face == CastFace::Back);
                if c.ability.is_none()
                    && let Some(a) = other
                {
                    let i = self.db.def(a).abilities.iter().position(|x| matches!(x, Ability::Spell(_)));
                    c.key = ProgKey { card: a, ability: i.map_or(u16::MAX, |i| i as u16) };
                }
                let e = match c.ability {
                    None => Event::Move {
                        object: c.from,
                        card: None,
                        from: Zone::Hand,
                        to: Zone::Stack,
                        position: Position::Top,
                        tapped: false,
                        controller: Some(c.player),
                        new: None,
                    },
                    Some(i) => Event::AbilityOnStack {
                        source: c.from,
                        card: c.key.card,
                        ability: i,
                        controller: c.player,
                        object: None,
                        program: c.rule.clone(),
                        // 701.27g: a delayed trigger keeps when it was created.
                        created: c
                            .trigger
                            .as_ref()
                            .and_then(|(k, _)| self.state.triggers().get(*k as usize))
                            .map_or(0, |t| t.created),
                    },
                };
                let mut events = vec![e];
                // 712.8a-b: cast as its back face: back face up before it moves to the stack.
                if back {
                    events.insert(0, Event::Transform { object: c.from });
                }
                // 702.103b: cast bestowed: an Aura from the stack on.
                if c.ability.is_none() && c.mode.as_ref().is_some_and(|m| m.face == CastFace::Bestow) {
                    events.insert(0, Event::Bestowed { object: c.from, on: true });
                }
                // 719.3b: cast prototyped: its prototype characteristics from the stack on.
                if c.ability.is_none() && c.mode.as_ref().is_some_and(|m| m.face == CastFace::Prototype) {
                    events.insert(0, Event::Prototyped { object: c.from });
                }
                if face_down {
                    let known = crate::ids::PlayerSet::only(c.player);
                    let how = c.mode.as_ref().map_or(crate::state::FaceDown::Plain, |m| m.down_as);
                    events.insert(0, Event::TurnFace { object: c.from, down: true, known, how });
                }
                Next::Call(Frame::Cast(c), propose(Cause::Cast, events))
            }
            1 => {
                c.object = self.state.log().iter().rev().find_map(|e| match e.env.event {
                    Event::Move { new: Some(n), .. } => Some(n),
                    Event::AbilityOnStack { object: Some(n), .. } => Some(n),
                    _ => None,
                });
                // 601.2b: the way it's cast (an alternative cost), when there's a choice.
                if c.ability.is_none() && c.trigger.is_none() && c.mode.is_none() && c.modes.len() > 1 {
                    let player = c.player;
                    let max = c.modes.len() as u32 - 1;
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseNumber { reason: Reason::CastingCost, min: 0, max },
                    );
                }
                // 702.33a, 601.2b: whether to pay the kicker cost is announced with the way it's
                // cast.
                if c.ability.is_none() && c.trigger.is_none() && !c.kick_asked {
                    c.kick_asked = true;
                    if self.kicker_cost(c.object.expect("on the stack")).is_some() {
                        c.kick_pending = true;
                        let player = c.player;
                        let object = c.object.expect("on the stack");
                        // 702.33c: any number of times, what could be paid for at most.
                        let max = match self.multikicker(object) {
                            true => {
                                let each = self.kicker_cost(object).map_or(1, |k| k.mana_value()).max(1);
                                let pool = self.state.player(player).mana.len() as u32;
                                let sources = self.mana_abilities(player).len() as u32;
                                let mana = pool + if self.mana_can_grow() { 4 * sources } else { sources };
                                mana.max(self.mana_potential(player)) / each
                            }
                            false => 1,
                        };
                        return Next::Ask(
                            Frame::Cast(c),
                            player,
                            DecisionKind::ChooseNumber { reason: Reason::Kicker, min: 0, max },
                        );
                    }
                }
                // 601.2b: which of an activation cost's alternatives ("pay {3} or remove a counter"), among those
                // that can be paid.
                if let Some(i) = c.ability
                    && c.one_of.is_none()
                    && let Some(Ability::Activated { cost, .. }) =
                        self.db.def(c.key.card).abilities.get(i as usize).map(Ability::unhidden)
                    // A keyword's whole cost ("Reconfigure—Pay {2} or {E}{E}{E}"): its alternatives are the given
                    // cost's, with the instance's arguments (its first bindings).
                    && let cost = match cost.parts.as_slice() {
                        [CostPart::Given(_)] => {
                            let env = c
                                .object
                                .and_then(|o| self.state.stack_data(o))
                                .map(|d| d.env.clone())
                                .unwrap_or_default();
                            self.fix_cost(Ctx { this: c.from, you: c.player, it: None }, &env, cost.clone())
                        }
                        _ => cost.clone(),
                    }
                    && let Some(at) = cost.parts.iter().position(|p| matches!(p, CostPart::OneOf(_)))
                {
                    let ctx = Ctx { this: c.from, you: c.player, it: None };
                    let CostPart::OneOf(costs) = &cost.parts[at] else { unreachable!() };
                    let ways: Vec<u8> = super::mana::one_of_ways(&cost, at)
                        .iter()
                        .enumerate()
                        .filter(|(_, w)| {
                            let act = crate::chars::Activation { card: c.key.card, ability: c.ability, object: None };
                            let w = self.ability_cost(c.from, Some(act), w);
                            self.afford(c.player, ctx, &w, Some(c.from), true) != Afford::Unpayable
                        })
                        .map(|(k, _)| k as u8)
                        .collect();
                    c.one_of = Some(ways.first().copied().unwrap_or(0));
                    if ways.len() > 1 {
                        let max = ways.len() as u32 - 1;
                        let costs = ways.iter().map(|&k| costs[usize::from(k)].clone()).collect();
                        c.one_of_among = ways;
                        let player = c.player;
                        return Next::Ask(
                            Frame::Cast(c),
                            player,
                            DecisionKind::ChooseNumber { reason: Reason::CostChoice { costs }, min: 0, max },
                        );
                    }
                }
                // 601.2b: which of a spell's additional costs ("sacrifice a creature or discard a card"), among
                // those that can be paid with its mana cost.
                if c.ability.is_none()
                    && c.trigger.is_none()
                    && c.one_of.is_none()
                    && let Some(object) = c.object
                    && let Some(cost) = self
                        .header(c.key)
                        .and_then(|p| p.header.additional_cost.clone())
                        .or_else(|| self.card_additional_cost(c.key.card))
                    && let Some(at) = cost.parts.iter().position(|p| matches!(p, CostPart::OneOf(_)))
                {
                    let ctx = Ctx { this: object, you: c.player, it: None };
                    let CostPart::OneOf(costs) = &cost.parts[at] else { unreachable!() };
                    let mana = self.chars(object).and_then(|x| x.mana_cost).unwrap_or_default();
                    let ways: Vec<u8> = super::mana::one_of_ways(&cost, at)
                        .into_iter()
                        .enumerate()
                        .filter(|(_, w)| {
                            let mut w = w.clone();
                            let mut m = w.mana.unwrap_or_default();
                            m.add(&mana);
                            w.mana = Some(m);
                            self.afford(c.player, ctx, &w, Some(object), true) != Afford::Unpayable
                        })
                        .map(|(k, _)| k as u8)
                        .collect();
                    c.one_of = Some(ways.first().copied().unwrap_or(0));
                    if ways.len() > 1 {
                        let max = ways.len() as u32 - 1;
                        let costs = ways.iter().map(|&k| costs[usize::from(k)].clone()).collect();
                        c.one_of_among = ways;
                        let player = c.player;
                        return Next::Ask(
                            Frame::Cast(c),
                            player,
                            DecisionKind::ChooseNumber { reason: Reason::CostChoice { costs }, min: 0, max },
                        );
                    }
                }
                // 601.2b: each optional additional cost (buyback), announced with the way it's cast.
                if c.ability.is_none() && c.trigger.is_none() {
                    let object = c.object.expect("on the stack");
                    // 702.42a: the entwine cost is chosen with the modes, not asked again.
                    let entwine = self.frame_header(&c).is_some_and(|h| h.entwine);
                    while entwine
                        && self
                            .optional_costs(object)
                            .get(usize::from(c.opt_asked))
                            .is_some_and(|(label, _, _)| label == "entwine")
                    {
                        c.opt_asked += 1;
                    }
                    // 701.59b, 701.68b: a player who can't collect evidence N or blight N can't choose to,
                    // so an optional cost with such a part that can't be paid isn't offered. Any other
                    // optional cost may be announced and the casting is rewound if it can't be paid
                    // (601.2b, 601.2h); its mana is judged with the rest of the total cost (601.2f).
                    let ctx = Ctx { this: object, you: c.player, it: None };
                    while self.optional_costs(object).get(usize::from(c.opt_asked)).is_some_and(|(_, cost, _)| {
                        let parts = Cost { mana: None, ..cost.clone() };
                        parts.parts.iter().any(|p| matches!(p, CostPart::CollectEvidence(_) | CostPart::Blight { .. }))
                            && self.afford(c.player, ctx, &parts, Some(object), true) == Afford::Unpayable
                    }) {
                        c.opt_asked += 1;
                    }
                    if let Some((label, _, _)) = self.optional_costs(object).into_iter().nth(usize::from(c.opt_asked)) {
                        c.opt_asked += 1;
                        c.opt_pending = Some(label.clone());
                        let player = c.player;
                        // 702.174a: with an opponent chosen, one way to pay it for each (in turn order).
                        let max = if self.chooses_opponent(object, &label) {
                            self.gift_opponents(player).len() as u32
                        // 702.157a: any number of times, what could be paid for at most.
                        } else if let Some(cost) = self.repeatable_cost(object, &label) {
                            self.times_payable(player, object, &cost)
                        } else {
                            1
                        };
                        return Next::Ask(
                            Frame::Cast(c),
                            player,
                            DecisionKind::ChooseNumber { reason: Reason::OptionalCost(label), min: 0, max },
                        );
                    }
                }
                // 709.3: the half being cast, recorded on the spell.
                if let Some(CastFace::Half(h)) = c.mode.as_ref().map(|m| m.face) {
                    let object = c.object.expect("on the stack");
                    if !self.state.stack_data(object).is_some_and(|d| d.half != 0) {
                        return Next::Call(
                            Frame::Cast(c),
                            propose(Cause::Cast, vec![Event::Half { object, half: h + 1 }]),
                        );
                    }
                }
                // 716.3b: cast as an Adventure, recorded on the spell.
                if c.mode.as_ref().is_some_and(|m| m.face == CastFace::Adventure) {
                    let object = c.object.expect("on the stack");
                    if !self.state.stack_data(object).is_some_and(|d| d.adventure) {
                        return Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![Event::Adventure { object }]));
                    }
                }
                // 118.9: a named alternative cost is recorded on the spell.
                if let Some(label) = c.mode.as_ref().and_then(|m| m.label.clone()) {
                    let object = c.object.expect("on the stack");
                    if self.state.stack_data(object).is_none_or(|d| d.via.is_none()) {
                        // 702.96a: its text from here on, if this cost changes it.
                        c.via = true;
                        return Next::Call(
                            Frame::Cast(c),
                            propose(Cause::Cast, vec![Event::CastVia { object, label }]),
                        );
                    }
                }
                // 601.3: so is a named permission that sets no cost.
                if let Some(label) = c.mode.as_ref().and_then(|m| m.under.clone()) {
                    let object = c.object.expect("on the stack");
                    if self.state.stack_data(object).is_none_or(|d| d.under.is_none()) {
                        return Next::Call(
                            Frame::Cast(c),
                            propose(Cause::Cast, vec![Event::CastUnder { object, label }]),
                        );
                    }
                }
                if core::mem::take(&mut c.via)
                    && let Some((i, _)) = self.spell_program(c.object.expect("on the stack"))
                {
                    c.key.ability = i;
                }
                // 601.3: a once-each-turn permission or alternative cost this way uses is used up for the turn
                // (rolled back with the cast if it's abandoned).
                if let Some(m) = c.mode.as_mut()
                    && !m.limit.is_empty()
                {
                    let used = core::mem::take(&mut m.limit);
                    let events =
                        used.into_iter().map(|(source, rule)| Event::PermissionUsed { source, rule }).collect();
                    return Next::Call(Frame::Cast(c), propose(Cause::Cast, events));
                }
                // 702.34a: the exile rider is recorded on the spell.
                if c.mode.as_ref().is_some_and(|m| m.exile) {
                    let object = c.object.expect("on the stack");
                    if !self.state.stack_data(object).is_some_and(|d| d.flashback) {
                        return Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![Event::Flashback { object }]));
                    }
                }
                // An ability instance's arguments: its first bindings.
                if !c.args.is_empty() {
                    let object = c.object.expect("on the stack");
                    let e = core::mem::take(&mut c.args)
                        .into_iter()
                        .enumerate()
                        .map(|(i, value)| Event::Bound { object, slot: i as u16, value })
                        .collect();
                    return Next::Call(Frame::Cast(c), propose(Cause::Cast, e));
                }
                c.stage = if c.trigger.is_some() { 11 } else { 2 };
                // 700.2a: the mode is chosen first; 603.3c: a modal triggered ability's too, as it
                // is put on the stack (found by XMage's ModeSelectionTest: triggers never chose).
                if !c.mode_bound
                    && let Some(h) = self.frame_header(&c)
                    && h.modes > 0
                {
                    let player = c.player;
                    // 601.2b: X is announced next, so back here once the mode is bound.
                    if c.trigger.is_none() {
                        c.stage = 1;
                    }
                    // 700.2d: one or more modes: any nonempty set of them, as a bitmask; with a
                    // condition that doesn't hold, one mode (its number, made a mask when bound).
                    // 702.42a: with entwine, a set of modes as usual (one, or N), or all of them.
                    let max = if h.entwine || h.modes_any && !self.modes_single(&c, &h) {
                        (1u32 << h.modes) - 1
                    } else {
                        h.modes
                    };
                    // 700.2b: "choose up to N": a triggered ability may choose no mode.
                    let min = u32::from(!(h.modes_up_to.is_some() && c.trigger.is_some()));
                    // 700.2: no mode left that hasn't been chosen: the triggered ability is removed from the
                    // stack (Monument to Endurance's and Demonic Pact's rulings).
                    if c.trigger.is_some() && self.mode_sets(&c, min, max).is_empty() {
                        return self.abandon_cast();
                    }
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseNumber { reason: Reason::Mode, min, max },
                    );
                }
                // 601.2b, 602.2b: announce the value of X (a spell's mana cost, or an activation
                // cost).
                let ability_x = c.ability.is_some_and(|i| {
                    matches!(self.db.def(c.key.card).abilities.get(i as usize).map(Ability::unhidden),
                        Some(Ability::Activated { cost, .. }) if cost.mana.as_ref().is_some_and(|m| m.x > 0))
                });
                // 602.2b, 107.14, 119.4: an activation cost paying X {E} or X life ("Pay X {E},
                // Sacrifice this land: …") announces X too; it is at most what the player has
                // (found by an energy batch: X stayed 0).
                // 601.2b: so does a spell's additional cost, or the alternative cost it's cast for.
                // (`spell_or_ability`: not a special action's cost, 116.1, as `PayFrame`'s.)
                let (parts, spell_or_ability) = self.frame_cost_parts(&c);
                let part_x = self.most_x_of_parts(c.player, c.from, &parts, spell_or_ability);
                // (A cost with X in its mana too announces that one X, below.)
                let spell_x = c.ability.is_none() && self.db.def(c.key.card).mana_cost.is_some_and(|m| m.x > 0);
                // 107.3a-b: cast for an alternative cost that has X ("exile a green card with mana value
                // X"), X is announced for that cost, not for the mana cost it replaces.
                let alternative_x = c.ability.is_none()
                    && c.mode.as_ref().and_then(|m| m.alt.as_ref()).is_some_and(|a| {
                        a.mana.as_ref().is_none_or(|m| m.x == 0)
                            && self.most_x_of_parts(c.player, c.from, &a.parts, true).is_some()
                    });
                if let Some(max) = part_x
                    && !ability_x
                    && (!spell_x || alternative_x)
                {
                    let player = c.player;
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseNumber { reason: Reason::ChooseX, min: 0, max },
                    );
                }
                // An additional cost that exiles X cards: X is at most the cards there are.
                let exile_x = c
                    .ability
                    .is_none()
                    .then(|| self.header(c.key).and_then(|p| p.header.additional_cost.clone()))
                    .flatten()
                    .and_then(|cost| {
                        cost.parts.iter().find_map(|p| match p {
                            CostPart::ExileX { from, .. } => Some(from.clone()),
                            _ => None,
                        })
                    });
                if let Some(from) = exile_x {
                    let ctx = Ctx { this: c.from, you: c.player, it: None };
                    let max = self.eval(ctx, &[], &from).objects().len() as u32;
                    let player = c.player;
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseNumber { reason: Reason::ChooseX, min: 0, max },
                    );
                }
                // 107.3b: cast paying neither its mana cost nor an alternative cost that includes X
                // ("without paying its mana cost", Omniscience's {0}), the only legal X is 0: not
                // asked (found checking Omniscience: X was offered and never paid).
                let x_unpaid = c.ability.is_none()
                    && (c.free
                        || c.mode
                            .as_ref()
                            .and_then(|m| m.alt.as_ref())
                            .is_some_and(|a| a.mana.as_ref().is_none_or(|m| m.x == 0)));
                // 601.2b, 702.33a: a kicker cost with X (Verdeloth's "Kicker {X}"), announced kicked:
                // X is chosen with it (and is part of an additional cost, so paid even when the
                // spell is cast without paying its mana cost).
                let kicker_x = c.ability.is_none()
                    && c.object.is_some_and(|o| self.kicked(o) && self.kicker_cost(o).is_some_and(|k| k.x > 0));
                // 601.2b, 107.3: an alternative cost with X ("Foretell {X}{X}{W}" on a card whose mana
                // cost has none: Starnheim Unleashed) announces X too.
                let alt_x = c.ability.is_none()
                    && c.mode
                        .as_ref()
                        .and_then(|m| m.alt.as_ref())
                        .and_then(|a| a.mana.as_ref())
                        .is_some_and(|m| m.x > 0);
                // 601.2b: a spell's additional cost with X in its mana ("waterbend {X}"), paid however the spell is.
                let additional_x = c.ability.is_none()
                    && self
                        .header(c.key)
                        .and_then(|p| p.header.additional_cost.clone())
                        .and_then(|a| a.mana)
                        .is_some_and(|m| m.x > 0);
                if ability_x
                    || kicker_x
                    || alt_x
                    || additional_x
                    || (!x_unpaid && c.ability.is_none() && self.db.def(c.key.card).mana_cost.is_some_and(|m| m.x > 0))
                {
                    // (Mana with a spending restriction too: what it may pay is judged as it's paid, 106.6.)
                    let pool = self.state.player(c.player).mana.len() as u32;
                    let sources = self.mana_abilities(c.player).len() as u32;
                    let max = pool + if self.mana_can_grow() { 4 * sources } else { sources };
                    // A source may make more than one mana; 702.51a, 702.66a: a creature tapped for
                    // convoke or a card exiled for delve pays for X too.
                    let spell = c.object.filter(|_| c.ability.is_none()).and_then(|o| self.chars(o));
                    let has = |k: &str| spell.as_ref().is_some_and(|ch| ch.has(k));
                    let convoke = if has("convoke") {
                        let mine = |&&o: &&ObjectId| {
                            self.state.object(o).is_some_and(|x| !x.tapped)
                                && self
                                    .chars(o)
                                    .is_some_and(|ch| ch.is(CardType::Creature) && ch.controller == c.player)
                        };
                        self.state.battlefield().iter().filter(mine).count() as u32
                    } else {
                        0
                    };
                    let convoke =
                        convoke + if has("improvise") { self.untapped_artifacts(c.player).len() as u32 } else { 0 };
                    let delve = if has("delve") { self.state.player(c.player).graveyard.len() as u32 } else { 0 };
                    // 701.67a: "waterbend {X}": each untapped artifact or creature pays for one of it.
                    let bend = if parts.iter().any(|p| matches!(p, CostPart::Waterbend(_))) {
                        let mine = |&&o: &&ObjectId| {
                            self.state.object(o).is_some_and(|x| !x.tapped)
                                && self.chars(o).is_some_and(|ch| {
                                    ch.controller == c.player
                                        && (ch.is(CardType::Artifact) || ch.is(CardType::Creature))
                                })
                        };
                        self.state.battlefield().iter().filter(mine).count() as u32
                    } else {
                        0
                    };
                    let max = max.max(self.mana_potential(c.player)) + convoke + delve + bend;
                    // 601.2f: reductions may pay part of it (targets are chosen after: the best ones).
                    let less = if c.ability.is_some() {
                        let act = crate::chars::Activation { card: c.key.card, ability: c.ability, object: None };
                        (-self.ability_cost_change(c.from, Some(act)).0).max(0) as u32
                    } else {
                        0
                    };
                    let reduced = c.object.filter(|_| c.ability.is_none()).map_or(less, |o| {
                        self.casting_probe.set(Some(o));
                        self.target_pricing.set(Some(c.player));
                        let n = self.cost_change(o);
                        self.target_pricing.set(None);
                        self.casting_probe.set(None);
                        (-n).max(0) as u32
                    });
                    let max = (max + reduced).min(part_x.unwrap_or(u32::MAX));
                    let player = c.player;
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseNumber { reason: Reason::ChooseX, min: 0, max },
                    );
                }
                Next::Keep(Frame::Cast(c))
            }
            // 601.2c: targets, one slot at a time.
            2 => {
                let object = c.object.expect("on the stack");
                // 601.2d: announcing a division, one target at a time (the last gets the rest).
                if let Some((slot, shares, left, amount)) = c.dividing.clone() {
                    if left.len() <= 1 {
                        let mut shares = shares;
                        shares.extend(left.first().map(|&t| (t, amount)));
                        c.dividing = None;
                        let bind = self.frame_targets(&c)[slot as usize].shares.expect("shares").0;
                        let e = Event::Bound { object, slot: bind, value: Value::Shares(shares) };
                        return Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![e]));
                    }
                    let max = amount - (left.len() as u32 - 1);
                    let player = c.player;
                    let kind = DecisionKind::ChooseNumber { reason: Reason::Divide(left[0]), min: 1, max };
                    return Next::Ask(Frame::Cast(c), player, kind);
                }
                let targets = self.frame_targets(&c);
                if let Some(t) = targets.get(c.slot as usize) {
                    // An ability's `this` is its source (arch: engine.interp.context).
                    let this = if c.ability.is_some() { c.from } else { object };
                    let ctx = Ctx { this, you: c.player, it: None };
                    // The set may name what the trigger's pattern bound ("target creature that
                    // player controls") or an earlier slot's target: read the bindings so far, as
                    // the legality checks on resolution do (608.2b).
                    let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                    let mut among = target_candidates(self, ctx, &env, &t.from);
                    // 115.5: a spell or ability on the stack can't target itself (census c3:
                    // Spellskite could choose its own ability).
                    among.retain(|x| !c.picked.contains(x) && *x != TargetChoice::Object(object));
                    // "For each player, up to one target that player controls (owns)": not one whose
                    // player already has a target in this slot.
                    if t.one_each != 0 {
                        let whose = |x: &TargetChoice| self.target_whose(t.one_each, x);
                        let taken: Vec<PlayerId> = c.picked.iter().filter_map(whose).collect();
                        among.retain(|x| whose(x).is_none_or(|p| !taken.contains(&p)));
                    }
                    // "Any number of target … with total mana value N or less": not one that would
                    // take the targets' total above N.
                    if let Some((kind, cap)) = &t.total {
                        let cap = self.eval(ctx, &env, cap).int();
                        let v = |x: &TargetChoice| match x {
                            TargetChoice::Object(o) => self.total_value(*kind, *o),
                            TargetChoice::Player(_) => 0,
                        };
                        let sum: i64 = c.picked.iter().map(v).sum();
                        among.retain(|x| sum + v(x) <= cap);
                    }
                    // 601.2c, 201.2b: targets related to each other ("with different names", "from a
                    // single graveyard"): only one related so to each target chosen before it.
                    if !t.among.is_empty() {
                        let obj = |x: &TargetChoice| match x {
                            TargetChoice::Object(o) => Some(*o),
                            TargetChoice::Player(_) => None,
                        };
                        among.retain(|x| {
                            obj(x).is_none_or(|o| {
                                self.among_alone(&t.among, o)
                                    && c.picked.iter().filter_map(obj).all(|p| self.among_ok(ctx, &env, &t.among, o, p))
                            })
                        });
                    }
                    // "another target" (115.3): not what the named earlier slots chose.
                    if !t.other_than.is_empty() {
                        let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                        for b in &t.other_than {
                            // A single target is bound as the object or player; several as a list.
                            let taken: Vec<TargetChoice> = match env.get(b.0 as usize) {
                                Some(Value::Targets(v)) => v.clone(),
                                Some(Value::Object(o)) => alloc::vec![TargetChoice::Object(*o)],
                                Some(Value::Player(p)) => alloc::vec![TargetChoice::Player(*p)],
                                _ => Vec::new(),
                            };
                            among.retain(|x| !taken.contains(x));
                        }
                    }
                    let (player, slot) = (c.player, c.slot);
                    // 601.2c: a computed number of targets, from the bindings so far (X announced).
                    let mut t = t.clone();
                    // A slot of exactly one target is answered by it alone (`handle_cast`); one whose
                    // computed number is one is a slot of several (Heliod's Intervention for X = 1).
                    let single = t.min == 1 && t.max == 1 && t.count.is_none();
                    if let Some((n, exact)) = &t.count {
                        let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                        let n = self.eval(ctx, &env, n).int().clamp(0, 255) as u32;
                        t.max = n;
                        if *exact {
                            t.min = n;
                        }
                    }
                    // 601.2d: each target of an uneven division receives at least one, so there
                    // are at most as many targets as there is to divide.
                    if let Some(q) = &t.divide
                        && !t.evenly
                    {
                        let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                        let amount = self.eval(ctx, &env, q).int().max(0) as u32;
                        if amount < t.min {
                            return self.abandon_cast();
                        }
                        t.max = t.max.min(amount);
                    }
                    if single {
                        if among.is_empty() {
                            return self.abandon_cast();
                        }
                        return Next::Ask(
                            Frame::Cast(c),
                            player,
                            DecisionKind::ChooseTarget { slot, among, can_stop: false },
                        );
                    }
                    let n = c.picked.len() as u32;
                    if n >= t.max || (among.is_empty() && n >= t.min) {
                        return self.finish_slot(c, object);
                    }
                    if among.is_empty() {
                        return self.abandon_cast();
                    }
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseTarget { slot, among, can_stop: n >= t.min },
                    );
                }
                c.stage = 3;
                Next::Keep(Frame::Cast(c))
            }
            // A triggered ability has no cost.
            3 if c.trigger.is_some() => {
                c.stage = 4;
                self.last_pay = Some(true);
                Next::Keep(Frame::Cast(c))
            }
            // 601.2f–h: total cost, then pay it.
            3 => {
                let object = c.object.expect("on the stack");
                let mut activation = false;
                let mut power_up = false;
                // The optional costs' parts with their keyword instances' bindings.
                let mut scoped: Vec<(CostPart, Vec<Value>)> = Vec::new();
                let cost = match c.ability {
                    None => {
                        let mut cost = self
                            .header(c.key)
                            .and_then(|p| p.header.additional_cost.clone())
                            .or_else(|| self.card_additional_cost(c.key.card))
                            .unwrap_or_default();
                        let alt = c.mode.as_ref().and_then(|m| m.alt.clone());
                        let mut added = ManaCost::default();
                        // 601.2f: the additional cost's own mana ("waterbend {X}"), its X the announced one.
                        if let Some(am) = cost.mana.take() {
                            added.add(&am);
                        }
                        // 601.2f: the kicker cost, an additional cost (702.33a).
                        if self.kicked(object)
                            && let Some(k) = self.kicker_cost(object)
                        {
                            for _ in 0..self.times_kicked(object) {
                                added.add(&k);
                            }
                        }
                        // 601.2f: the optional additional costs paid (buyback).
                        let paid = self.state.stack_data(object).map(|d| d.optional.clone()).unwrap_or_default();
                        for (label, oc, env) in self.optional_costs(object) {
                            for _ in paid.iter().filter(|l| **l == label) {
                                if let Some(om) = &oc.mana {
                                    added.add(om);
                                }
                                let parts = tcg_ir::unbound(&oc.parts);
                                scoped.extend(parts.iter().map(|p| (p.clone(), env.clone())));
                                cost.parts.extend(parts);
                            }
                        }
                        // 118.8: the additional cost of this way of casting it (retrace, 702.81a).
                        if let Some(extra) = c.mode.as_ref().and_then(|m| m.extra.as_ref()) {
                            if let Some(em) = &extra.mana {
                                added.add(em);
                            }
                            cost.parts.extend(tcg_ir::unbound(&extra.parts));
                        }
                        // 700.2h, 702.172a: the costs of the modes chosen (spree).
                        if let Some(p) = self.header(c.key) {
                            for mc in self.chosen_mode_costs(object, &p.header) {
                                if let Some(m) = &mc.mana {
                                    added.add(m);
                                }
                                cost.parts.extend(tcg_ir::unbound(&mc.parts));
                            }
                        }
                        // 601.2f: extra generic from the choices made (Fireball).
                        if let Some(e) = self.header(c.key).and_then(|p| p.header.extra_generic.clone()) {
                            let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                            added.generic +=
                                self.eval(Ctx { this: object, you: c.player, it: None }, &env, &e).int().max(0) as u32;
                        }
                        // 601.2f: additional costs other effects add (paid by the caster, 119.4).
                        for extra in self.cost_additions(object) {
                            if let Some(em) = &extra.mana {
                                added.add(em);
                            }
                            cost.parts.extend(tcg_ir::unbound(&extra.parts));
                        }
                        let m = match (&alt, c.free) {
                            // 118.9d, 903.8: "without paying its mana cost" is an alternative cost of {0};
                            // cost increases and the commander tax still apply (census c5: Geode Golem).
                            (_, true) => self.total_from(object, ManaCost::default(), &added),
                            // 118.9: an alternative cost instead of the mana cost.
                            (Some(a), false) => {
                                // (What its parts are paid with is recorded on the spell: `Bind::ALT`.)
                                cost.parts.extend(tcg_ir::alt_bound(&a.parts));
                                self.total_from(object, a.mana.unwrap_or_default(), &added)
                            }
                            (None, false) => {
                                let m = self.chars(object).and_then(|x| x.mana_cost).unwrap_or_default();
                                self.total_from(object, m, &added)
                            }
                        };
                        cost.mana = Some(m);
                        cost
                    }
                    Some(i) => match self.db.def(c.key.card).abilities[i as usize].unhidden() {
                        // 602.2b: with the changes to its source's activated abilities.
                        // A keyword's cost parameter (plot, equip, cycling): fixed with the instance's
                        // arguments, its first bindings, before the changes apply to its generic part.
                        // 116.1: a special action's cost isn't an activation cost.
                        Ability::Activated { cost, opts, .. }
                            if cost.parts.iter().any(|p| {
                                matches!(p, CostPart::Given(_))
                                    || (matches!(p, CostPart::Mana(_)) && self.db.is_keyword_holder(c.key.card))
                            }) =>
                        {
                            let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                            let ctx = Ctx { this: c.from, you: c.player, it: None };
                            activation = !opts.special;
                            power_up = opts.power_up;
                            self.fix_cost(ctx, &env, cost.clone())
                        }
                        Ability::Activated { cost, opts, .. } => {
                            activation = !opts.special;
                            power_up = opts.power_up;
                            cost.clone()
                        }
                        _ => Cost::default(),
                    },
                };
                let cost = match cost.parts.iter().position(|p| matches!(p, CostPart::OneOf(_))) {
                    Some(at) => super::mana::one_of_ways(&cost, at).swap_remove(usize::from(c.one_of.unwrap_or(0))),
                    None => cost,
                };
                let this = if c.ability.is_some() { c.from } else { object };
                let ctx = Ctx { this, you: c.player, it: None };
                // A computed generic amount (Prototype Portal's X = a mana value) is mana: it's
                // fixed now and added to the generic part (601.2f).
                let mut cost = cost;
                // 107.3: each {X} of an activation cost is the announced value.
                if let Some(m) = cost.mana.as_mut()
                    && m.x > 0
                {
                    let x = m.x * self.state.stack_data(object).map_or(0, |d| d.x);
                    // 602.2b, 601.2f: "spend only black mana on X", as a spell's (`total_from`).
                    let color =
                        c.ability.and_then(|i| match self.db.def(c.key.card).abilities[i as usize].unhidden() {
                            Ability::Activated { program, .. } => program.header.x_color,
                            _ => None,
                        });
                    match color {
                        Some(k) => m.colored[usize::from(k)] += x,
                        None => m.generic += x,
                    }
                    m.x = 0;
                }
                let extra: u32 = cost
                    .parts
                    .iter()
                    .map(|p| match p {
                        CostPart::GenericMana(e) => self.eval(ctx, &[], e).int().max(0) as u32,
                        _ => 0,
                    })
                    .sum();
                if cost.parts.iter().any(|p| matches!(p, CostPart::GenericMana(_))) {
                    cost.parts.retain(|p| !matches!(p, CostPart::GenericMana(_)));
                    let mut m = cost.mana.unwrap_or_default();
                    m.generic += extra;
                    cost.mana = Some(m);
                }
                // 601.2b: "exile X cards" with the announced X.
                let announced = self.state.stack_data(object).map_or(0, |d| d.x);
                for p in cost.parts.iter_mut() {
                    if let CostPart::ExileX { bind, from } = p {
                        *p = CostPart::ExileFrom { bind: *bind, from: from.clone(), count: announced };
                    }
                    // 701.67a: "waterbend {X}", its {X} now the announced generic mana.
                    if let CostPart::Waterbend(e) = p
                        && *e == tcg_ir::Expr::X
                    {
                        *e = tcg_ir::Expr::Int(i64::from(announced));
                    }
                }
                // 601.2f: a mana cost given by an expression is fixed now.
                let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                let mut added = Vec::new();
                cost.parts.retain(|p| match p {
                    // Known now: fixed; else it depends on another part of this cost (the card
                    // it exiles) and is added once that's paid.
                    CostPart::Mana(e) => match self.eval(ctx, &env, e) {
                        Value::Mana(_) => {
                            added.push(self.eval(ctx, &env, e));
                            false
                        }
                        _ => true,
                    },
                    _ => true,
                });
                for v in added {
                    if let Value::Mana(c) = v {
                        let mut m = cost.mana.unwrap_or_default();
                        m.add(&c);
                        cost.mana = Some(m);
                    }
                }
                // 601.2f: reductions apply to the whole cost, what was announced for {X} included
                // (702.193a: power-up's first; the order is the player's, and the generic changes
                // commute with it).
                if power_up {
                    cost = self.power_up_cost(c.from, &cost);
                }
                if activation {
                    let act = crate::chars::Activation { card: c.key.card, ability: c.ability, object: Some(object) };
                    cost = self.ability_cost(c.from, Some(act), &cost);
                }
                let mut pay = PayFrame::new(c.player, Some(object), ctx, &cost, true, false);
                // 702.51a: convoke applies to a spell's total cost (702.51b), not to an ability's.
                pay.convoke = c.ability.is_none() && self.chars(object).is_some_and(|ch| ch.has("convoke"));
                pay.improvise = c.ability.is_none() && self.chars(object).is_some_and(|ch| ch.has("improvise"));
                pay.delve = c.ability.is_none() && self.chars(object).is_some_and(|ch| ch.has("delve"));
                pay.subject = Some(ctx.this);
                // 116.1: a special action's cost (plot, foretell) isn't an activated ability's.
                pay.spell_or_ability = c.ability.is_none() || activation;
                pay.wild = c.wild.max(self.wild_mana(c.player, Some(ctx.this)));
                pay.env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                // Each optional cost's part is read with its keyword's bindings: the frame's first
                // part equal to it not yet given some (the cost changes above don't rewrite parts
                // that choose objects).
                for (part, env) in scoped {
                    let at = pay
                        .parts
                        .iter()
                        .find(|(i, p)| *p == part && !pay.part_env.iter().any(|(j, _)| j == i))
                        .map(|(i, _)| *i);
                    if let Some(i) = at {
                        pay.part_env.push((i, env));
                    }
                }
                c.stage = 4;
                self.last_pay = None;
                Next::Call(Frame::Cast(c), Frame::Pay(Box::new(pay)))
            }
            // 601.2i (602.2b for an ability): it becomes cast or activated.
            _ => {
                if self.last_pay.take() != Some(true) {
                    return self.abandon_cast();
                }
                self.state.commit_scope();
                // 700.13: casting a spell, activating an ability or putting a triggered ability on the
                // stack that targets an opponent or what is theirs commits a crime (once, however many
                // such targets: the rulings of the crime cards).
                let crime = c.object.filter(|&o| self.is_crime(c.player, o)).map(|o| Event::KeywordAction {
                    player: c.player,
                    action: "commit-crime".into(),
                    object: Some(o),
                    with: None,
                });
                if c.trigger.is_some() {
                    return match crime {
                        Some(e) => Next::Then(propose(Cause::Procedure, vec![e])),
                        None => Next::Pop,
                    };
                }
                let object = c.object.expect("on the stack");
                // 116: a special action's effect happens now, without the stack (or a trigger
                // on activating: it isn't an activated ability being activated).
                if let Some(i) = c.ability
                    && matches!(self.db.def(c.key.card).abilities.get(usize::from(i)).map(Ability::unhidden),
                        Some(Ability::Activated { opts, .. }) if opts.special)
                {
                    return Next::Then(Frame::Resolve { object, stage: 0, began: self.state.log().len() });
                }
                let e = if c.ability.is_some() {
                    Event::Activated { ability: object }
                } else {
                    Event::Cast { spell: object }
                };
                let mut events = vec![e];
                events.extend(crime);
                // 702.193a: a power-up ability is remembered as activated, by this object (how many
                // times: Wonder Man's "an additional time").
                if let Some(i) = c.ability
                    && matches!(self.db.def(c.key.card).abilities.get(usize::from(i)).map(Ability::unhidden),
                        Some(Ability::Activated { opts, .. }) if opts.power_up)
                {
                    let name = crate::chars::power_up_name(i);
                    let times = self.state.designation(c.from, &name).unwrap_or(0) + 1;
                    events.push(Event::Designate { object: c.from, name, value: Some(times) });
                }
                // 702.177a: so is an exhaust ability.
                if let Some(i) = c.ability
                    && matches!(self.db.def(c.key.card).abilities.get(usize::from(i)).map(Ability::unhidden),
                        Some(Ability::Activated { opts, .. }) if opts.exhaust)
                {
                    let name = crate::chars::exhaust_name(i);
                    events.push(Event::Designate { object: c.from, name, value: Some(1) });
                }
                // 723.3c: casting a prepare spell's copy unprepares its permanent as it becomes cast.
                if c.ability.is_none()
                    && let Some(perm) = self.state.prepare_copy_of(c.from)
                    && self.state.prepared(perm)
                {
                    events.push(Event::Unprepare { object: perm });
                }
                Next::Then(propose(Cause::Cast, events))
            }
        }
    }

    /// 700.13: whether the spell or ability `object`, controlled by `player`, targets an opponent (every
    /// other player), a permanent, spell or ability an opponent controls, or a card in an opponent's
    /// graveyard. Only its targets as first chosen count (the ruling: changing them later doesn't).
    fn is_crime(&self, player: PlayerId, object: ObjectId) -> bool {
        let Some(d) = self.state.stack_data(object) else { return false };
        d.targets.iter().flatten().any(|t| match t {
            TargetChoice::Player(p) => *p != player,
            TargetChoice::Object(o) => match self.state.object(*o) {
                Some(x) if x.zone == Zone::Graveyard => x.owner != player,
                Some(x) if matches!(x.zone, Zone::Battlefield | Zone::Stack) => self.controller(*o) != player,
                _ => false,
            },
        })
    }

    /// 601.2c, 608.2b: the player a target of a `:one-each` slot belongs to: its owner (2), else its
    /// controller; a player target, that player.
    pub(crate) fn target_whose(&self, one_each: u8, x: &TargetChoice) -> Option<PlayerId> {
        match x {
            TargetChoice::Object(o) => {
                self.state.object(*o).map(|ob| if one_each == 2 { ob.owner } else { self.controller(*o) })
            }
            TargetChoice::Player(p) => Some(*p),
        }
    }

    /// 601.2c–d: a multi-target slot is complete: bind its targets, then its division.
    pub(super) fn finish_slot(&mut self, mut c: Box<CastFrame>, object: ObjectId) -> Next {
        let t = self.frame_targets(&c)[c.slot as usize].clone();
        let picked = core::mem::take(&mut c.picked);
        let slot = c.slot;
        c.slot += 1;
        let mut events = vec![Event::Bound { object, slot: t.bind.0, value: Value::Targets(picked.clone()) }];
        // 608.2b: whose each target was as it was targeted, for the recheck on resolution.
        if let Some(w) = t.whose {
            let whose = picked.iter().map(|x| self.target_whose(t.one_each, x).unwrap_or(c.player)).collect();
            events.push(Event::Bound { object, slot: w.0, value: Value::Players(whose) });
        }
        if let (Some(q), Some(sh)) = (&t.divide, t.shares) {
            let this = if c.ability.is_some() { c.from } else { object };
            let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
            let amount = self.eval(Ctx { this, you: c.player, it: None }, &env, q).int().max(0) as u32;
            if t.evenly || picked.len() <= 1 {
                let each = if t.evenly { amount.checked_div(picked.len() as u32).unwrap_or(0) } else { amount };
                events.push(Event::Bound {
                    object,
                    slot: sh.0,
                    value: Value::Shares(picked.iter().map(|&p| (p, each)).collect()),
                });
            } else {
                c.dividing = Some((slot, Vec::new(), picked, amount));
            }
        }
        Next::Call(Frame::Cast(c), propose(Cause::Cast, events))
    }

    /// 734: reverse the whole announcement.
    pub(super) fn abandon_cast(&mut self) -> Next {
        self.state.rollback_scope();
        Next::Pop
    }

    pub(crate) fn handle_cast(&mut self, mut c: Box<CastFrame>, r: Response) -> Next {
        match r {
            // A multi-target slot: one more target (bound when the slot ends).
            Response::Target(t)
                if self
                    .frame_targets(&c)
                    .get(c.slot as usize)
                    .is_some_and(|x| !(x.min == 1 && x.max == 1 && x.count.is_none())) =>
            {
                let object = c.object.expect("on the stack");
                c.picked.push(t);
                let e = Event::BecameTarget { object, slot: c.slot, target: t };
                Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![e]))
            }
            Response::Done => {
                let object = c.object.expect("on the stack");
                self.finish_slot(c, object)
            }
            Response::Number(n) if c.dividing.is_some() => {
                let (slot, mut shares, mut left, amount) = c.dividing.take().expect("dividing");
                shares.push((left.remove(0), n));
                c.dividing = Some((slot, shares, left, amount - n));
                Next::Keep(Frame::Cast(c))
            }
            Response::Target(t) => {
                let object = c.object.expect("on the stack");
                let slot = c.slot;
                c.slot += 1;
                let e = Event::BecameTarget { object, slot, target: t };
                // Header binding of the target slot.
                let bind = self.frame_targets(&c).get(slot as usize).map_or(slot, |t| t.bind.0);
                let v = match t {
                    TargetChoice::Object(o) => Value::Object(o),
                    TargetChoice::Player(p) => Value::Player(p),
                };
                let b = Event::Bound { object, slot: bind, value: v };
                Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![e, b]))
            }
            // 601.2b: an optional additional cost paid or not.
            Response::Number(n) if c.opt_pending.is_some() => {
                let label = c.opt_pending.take().expect("pending");
                if n == 0 {
                    return Next::Keep(Frame::Cast(c));
                }
                let object = c.object.expect("on the stack");
                let mut events = vec![Event::OptionalCost { object, label: label.clone() }];
                // 702.157a: once for each time it's paid.
                if self.repeatable_cost(object, &label).is_some() {
                    events.resize(n as usize, Event::OptionalCost { object, label: label.clone() });
                }
                if self.chooses_opponent(object, &label)
                    && let Some(p) = self.gift_opponents(c.player).get(n as usize - 1)
                {
                    events.push(Event::OptionalCost { object, label: alloc::format!("{label}:{}", p.0) });
                }
                Next::Call(Frame::Cast(c), propose(Cause::Cast, events))
            }
            // 601.2b: which of the costs.
            Response::Number(n) if !c.one_of_among.is_empty() => {
                c.one_of = c.one_of_among.get(n as usize).copied();
                c.one_of_among.clear();
                Next::Keep(Frame::Cast(c))
            }
            // 702.33a: kicked or not.
            Response::Number(n) if c.kick_pending => {
                c.kick_pending = false;
                if n == 0 {
                    return Next::Keep(Frame::Cast(c));
                }
                let object = c.object.expect("on the stack");
                Next::Call(Frame::Cast(c), propose(Cause::Cast, (0..n).map(|_| Event::Kicked { object }).collect()))
            }
            // 601.2b: the way it's cast.
            Response::Number(n) if c.ability.is_none() && c.mode.is_none() && c.modes.len() > 1 => {
                c.mode = c.modes.get(n as usize).cloned();
                Next::Keep(Frame::Cast(c))
            }
            // 700.2b: a modal triggered ability with no mode chosen is removed from the stack.
            Response::Number(0)
                if !c.mode_bound && c.trigger.is_some() && self.frame_header(&c).is_some_and(|h| h.modes > 0) =>
            {
                self.abandon_cast()
            }
            Response::Number(n) if !c.mode_bound && self.frame_header(&c).is_some_and(|h| h.modes > 0) => {
                let object = c.object.expect("on the stack");
                c.mode_bound = true;
                let h = self.frame_header(&c).expect("a header");
                // 702.42a: all modes instead of the number specified is the entwine cost chosen
                // (paid with the others, 601.2f-h).
                let all = (1u32 << h.modes) - 1;
                let entwined = h.entwine && n == all && n.count_ones() != u32::from(h.modes_count.unwrap_or(1));
                let n = if !h.entwine && h.modes_any && self.modes_single(&c, &h) { 1u32 << (n.max(1) - 1) } else { n };
                let bind = h.mode.expect("mode binding").0;
                let mut events = vec![Event::Bound { object, slot: bind, value: Value::Int(i64::from(n)) }];
                if entwined {
                    events.push(Event::OptionalCost { object, label: "entwine".into() });
                }
                // 700.2: remembered for "choose one that hasn't been chosen" (it stays chosen if the ability is
                // countered: Demonic Pact's ruling).
                if h.unchosen.is_some() {
                    let modes = if h.modes_any || h.entwine { n } else { 1u32 << (n.max(1) - 1) };
                    events.push(Event::ModesChosen { source: c.from, ability: c.key.ability, modes });
                }
                Next::Call(Frame::Cast(c), propose(Cause::Cast, events))
            }
            Response::Number(x) => {
                let object = c.object.expect("on the stack");
                Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![Event::ChooseX { object, x }]))
            }
            Response::Cancel => self.abandon_cast(),
            other => unreachable!("cast response {other:?}"),
        }
    }
}

impl Game {
    /// 601.2b: the optional additional costs of a spell (`optional-cost`), by name, fixed with
    /// their bindings (a keyword's cost parameter), and those bindings: its other parts are read
    /// with them when paid (`PayFrame::part_env`).
    pub(crate) fn optional_costs(&self, spell: ObjectId) -> Vec<(alloc::string::String, Cost, Vec<Value>)> {
        let mut out: Vec<(alloc::string::String, Cost, Vec<Value>)> = Vec::new();
        for (m, ctx, env) in self.legal_mods_env(crate::chars::Subject::Object(spell)) {
            if let tcg_ir::Mod::OptionalCost { cost, label, .. } = m
                && ctx.this == spell
                && !out.iter().any(|(l, _, _)| *l == label)
            {
                let fixed = self.fix_cost(ctx, &env, cost);
                out.push((label, fixed, env));
            }
        }
        out
    }

    /// 702.174a: whether paying this optional cost of the spell is choosing an opponent.
    fn chooses_opponent(&self, spell: ObjectId, name: &str) -> bool {
        self.legal_mods_env(crate::chars::Subject::Object(spell)).iter().any(|(m, ctx, _)| {
            ctx.this == spell && matches!(m, tcg_ir::Mod::OptionalCost { label, opponent: true, .. } if label == name)
        })
    }

    /// 702.157a: this optional cost of the spell, if it may be paid any number of times.
    fn repeatable_cost(&self, spell: ObjectId, name: &str) -> Option<Cost> {
        let repeatable = self.legal_mods_env(crate::chars::Subject::Object(spell)).iter().any(|(m, ctx, _)| {
            ctx.this == spell && matches!(m, tcg_ir::Mod::OptionalCost { label, repeatable: true, .. } if label == name)
        });
        self.optional_costs(spell).into_iter().find(|(l, _, _)| repeatable && l == name).map(|(_, c, _)| c)
    }

    /// 601.2b: the most times `p` could pay this additional cost of the spell, its other costs aside.
    fn times_payable(&self, p: PlayerId, spell: ObjectId, cost: &Cost) -> u32 {
        // The mana bounds it when it has some; a cost of cards or permanents runs out of them (the
        // number is a bound for one that never would).
        let each = cost.mana.map_or(0, |m| m.mana_value());
        let most = self.mana_potential(p).checked_div(each).unwrap_or(100);
        let ctx = Ctx { this: spell, you: p, it: None };
        let mut times = Cost::default();
        for n in 0..most {
            if let Some(m) = &cost.mana {
                times.mana.get_or_insert_default().add(m);
            }
            // N times a cost's cards are that many different cards (118.3).
            if n == 0 {
                times.parts = cost.parts.clone();
            } else {
                for (t, one) in times.parts.iter_mut().zip(&cost.parts) {
                    match (t, one) {
                        (CostPart::Sacrifice { count, .. }, CostPart::Sacrifice { count: c, .. })
                        | (CostPart::Discard { count, .. }, CostPart::Discard { count: c, .. })
                        | (CostPart::ExileFrom { count, .. }, CostPart::ExileFrom { count: c, .. })
                        | (CostPart::ReturnToHand { count, .. }, CostPart::ReturnToHand { count: c, .. })
                        | (CostPart::TapUntapped { count, .. }, CostPart::TapUntapped { count: c, .. }) => *count += c,
                        (CostPart::PayLife(count), CostPart::PayLife(c)) => *count += c,
                        // 107.14 ("Replicate—Pay {E}{E}{E}").
                        (CostPart::PayEnergy(tcg_ir::Expr::Int(count)), CostPart::PayEnergy(tcg_ir::Expr::Int(c))) => {
                            *count += c
                        }
                        _ => {}
                    }
                }
            }
            if self.afford(p, ctx, &times, Some(spell), true) == Afford::Unpayable {
                return n;
            }
        }
        most
    }

    /// The opponents of `p`, in turn order.
    fn gift_opponents(&self, p: PlayerId) -> Vec<PlayerId> {
        self.state.turn_order_from(p).into_iter().filter(|q| *q != p).collect()
    }

    /// 702.33a: the kicker cost of a spell (its first kicker ability's). Recorded bound: a second
    /// kicker cost (702.33b, f) isn't offered. Multikicker's is a kicker cost (702.33c).
    pub(crate) fn kicker_cost(&self, spell: ObjectId) -> Option<ManaCost> {
        self.chars(spell)?.abilities.iter().find_map(|a| match (&a.def, a.args.first()) {
            (crate::chars::AbilityRef::Keyword(k), Some(Value::Mana(m))) if k == "kicker" || k == "multikicker" => {
                Some(*m)
            }
            _ => None,
        })
    }

    /// 702.33c: the spell's kicker cost may be paid any number of times.
    fn multikicker(&self, spell: ObjectId) -> bool {
        self.chars(spell).is_some_and(|c| c.has("multikicker"))
    }

    /// 702.126a: the artifacts `p` could tap for improvise.
    pub(crate) fn untapped_artifacts(&self, p: PlayerId) -> Vec<ObjectId> {
        let mine = |&o: &ObjectId| {
            self.state.object(o).is_some_and(|x| !x.tapped)
                && self.chars(o).is_some_and(|c| c.is(CardType::Artifact) && c.controller == p)
        };
        self.state.battlefield().iter().copied().filter(mine).collect()
    }

    /// 702.33d: `o` is a kicked spell, or a permanent that was one (702.33e: abilities linked to
    /// its kicker read the spell it was; 400.7: not after it changes zones again).
    pub(crate) fn kicked(&self, o: ObjectId) -> bool {
        self.times_kicked(o) > 0
    }

    /// 702.33c-d: how many times it was kicked.
    pub(crate) fn times_kicked(&self, o: ObjectId) -> usize {
        let log = self.state.log();
        let spell = log
            .iter()
            .rev()
            .find_map(|e| match e.env.event {
                Event::Move { object, new: Some(n), from: Zone::Stack, .. } if n == o => Some(object),
                _ => None,
            })
            .unwrap_or(o);
        // 707.10: a copy copies the decisions made casting it, kicked included (audit S5): follow
        // a copy back to what it copied.
        let mut spell = spell;
        for _ in 0..8 {
            let times = log
                .iter()
                .filter(|e| !e.undone && matches!(e.env.event, Event::Kicked { object } if object == spell))
                .count();
            if times > 0 {
                return times;
            }
            match log.iter().find_map(|e| match e.env.event {
                Event::CopySpell { original, object: Some(o), .. } if o == spell => Some(original),
                _ => None,
            }) {
                Some(orig) => spell = orig,
                None => return 0,
            }
        }
        0
    }
}

impl Game {
    /// The oldest effect giving `p` a one-spell permission (`may-cast … :once`) to cast `card`
    /// from where it is (611.2c: its set is read now).
    /// The one-spell permission ("you may cast a creature spell from your graveyard this turn") that casting
    /// `card` this way uses up: one that could give this way (no cost of its own, the same additional cost and
    /// exile), and only if no permission without that limit could too. 601.3: another effect's permission may be
    /// used, leaving this one for later (Chainer, Nightmare Adept's ruling).
    fn once_permission(&self, p: PlayerId, card: ObjectId, mode: Option<&super::CastMode>) -> Option<u32> {
        let zone = self.state.object(card)?.zone;
        // (601.3e: one for some kind of spells, judged as the spell this way makes the card.)
        let gives = |m: &tcg_ir::Mod, ctx: crate::interp::Ctx, env: &[crate::Value]| match m {
            tcg_ir::Mod::MayCast { from, cost: None, exile, additional, as_spell, .. } => {
                crate::interp::zone_of(*from) == zone
                    && mode.is_none_or(|w| {
                        w.exile == *exile
                            && w.extra.is_some() == additional.is_some()
                            && as_spell.as_ref().is_none_or(|q| self.way_is(p, card, w, ctx, env, q))
                    })
            }
            _ => false,
        };
        let once = |m: &tcg_ir::Mod| matches!(m, tcg_ir::Mod::MayCast { once: true, .. });
        // (A once-each-turn permission is limited too: neither leaves the other unused. A way that carries a
        // once-each-turn limit is cast under that permission, not this one.)
        let each_turn = |m: &tcg_ir::Mod| matches!(m, tcg_ir::Mod::MayCast { each_turn: true, .. });
        if mode.is_some_and(|w| !w.limit.is_empty()) {
            return None;
        }
        let mut found = None;
        for e in self.state.effects().iter().filter(|e| e.ctx.you == p) {
            for r in &e.rules {
                let tcg_ir::Rule::Affect { set, mods } = r else { continue };
                if found.is_none()
                    && mods.iter().any(|m| gives(m, e.ctx, &e.env) && once(m))
                    && self.eval(e.ctx, &e.env, set).objects().contains(&card)
                {
                    found = Some(e.id);
                }
            }
        }
        found?;
        let unlimited = self
            .legal_mods_env(crate::chars::Subject::Object(card))
            .into_iter()
            .any(|(m, ctx, env)| ctx.you == p && gives(&m, ctx, &env) && !once(&m) && !each_turn(&m));
        (!unlimited).then_some(found?)
    }
}
