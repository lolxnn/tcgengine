//! Applying events: Tokens, emblems and copies of cards.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_tokens(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            // 707.12: a copy of a card, created in exile under its controller (token-like: it
            // ceases to exist there unless it is cast, 704.5e).
            Event::CopyCard { card, controller, copy } => {
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                let instance = self.core.next_instance;
                self.core.next_instance += 1;
                let all = PlayerSet::all(self.players());
                let c = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            card: *card,
                            instance,
                            owner: *controller,
                            controller: *controller,
                            zone: Zone::Exile,
                            tapped: false,
                            damage: 0,
                            timestamp: ts,
                            control_turn: self.core.turn_number,
                            attached: None,
                            counters: Vec::new(),
                            token: true,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            transformed: false,
                            transformed_at: 0,
                            prototyped: false,
                            bestowed: false,
                            base_pt: None,
                            attached_player: None,
                            known_to: all,
                        })
                        .ok_or(Limit::Objects)?,
                );
                self.core.exile.push(c);
                *copy = Some(c);
            }
            // 111.1: tokens enter the battlefield under that player's control.
            Event::CreateTokens { card, controller, count, pt, created, copy, plus, .. } => {
                // 707.8a: a copy of a double-faced permanent with its back face up.
                let transformed = copy.as_ref().is_some_and(|c| c.transformed);
                // 614.1a: those a replacement added follow, of their own definitions (no copy, no
                // power and toughness the effect set: Chatterfang's rulings).
                let kinds = core::iter::repeat_n((*card, *pt, transformed), *count as usize)
                    .chain(plus.iter().flat_map(|&(c, k)| core::iter::repeat_n((c, None, false), k as usize)));
                for (card, pt, transformed) in kinds {
                    if self.core.objects.len() >= self.limits.max_objects {
                        return Err(Limit::Objects);
                    }
                    let ts = self.timestamp();
                    let instance = self.core.next_instance;
                    self.core.next_instance += 1;
                    let id = ObjectId(
                        self.core
                            .objects
                            .insert(Object {
                                card,
                                instance,
                                owner: *controller,
                                controller: *controller,
                                // Created, not yet entered: the move from staging follows as its
                                // own batch (after_batch), carrying tapped and attacking.
                                zone: Zone::Staging,
                                tapped: false,
                                damage: 0,
                                timestamp: ts,
                                control_turn: self.core.turn_number,
                                attached: None,
                                counters: Vec::new(),
                                token: true,
                                emblem: false,
                                deathtouched: false,
                                face_down: false,
                                down_as: crate::state::FaceDown::Plain,
                                transformed,
                                transformed_at: 0,
                                prototyped: false,
                                bestowed: false,
                                base_pt: pt,
                                attached_player: None,
                                known_to: PlayerSet::all(self.players()),
                            })
                            .ok_or(Limit::Objects)?,
                    );
                    self.core.staging.push(id);
                    created.push(id);
                }
                // 707.2, 707.9: the copied values and the copy's exceptions (part of its copiable
                // values too, 707.9b), copy effects on the tokens from the moment they exist: the
                // copies only, not those a replacement added.
                let copies: Vec<ObjectId> = created.iter().take(*count as usize).copied().collect();
                if let Some(c) = copy.as_ref().filter(|_| !copies.is_empty()) {
                    let mut effects = c.except.clone();
                    if c.values.is_some() {
                        effects.insert(0, (Vec::new(), created[0], *controller, Vec::new(), None));
                    }
                    for (i, (mods, this, you, env, source_card)) in effects.into_iter().enumerate() {
                        let ts = self.timestamp();
                        self.core.next_effect += 1;
                        let eid = self.core.next_effect;
                        self.core.effects.push(RecordedEffect {
                            id: eid,
                            timestamp: ts,
                            ctx: Ctx { this, you, it: None },
                            duration: tcg_ir::Duration::Forever,
                            rules: alloc::vec![tcg_ir::Rule::Affect {
                                set: tcg_ir::Expr::This,
                                mods: alloc::vec![tcg_ir::Mod::CopyOf(tcg_ir::Expr::It, mods)],
                            }],
                            sets: alloc::vec![copies.clone()],
                            players: alloc::vec![Vec::new()],
                            started: false,
                            used: 0,
                            env,
                            x: 0,
                            grant_args: Vec::new(),
                            follows: None,
                            copied: if i == 0 { c.values.clone() } else { None },
                            source_card,
                        });
                    }
                }
            }
            // 114.1: an emblem in its owner's command zone.
            Event::CreateEmblem { card, controller, created } => {
                for _ in 0..1 {
                    if self.core.objects.len() >= self.limits.max_objects {
                        return Err(Limit::Objects);
                    }
                    let ts = self.timestamp();
                    let instance = self.core.next_instance;
                    self.core.next_instance += 1;
                    let id = ObjectId(
                        self.core
                            .objects
                            .insert(Object {
                                card: *card,
                                instance,
                                owner: *controller,
                                controller: *controller,
                                zone: Zone::Command,
                                tapped: false,
                                damage: 0,
                                timestamp: ts,
                                control_turn: self.core.turn_number,
                                attached: None,
                                counters: Vec::new(),
                                token: false,
                                emblem: true,
                                deathtouched: false,
                                face_down: false,
                                down_as: crate::state::FaceDown::Plain,
                                transformed: false,
                                transformed_at: 0,
                                prototyped: false,
                                bestowed: false,
                                base_pt: None,
                                attached_player: None,
                                known_to: PlayerSet::all(self.players()),
                            })
                            .ok_or(Limit::Objects)?,
                    );
                    self.core.command.push(id);
                    created.push(id);
                }
            }
            _ => unreachable!("not an event of tokens"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
