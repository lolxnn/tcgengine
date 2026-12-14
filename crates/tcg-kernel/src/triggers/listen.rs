//! The listeners: the triggered abilities of the projected abilities of objects (603.2), and
//! state triggers (603.8).

use super::*;

/// A triggered ability that listens: its source, the card and index of the ability, its controller.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Listener {
    pub(super) source: ObjectId,
    pub(super) card: CardId,
    pub(super) ability: u16,
    pub(super) controller: PlayerId,
    /// The instance's arguments: its program's first bindings.
    pub(super) args: Vec<Value>,
    /// A keyword's triggered ability (702.91a battle cry, …): the keyword and the ability's index
    /// in its definition. It triggers like a delayed trigger, carrying its program (`ability`
    /// is then `u16::MAX`).
    pub(super) keyword: Option<(alloc::string::String, usize)>,
    /// The ability instance's identity (`AbilityInst::ident`): granted copies from different
    /// sources are different instances.
    pub(super) instance: u32,
}
impl Game {
    /// The triggered abilities of permanents, from the projection (arch: engine.triggers.model).
    pub(super) fn listeners(&self, p: &crate::chars::Projection) -> Vec<Listener> {
        // 113.6: triggered abilities function on the battlefield, or in the zone they name.
        // 114.4: an emblem's abilities function in the command zone.
        // 114.4: an emblem's abilities function in the command zone; another object's there
        // (a commander) only those that say so (113.6: eminence, `:zone command`).
        let mut objects: Vec<(ObjectId, Option<tcg_ir::ZoneName>)> =
            self.state.battlefield().iter().map(|&o| (o, None)).collect();
        objects.extend(self.state.command().iter().map(|&o| {
            let emblem = self.state.object(o).is_some_and(|x| x.emblem);
            (o, (!emblem).then_some(tcg_ir::ZoneName::Command))
        }));
        for pl in 0..self.state.players() {
            let g = &self.state.player(PlayerId(pl)).graveyard;
            objects.extend(g.iter().map(|&o| (o, Some(tcg_ir::ZoneName::Graveyard))));
        }
        // 113.6: abilities that say they function in exile (madness's "when this card is
        // exiled this way", 702.35a).
        objects.extend(
            self.state
                .exile()
                .iter()
                .filter(|&&o| self.state.object(o).is_some_and(|x| self.db.exile_triggers(x.card)))
                .map(|&o| (o, Some(tcg_ir::ZoneName::Exile))),
        );
        // 113.6k: a spell's abilities that say they function on the stack ("when you cast
        // this spell"); abilities on the stack aren't cards and have none.
        objects.extend(
            self.state
                .stack()
                .iter()
                .filter(|&&o| self.state.stack_data(o).is_none_or(|d| d.ability.is_none()))
                .map(|&o| (o, Some(tcg_ir::ZoneName::Stack))),
        );
        self.listeners_among(p, objects)
    }

    /// `listeners`, among these objects (each with the zone its abilities must name).
    pub(super) fn listeners_among(
        &self,
        p: &crate::chars::Projection,
        objects: Vec<(ObjectId, Option<tcg_ir::ZoneName>)>,
    ) -> Vec<Listener> {
        let db = self.db.clone();
        let mut out = Vec::new();
        for (id, zone) in objects {
            let Some(c) = p.chars.get(&id) else { continue };
            // A spell is controlled by its caster; in a graveyard or the command zone, the
            // owner controls the ability.
            let controller = if zone.is_some_and(|z| z != tcg_ir::ZoneName::Stack) {
                self.state.object(id).map_or(c.controller, |o| o.owner)
            } else {
                c.controller
            };
            let here = |opts: &TriggerOpts| opts.zone.filter(|z| *z != tcg_ir::ZoneName::Battlefield) == zone;
            for a in &c.abilities {
                match &a.def {
                    crate::chars::AbilityRef::Card { card, index } => {
                        if let Ability::Triggered { opts, .. } = db.def(*card).abilities[*index as usize].unhidden()
                            && here(opts)
                        {
                            out.push(Listener {
                                source: id,
                                card: *card,
                                ability: *index,
                                controller,
                                args: a.args.clone(),
                                keyword: None,
                                instance: a.ident(u32::from(*index)),
                            });
                        }
                    }
                    // A keyword defined as a triggered ability (702.91a battle cry, …).
                    crate::chars::AbilityRef::Keyword(k) => {
                        for (i, ab) in db.keyword(k).iter().enumerate() {
                            if let Ability::Triggered { opts, .. } = ab.unhidden()
                                && here(opts)
                            {
                                out.push(Listener {
                                    source: id,
                                    card: c.card,
                                    ability: u16::MAX,
                                    controller,
                                    args: a.args.clone(),
                                    keyword: Some((k.clone(), i)),
                                    instance: a.ident(0x1_0000 + i as u32),
                                });
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// 603.8: state triggers whose condition holds and that aren't already waiting to be put
    /// on the stack or on it ("doesn't trigger again until the ability has resolved, has been
    /// countered, or has otherwise left the stack").
    pub(crate) fn state_triggers(&self) -> Vec<Event> {
        // 114.4: an emblem's abilities function in the command zone.
        let emblems = self.state.command().iter().filter(|&&o| self.state.object(o).is_some_and(|x| x.emblem));
        let objects = self.state.battlefield().iter().chain(emblems).map(|&o| (o, None)).collect();
        self.state_triggers_among(&self.listeners_among(&self.projection_now(), objects))
    }

    pub(super) fn state_triggers_among(&self, listeners: &[Listener]) -> Vec<Event> {
        let mut out = Vec::new();
        // (While the game is being set up, its state isn't a game state yet.)
        if self.state.turn_number() == 0 {
            return out;
        }
        for l in listeners {
            let ability = match &l.keyword {
                Some((k, i)) => &self.db.keyword(k)[*i],
                None => &self.db.def(l.card).abilities[l.ability as usize],
            };
            let Ability::Triggered { pattern, program, .. } = ability.unhidden() else { continue };
            let Some(cond) = pattern.state.as_ref().filter(|_| pattern.kind == EventKind::State) else { continue };
            let program = l.keyword.as_ref().map(|_| alloc::sync::Arc::new(program.clone()));
            let waiting =
                self.state.triggers().iter().any(|t| {
                    t.source == l.source && t.card == l.card && t.ability == l.ability && t.program == program
                });
            let on_stack = self.state.stack().iter().any(|&s| {
                self.state
                    .stack_data(s)
                    .is_some_and(|d| d.ability == Some((l.source, l.ability)) && d.program == program)
            });
            let mut env = l.args.clone();
            let ctx = Ctx { this: l.source, you: l.controller, it: None };
            env.resize(env.len().max(16), Value::None);
            if !waiting && !on_stack && self.eval(ctx, &env, cond).truthy() {
                // 603.2d: the effects that double whatever triggers.
                let times = self.state_trigger_times(l.source);
                let event = Event::AbilityTriggered {
                    created: 0,
                    source: l.source,
                    card: l.card,
                    ability: l.ability,
                    controller: l.controller,
                    env: l.args.clone(),
                    program,
                    origin: l.keyword.as_ref().map(|(k, _)| crate::protocol::TriggerOrigin::Keyword(k.clone())),
                    instance: l.instance,
                    among: Vec::new(),
                };
                out.extend(core::iter::repeat_n(event, times as usize));
            }
        }
        out
    }

    /// 603.2d: how many times a state trigger of `source` triggers: once, and the additional times of
    /// the effects that apply whatever makes it trigger.
    pub(super) fn state_trigger_times(&self, source: ObjectId) -> u32 {
        let rules: Vec<crate::chars::EventRule> = self.with_projection(|p| {
            p.events.iter().filter(|r| matches!(r.rule, Rule::TriggerMod { .. })).cloned().collect()
        });
        let mut times = 1;
        for m in &rules {
            if let Rule::TriggerMod { pattern: None, sources, action } = &m.rule
                && sources.as_ref().is_none_or(|s| self.eval(m.ctx, &m.env, s).objects().contains(&source))
            {
                match action {
                    // "… abilities don't trigger": whatever would make them trigger (603.2d).
                    TriggerAction::Suppress => return 0,
                    TriggerAction::Additional(n) => times += n,
                }
            }
        }
        times
    }
}
