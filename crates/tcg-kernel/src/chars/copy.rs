//! Copiable values (707.2): copy effects, their exceptions, and what a token copy is made from.

use super::*;

impl Game {
    /// 707.2, 702.103b: what bestowed does isn't copiable: a bestowed Aura's copiable values are its
    /// card's.
    pub(super) fn unbestowed(&self, mut c: Chars) -> Chars {
        let Some(base) = self.db.bestow_base(c.card) else { return c };
        let face = core::mem::replace(&mut c.card, base);
        let d = self.db.def(base);
        (c.types, c.subtypes) = (d.types.clone(), d.subtypes.clone());
        (c.power, c.toughness) = (d.power, d.toughness);
        c.abilities.retain_mut(|a| match &mut a.def {
            AbilityRef::Card { card, index } if *card == face => {
                *card = base;
                usize::from(*index) < d.abilities.len()
            }
            _ => true,
        });
        c
    }

    /// 707.2b: the copiable values a recorded copy effect fixed as it began.
    pub(super) fn recorded_copy(&self, inst: &Inst) -> Option<Chars> {
        if inst.key.0 != 1 {
            return None;
        }
        self.state.effects().iter().find(|e| u64::from(e.id) == inst.key.1).and_then(|e| e.copied.as_deref().cloned())
    }

    /// 707.9b: the exceptions of a copy effect on an object, part of its copiable values, applied
    /// in the order of the layers. (`key.2 == 1`: their arguments aren't the recorded grants'.)
    pub(super) fn apply_exceptions(&self, partial: &mut Partial, inst: &Inst, id: ObjectId, except: &[Mod]) {
        // 707.9d: a characteristic-defining ability that defines a characteristic the exceptions
        // provide isn't copied.
        let db = &self.db;
        if let Some(c) = partial.get_mut(&id).map(Arc::make_mut) {
            if except.iter().any(|m| matches!(m, Mod::SetBasePt(..))) {
                c.abilities.retain(|a| match &a.def {
                    AbilityRef::Card { card, index } => {
                        !db.def(*card).abilities.get(*index as usize).is_some_and(|ab| {
                            matches!(ab.unhidden(), Ability::Static { rules, .. }
                                if rules.iter().any(|r| matches!(r, Rule::Affect { mods, .. }
                                    if mods.iter().any(|m| matches!(m, Mod::CdaPt(..))))))
                        })
                    }
                    AbilityRef::Keyword(_) => true,
                });
            }
            let creature = |s: &String| crate::subtypes::set_of(s) == crate::subtypes::SubtypeSet::Creature;
            if except.iter().any(|m| matches!(m, Mod::SetSubtypes(v) if v.iter().any(creature))) {
                c.abilities.retain(|a| !matches!(&a.def, AbilityRef::Keyword(k) if k == "changeling"));
            }
        }
        let x = Inst {
            key: (inst.key.0, inst.key.1, 1, inst.key.3),
            timestamp: inst.timestamp,
            ctx: inst.ctx,
            env: inst.env.clone(),
            set: alloc::vec![Subject::Object(id)],
            mods: except.to_vec(),
            card: inst.card,
        };
        for layer in [Layer::Type, Layer::Color, Layer::Ability, Layer::PtSet] {
            self.apply_layer(partial, layer, &x);
        }
        if let Some(c) = partial.get_mut(&id).map(Arc::make_mut) {
            // 702.73a, 604.3a: changeling got from the copy effect defines its types.
            let changeling = |m: &Mod| {
                matches!(m, Mod::AddAbility(a)
                    if matches!(a.as_ref(), Ability::Keyword(k, _) if k == "changeling"))
            };
            if except.iter().any(changeling) {
                c.subtypes.extend(tcg_ir::CREATURE_TYPES.iter().map(|t| String::from(*t)));
                c.subtypes.sort();
                c.subtypes.dedup();
            }
            if except.iter().any(|m| gains_subtypes(m) || changeling(m)) {
                own_subtypes(c);
            }
            // 707.9b, 202.3a: "it has no mana cost": its mana value is 0.
            if except.contains(&Mod::NoManaCost) {
                c.mana_cost = None;
                c.mana_value = 0;
            }
        }
    }

    /// The copy effects recorded on an object (613.2a), oldest first: the effect and its rule.
    pub(super) fn copy_effects(&self, o: ObjectId) -> Vec<(&crate::state::RecordedEffect, usize)> {
        let is_copy =
            |r: &Rule| matches!(r, Rule::Affect { mods, .. } if mods.iter().any(|m| matches!(m, Mod::CopyOf(..))));
        self.state
            .effects()
            .iter()
            .flat_map(|e| (0..e.rules.len()).map(move |i| (e, i)))
            .filter(|(e, i)| e.sets.get(*i).is_some_and(|s| s.contains(&o)) && is_copy(&e.rules[*i]))
            .collect()
    }

    /// The copy effect applied last to an object: the effect and the index of its rule (707.9e).
    pub(crate) fn last_copy_effect(&self, o: ObjectId) -> Option<(u32, usize)> {
        self.copy_effects(o).last().map(|(e, i)| (e.id, *i))
    }

    /// 707.2, 613.2c: an object's copiable values: its printed face (the face it shows, 712), or
    /// its face-down status, as modified by copy effects and their exceptions; as it last existed if
    /// it has left its zone (608.2h).
    pub(crate) fn copiable_values(&self, o: ObjectId) -> Option<Chars> {
        let Some(base) = self.base_chars(o) else {
            return self.copy_source(o).map(|s| self.source_chars(o, &s));
        };
        let mut partial: Partial = BTreeMap::new();
        partial.insert(o, Arc::new(base));
        for (e, i) in self.copy_effects(o) {
            let Rule::Affect { mods, .. } = &e.rules[i] else { continue };
            let inst = Inst {
                key: (1, u64::from(e.id), 0, i as u32),
                timestamp: e.timestamp,
                ctx: e.ctx,
                env: e.env.clone(),
                set: alloc::vec![Subject::Object(o)],
                mods: mods.clone(),
                card: None,
            };
            self.apply_layer(&mut partial, Layer::Copy, &inst);
        }
        partial.remove(&o).map(|c| self.unbestowed(Arc::unwrap_or_clone(c)))
    }

    /// 707.2: what a token that copies this object is created from. A plain object's is its
    /// definition (707.8a: with the face that's up, so that a double-faced token has both); one whose
    /// values were changed by another copy effect or by being face down, those values.
    pub(crate) fn copy_source(&self, o: ObjectId) -> Option<crate::state::CopySource> {
        use crate::state::CopySource;
        let Some(x) = self.state.object(o) else {
            let l = self.state.lki(o)?;
            return Some(l.copy.as_deref().cloned().unwrap_or(CopySource { card: l.card, ..Default::default() }));
        };
        let stacked = matches!(x.zone, Zone::Stack | Zone::Battlefield);
        let effects = self.copy_effects(o);
        // A token copy's own exceptions (`CopyOf(It, …)`) modify both of its faces; they go along.
        let own = |(e, i): &(&crate::state::RecordedEffect, usize)| {
            e.copied.is_none()
                && matches!(&e.rules[*i], Rule::Affect { mods, .. }
                    if matches!(mods.as_slice(), [Mod::CopyOf(tcg_ir::Expr::It, _)]))
        };
        if !x.face_down && effects.iter().all(own) {
            let mut except = Vec::new();
            for (e, i) in effects {
                if let Rule::Affect { mods, .. } = &e.rules[i]
                    && let [Mod::CopyOf(_, m)] = mods.as_slice()
                {
                    except.push((m.clone(), e.ctx.this, e.ctx.you, e.env.clone(), e.source_card));
                }
            }
            // 719.3d: a copy of a prototyped permanent has the prototype's characteristics.
            let card = match self.db.prototype_of(x.card) {
                Some(p) if x.prototyped && stacked => p,
                _ => x.card,
            };
            return Some(CopySource {
                card,
                transformed: x.transformed && stacked,
                pt: x.base_pt,
                except,
                values: None,
            });
        }
        let values = self.copiable_values(o)?;
        if x.face_down {
            // Nothing of the card it is may follow.
            let values = Chars { card: self.db.blank(), ..values };
            return Some(CopySource { card: values.card, values: Some(values.into()), ..Default::default() });
        }
        let printed = self.card_chars(values.card, values.controller, true);
        let card = values.card;
        // (707.8a: a permanent that only copies a double-faced one has a single face: its values
        // stay, whichever face of the definition is up.)
        let own_face = values != printed || self.db.back_of(card).is_some();
        Some(CopySource { card, values: own_face.then(|| values.into()), ..Default::default() })
    }

    /// The copiable values a copy source stands for (an object that has left its zone).
    pub(super) fn source_chars(&self, o: ObjectId, s: &crate::state::CopySource) -> Chars {
        if let Some(v) = &s.values {
            return (**v).clone();
        }
        let face = if s.transformed { self.db.back_of(s.card).unwrap_or(s.card) } else { s.card };
        let mut c = self.card_chars(face, PlayerId(0), true);
        if s.transformed && !self.db.def(s.card).modal {
            c.mana_value = self.db.def(s.card).mana_cost.map_or(0, |m| m.mana_value());
        }
        if let Some((p, t)) = s.pt {
            (c.power, c.toughness) = (Some(p), Some(t));
        }
        let mut partial: Partial = BTreeMap::new();
        partial.insert(o, Arc::new(c));
        for (mods, this, you, env, card) in &s.except {
            let inst = Inst {
                key: (4, 0, 0, 0),
                timestamp: 0,
                ctx: Ctx { this: *this, you: *you, it: None },
                env: env.clone(),
                set: Vec::new(),
                mods: Vec::new(),
                card: *card,
            };
            self.apply_exceptions(&mut partial, &inst, o, mods);
        }
        Arc::unwrap_or_clone(partial.remove(&o).expect("inserted above"))
    }
}

/// 707.9b: an exception a copy effect applies (`apply_exceptions`): types, colors, abilities, base
/// power and toughness, and "no mana cost".
pub(crate) fn copiable_exception(m: &Mod) -> bool {
    *m == Mod::NoManaCost || matches!(layer_of(m), Some(Layer::Type | Layer::Color | Layer::Ability | Layer::PtSet))
}
