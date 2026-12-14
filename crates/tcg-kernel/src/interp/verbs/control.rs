//! Verbs (arch: engine.interp.verbs), control and attachment (701.3, 702.95, 724).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_control(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 701.3d
            Verb::Unattach(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter_map(|o| self.state.object(o).and_then(|ob| ob.attached).map(|from| (o, from)))
                    .map(|(object, from)| Event::Unattach { object, from })
                    .collect(),
                Capture::Moved,
            ),
            // 303.4: an Aura that enchants players becomes attached to a player it can enchant.
            Verb::Attach { what, to } if matches!(ev(self, to), Value::Player(_)) => {
                let w = ev(self, what).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                let p = ev(self, to).players().first().copied();
                let e = match (w, p) {
                    (Some(object), Some(to)) => {
                        let set = self.enchant_players(self.copied_card(object));
                        let ctx2 = Ctx { this: object, you: self.controller(object), it: None };
                        let same = self.state.object(object).and_then(|o| o.attached_player) == Some(to);
                        match set {
                            // 701.3b: not to the player it's already attached to.
                            _ if same => Vec::new(),
                            Some(set) if self.eval(ctx2, &[], &set).players().contains(&to) => {
                                vec![Event::AttachPlayer { object, to }]
                            }
                            _ => Vec::new(),
                        }
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::Attach { what, to } => {
                let w = ev(self, what).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                let t = ev(self, to).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                // 701.3b: an attachment that wouldn't be legal doesn't happen, nor one to what it's
                // already attached to, nor of what isn't an Aura, Equipment or Fortification.
                let attaches = |o: ObjectId| {
                    self.chars(o).is_some_and(|c| {
                        c.subtypes.iter().any(|s| matches!(s.as_str(), "aura" | "equipment" | "fortification"))
                    })
                };
                let from = w.and_then(|o| self.state.object(o)).and_then(|o| o.attached);
                let e = match (w, t) {
                    (Some(object), Some(to))
                        if from != Some(to) && attaches(object) && self.attachment_legal(object, to) =>
                    {
                        vec![Event::Attach { object, to, from }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 702.95c: only if both are still creatures on the battlefield under the ability's
            // controller's control and both are unpaired (702.95d).
            Verb::Pair(a, b) => {
                let ok = |o: ObjectId| {
                    on(self, o, Zone::Battlefield)
                        && self.chars(o).is_some_and(|c| c.is(tcg_ir::CardType::Creature) && c.controller == ctx.you)
                        && self.paired_with(o).is_none()
                };
                let a = ev(self, a).objects().first().copied();
                let b = ev(self, b).objects().first().copied();
                let e = match (a, b) {
                    (Some(a), Some(b)) if a != b && ok(a) && ok(b) => {
                        vec![Event::Pair { a, b, controller: ctx.you }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::ControlNextTurn(who) => (
                Cause::Effect,
                player(self, who)
                    .map(|p| Event::ControlPlayer { player: p, controller: ctx.you })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
            _ => unreachable!("not a verb of control"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
