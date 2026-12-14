//! What each modification does in its layer (613.1-613.4), and counters' effects on power,
//! toughness and keywords (122.1a, 613.4c).

use super::*;

impl Game {
    /// Does the effect's part in this sublayer of layer 7 read powers or toughnesses?
    pub(super) fn pt_reader(layer: Layer, inst: &Inst) -> bool {
        layer >= Layer::PtCda
            && inst.mods.iter().filter(|m| layer_of(m) == Some(layer)).any(|m| match m {
                Mod::CdaPt(a, b) | Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) => reads_pt(a) || reads_pt(b),
                Mod::SetBaseToughness(t) | Mod::SetBasePower(t) => reads_pt(t),
                _ => false,
            })
    }

    /// The amounts of an effect in a sublayer of layer 7, for each object it applies to.
    pub(super) fn pt_amounts(&self, partial: &Partial, layer: Layer, inst: &Inst) -> Vec<(i64, i64)> {
        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
        let mut out = Vec::new();
        for s in &inst.set {
            let Subject::Object(id) = s else { continue };
            let ctx = Ctx { it: Some(*id), ..inst.ctx };
            let num = |e: &tcg_ir::Expr| self.eval_in(&view, ctx, &inst.env, e).int();
            for m in inst.mods.iter().filter(|m| layer_of(m) == Some(layer)) {
                match m {
                    Mod::CdaPt(a, b) | Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) => out.push((num(a), num(b))),
                    Mod::SetBaseToughness(t) => out.push((0, num(t))),
                    Mod::SetBasePower(t) => out.push((num(t), 0)),
                    _ => {}
                }
            }
        }
        out
    }

    /// 122.1b: whether some keyword counter gives a keyword with a static ability ("can't block", of
    /// decayed): that ability's effect applies like any other's.
    pub(super) fn counters_give_statics(&self, partial: &Partial) -> bool {
        partial.keys().filter_map(|&id| self.state.object(id)).flat_map(|o| &o.counters).any(|(k, n)| {
            *n > 0
                && KEYWORD_COUNTERS.contains(&k.as_str())
                && self.db.keyword(k).iter().any(|a| matches!(a, Ability::Static { .. }))
        })
    }

    /// 122.1b, 613.1f: keyword counters give their keywords (layer 6). Applied as layer 6 begins:
    /// counters' timestamps aren't kept, so an earlier "loses all abilities" effect removes them
    /// too (a recorded bound).
    pub(super) fn apply_keyword_counters(&self, partial: &mut Partial) {
        for (id, c) in partial.iter_mut().map(|(i, c)| (i, Arc::make_mut(c))) {
            let Some(o) = self.state.object(*id) else { continue };
            for (k, n) in &o.counters {
                if *n == 0 || !KEYWORD_COUNTERS.contains(&k.as_str()) {
                    continue;
                }
                // Each counter of a keyword made of triggered abilities is an instance that
                // triggers (exalted, 702.83; Emissary of Soulfire's ruling); of another, one is
                // enough.
                let triggers = self.db.keyword(k).iter().any(|a| matches!(a, Ability::Triggered { .. }));
                let has =
                    c.abilities.iter().any(|x| matches!(&x.def, AbilityRef::Keyword(y) if y == k) && x.args.is_empty());
                for i in 0..if triggers { *n } else { u32::from(!has) } {
                    c.abilities.push(AbilityInst {
                        def: AbilityRef::Keyword(k.clone()),
                        args: Vec::new(),
                        provenance: Provenance::Granted { source: *id, key: (3, 0, 0, i) },
                    });
                }
            }
        }
    }

    /// 122.1a, 613.4c: every +X/+Y and -X/-Y counter (+1/+0, -0/-1, +2/+2, …) adds X and Y, in
    /// layer 7c.
    pub(super) fn apply_counters(&self, partial: &mut Partial) {
        for (id, c) in partial.iter_mut().map(|(i, c)| (i, Arc::make_mut(c))) {
            let Some(o) = self.state.object(*id) else { continue };
            let (mut dp, mut dt) = (0, 0);
            for (kind, n) in &o.counters {
                if let Some((x, y)) = pt_counter(kind) {
                    dp += x * *n as i32;
                    dt += y * *n as i32;
                }
            }
            if dp != 0 {
                c.power = c.power.map(|p| p + dp);
            }
            if dt != 0 {
                c.toughness = c.toughness.map(|t| t + dt);
            }
        }
    }

    pub(super) fn apply_layer(&self, partial: &mut Partial, layer: Layer, inst: &Inst) {
        for &s in &inst.set {
            let Subject::Object(id) = s else { continue };
            // 613.2b: face down, it has the characteristics 708.2 gives it, whatever it is a copy of.
            if layer == Layer::Copy
                && self
                    .state
                    .object(id)
                    .is_some_and(|o| o.face_down && matches!(o.zone, Zone::Stack | Zone::Battlefield))
            {
                continue;
            }
            for (mi, m) in inst.mods.iter().enumerate().filter(|(_, m)| layer_of(m) == Some(layer)) {
                let ctx = Ctx { it: Some(id), ..inst.ctx };
                // Read what the modification needs before changing anything (no copy of the
                // partial projection).
                let (copy, ctrl, pt_a, pt_b) = {
                    let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
                    let num = |e: &tcg_ir::Expr| self.eval_in(&view, ctx, &inst.env, e).int() as i32;
                    match m {
                        // 707.2b: a recorded copy effect uses the values it got as it began.
                        Mod::CopyOf(e, _) => (
                            self.recorded_copy(inst).or_else(|| {
                                self.eval_in(&view, ctx, &inst.env, e)
                                    .objects()
                                    .first()
                                    .and_then(|&o| view(o))
                                    .map(Arc::unwrap_or_clone)
                            }),
                            None,
                            0,
                            0,
                        ),
                        // 800.4a-b: an effect giving control to a player who left the game has
                        // ended; an object never changes to their control.
                        Mod::Control(e) => {
                            let to = self.eval_in(&view, ctx, &inst.env, e).players().first().copied();
                            (None, to.filter(|p| self.state.player(*p).lost.is_none()), 0, 0)
                        }
                        Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) | Mod::CdaPt(a, b) => (None, None, num(a), num(b)),
                        Mod::SetBaseToughness(t) => (None, None, 0, num(t)),
                        Mod::SetBasePower(t) => (None, None, num(t), 0),
                        // 614.12a: no type chosen (a copy that never entered): no type.
                        Mod::AddSubtypeValue(e) => match self.eval_in(&view, ctx, &inst.env, e) {
                            crate::value::Value::Int(n) => (None, None, n as i32, 0),
                            _ => (None, None, -1, 0),
                        },
                        _ => (None, None, 0, 0),
                    }
                };
                // Grant by query (613.1f): the instances the selected objects have now, of the
                // kinds asked for, with their arguments (a re-granted ability keeps its
                // referents; its provenance becomes this effect).
                let lend: Vec<AbilityInst> = match m {
                    Mod::AbilitiesOf { from, kind } => {
                        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
                        let db = &self.db;
                        let wanted = |a: &AbilityInst| match (&a.def, kind) {
                            (_, tcg_ir::AbilityKind::All) => true,
                            // 702.1: a keyword stands for its abilities (crew and equip for an
                            // activated one, annihilator for a triggered one).
                            (AbilityRef::Keyword(k), tcg_ir::AbilityKind::Activated) => {
                                db.keyword(k).iter().any(|x| matches!(x.unhidden(), Ability::Activated { .. }))
                            }
                            (AbilityRef::Keyword(k), tcg_ir::AbilityKind::Triggered) => {
                                db.keyword(k).iter().any(|x| matches!(x.unhidden(), Ability::Triggered { .. }))
                            }
                            (AbilityRef::Keyword(_), tcg_ir::AbilityKind::Static) => true,
                            (AbilityRef::Card { card, index }, k) => {
                                matches!(
                                    (db.def(*card).abilities.get(*index as usize).map(|x| x.unhidden()), k),
                                    (Some(tcg_ir::Ability::Activated { .. }), tcg_ir::AbilityKind::Activated)
                                        | (Some(tcg_ir::Ability::Triggered { .. }), tcg_ir::AbilityKind::Triggered)
                                        | (Some(tcg_ir::Ability::Static { .. }), tcg_ir::AbilityKind::Static)
                                )
                            }
                        };
                        self.eval_in(&view, ctx, &inst.env, from)
                            .objects()
                            .into_iter()
                            .filter(|&o| o != id)
                            // Only cards the engine supports lend abilities (the capability gate).
                            .filter(|&o| {
                                self.state.object(o).is_some_and(|x| self.db.support(x.card).is_some_and(|r| r.is_ok()))
                            })
                            .filter_map(view)
                            .flat_map(|c| c.abilities.clone())
                            .filter(wanted)
                            .collect()
                    }
                    _ => Vec::new(),
                };
                // 305.6: the basic land types' mana abilities of the lands lent from (activated
                // abilities, or all).
                let lend_mana: u8 = match m {
                    Mod::AbilitiesOf { from, kind: tcg_ir::AbilityKind::Activated | tcg_ir::AbilityKind::All } => {
                        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
                        self.eval_in(&view, ctx, &inst.env, from)
                            .objects()
                            .into_iter()
                            .filter(|&o| o != id)
                            .filter_map(view)
                            .fold(0u8, |m, c| m | c.intrinsic_mana())
                    }
                    _ => 0,
                };
                // The card of the effect's source, for `GrantOwn` and inline grants: as it last
                // existed when it has left its zone (608.2h: a resolved spell's effect grants
                // after the spell is in the graveyard; the grant was dropped: Arm with Aether,
                // found by XMage).
                // A recorded effect keeps the card of the ability that made it: a copy's is the copied
                // card (707.2; Echoing Deeps as Urza's Saga, found by XMage), and past the turn (Cosima's
                // "it gains …" on the exiled card; found by XMage).
                let own_card = || {
                    inst.card
                        .or_else(|| {
                            (inst.key.0 == 1)
                                .then(|| self.state.effects().iter().find(|e| u64::from(e.id) == inst.key.1))
                                .flatten()
                                .and_then(|e| e.source_card)
                        })
                        .or_else(|| self.state.object(inst.ctx.this).map(|o| o.card))
                        .or_else(|| self.state.lki(inst.ctx.this).map(|l| l.card))
                };
                // A grant's arguments: evaluated for this object (`it`), from the effect's
                // bindings; a resolving effect's were fixed when it began (611.2c).
                let grant_args: Vec<crate::value::Value> = match m {
                    Mod::AddAbility(a) if matches!(a.as_ref(), Ability::Keyword(..)) => {
                        let Ability::Keyword(_, es) = a.as_ref() else { unreachable!() };
                        self.grant_values(inst, id, mi as u32, es, partial)
                    }
                    Mod::Grant { args, .. } => self.grant_values(inst, id, mi as u32, args, partial),
                    _ => Vec::new(),
                };
                let Some(c) = partial.get_mut(&id).map(Arc::make_mut) else { continue };
                match m {
                    // 707.2: the copiable values; controller and status aren't copied.
                    Mod::CopyOf(_, except) => {
                        if let Some(src) = copy {
                            let controller = c.controller;
                            *c = Chars { controller, ..self.unbestowed(src) };
                            // 709.5b: both halves of a Room are copiable values; which half's
                            // text the copy has is its own unlocked designations' (709.5d: none,
                            // unless a half was cast).
                            if self.state.object(id).is_some_and(|o| o.zone == Zone::Battlefield)
                                && let Some(r) = self.room_chars(c.card, self.state.unlocked(id), controller)
                            {
                                *c = r;
                            }
                            // 707.9b: exceptions are part of the copiable values.
                            if !except.is_empty() {
                                self.apply_exceptions(partial, inst, id, except);
                            }
                        }
                    }
                    Mod::GrantOwn(i) => {
                        // A hidden keyword is granted as that keyword (backup's "deathtouch"; a
                        // card ability wouldn't be read as one).
                        let keyword = own_card().and_then(|card| match self.db.def(card).abilities.get(*i as usize) {
                            Some(a) => match a.unhidden() {
                                Ability::Keyword(k, es) => Some((k.clone(), es.clone())),
                                _ => None,
                            },
                            None => None,
                        });
                        if let Some((k, es)) = keyword {
                            let args = es.iter().map(|e| self.eval(inst.ctx, &inst.env, e)).collect();
                            c.abilities.push(AbilityInst {
                                def: AbilityRef::Keyword(k),
                                args,
                                provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                            });
                        } else if let Some(card) = own_card() {
                            c.abilities.push(AbilityInst {
                                def: AbilityRef::Card { card, index: *i },
                                args: Vec::new(),
                                provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                            });
                        }
                    }
                    Mod::AbilitiesOf { .. } => {
                        c.lent_mana |= lend_mana;
                        for a in &lend {
                            // The same definition with the same arguments only once.
                            if !c.abilities.iter().any(|x| x.def == a.def && x.args == a.args) {
                                c.abilities.push(AbilityInst {
                                    def: a.def.clone(),
                                    args: a.args.clone(),
                                    provenance: Provenance::Query { source: inst.ctx.this, key: inst.key },
                                });
                            }
                        }
                    }
                    Mod::Control(_) => {
                        if let Some(p) = ctrl {
                            c.controller = p;
                        }
                    }
                    Mod::SetTypes(ts) => {
                        let keep: Vec<CardType> = c
                            .types
                            .iter()
                            .copied()
                            .filter(|t| matches!(t, CardType::Instant | CardType::Sorcery))
                            .collect();
                        let before = core::mem::replace(&mut c.types, keep);
                        c.types.extend(ts.iter().copied());
                        c.types.sort();
                        c.types.dedup();
                        // 205.1a: a removed card type takes its correlated subtypes with it,
                        // unless they're also subtypes of a card type the object still has.
                        let types = &c.types;
                        c.subtypes.retain(|s| {
                            let set = crate::subtypes::set_of(s);
                            let had = before.iter().any(|&t| set.correlated(t));
                            !had || types.iter().any(|&t| set.correlated(t))
                        });
                    }
                    // 205.1a: "isn't a creature": the type goes, with the subtypes only it had.
                    Mod::RemoveTypes(ts) => {
                        let before = c.types.clone();
                        c.types.retain(|t| !ts.contains(t));
                        let types = &c.types;
                        c.subtypes.retain(|s| {
                            let set = crate::subtypes::set_of(s);
                            let had = before.iter().any(|&t| set.correlated(t));
                            !had || types.iter().any(|&t| set.correlated(t))
                        });
                    }
                    Mod::AddTypes(ts) => {
                        c.types.extend(ts.iter().copied());
                        c.types.sort();
                        c.types.dedup();
                    }
                    Mod::RemoveSupertypes(v) => c.supertypes.retain(|s| !v.contains(s)),
                    Mod::AddSupertypes(v) => {
                        c.supertypes.extend(v.iter().copied());
                        c.supertypes.sort();
                        c.supertypes.dedup();
                    }
                    Mod::AllCreatureTypes => {
                        c.subtypes.extend(tcg_ir::CREATURE_TYPES.iter().map(|t| String::from(*t)));
                        c.subtypes.sort();
                        c.subtypes.dedup();
                    }
                    Mod::NoCreatureTypes => c.subtypes.retain(|s| !self.db.is_creature_type(s)),
                    // 205.1a: the new subtypes replace the existing ones of the same set only
                    // (creature types, land types, artifact types, …): a Spirit Equipment creature
                    // made a Zombie stays an Equipment.
                    Mod::SetSubtypes(new) => {
                        use crate::subtypes::{SubtypeSet, set_of};
                        let sets: Vec<SubtypeSet> = new.iter().map(|s| set_of(s)).collect();
                        c.subtypes.retain(|s| !sets.contains(&set_of(s)));
                        // 305.7: setting a basic land type removes the abilities from its rules text.
                        if c.is(CardType::Land) && new.iter().any(|s| BASIC_LAND_TYPES.contains(&s.as_str())) {
                            c.abilities.clear();
                        }
                        c.subtypes.extend(new.iter().cloned());
                        c.subtypes.sort();
                        c.subtypes.dedup();
                    }
                    Mod::AddSubtypeValue(_) => {
                        if let Ok(i) = usize::try_from(pt_a)
                            && let Some(t) = self.db.creature_types().get(i).cloned()
                            && !c.subtypes.contains(&t)
                        {
                            c.subtypes.push(t);
                            c.subtypes.sort();
                        }
                    }
                    Mod::AddSubtypes(new) => {
                        c.subtypes.extend(new.iter().cloned());
                        c.subtypes.sort();
                        c.subtypes.dedup();
                    }
                    // 105.2c: "colorless" (index 5) has no bit.
                    Mod::SetColors(cs) => {
                        c.colors = cs.iter().filter(|&&x| x < 5).fold(0u8, |m, &x: &ColorIndex| m | 1 << x)
                    }
                    Mod::AddColors(cs) => c.colors |= cs.iter().filter(|&&x| x < 5).fold(0u8, |m, &x| m | 1 << x),
                    Mod::AddAbility(a) => {
                        // 702.9c and similar: an identical instance is redundant (a keyword
                        // without arguments only once); one with other arguments is another.
                        if let Ability::Keyword(k, _) = a.as_ref() {
                            let args = grant_args.clone();
                            // A keyword made of triggered abilities isn't redundant: each instance
                            // triggers separately (702.85c cascade, 702.86b annihilator, 702.45b
                            // bushido, 702.83b exalted; found by a conversion agent: Zhulodok's
                            // "cascade, cascade" was one cascade).
                            // (The definition is looked up only for a duplicate: rare, and the
                            // lookup is a scan.)
                            let dup = c
                                .abilities
                                .iter()
                                .any(|x| matches!(&x.def, AbilityRef::Keyword(y) if y == k) && x.args == args);
                            if !dup
                                || self.db.keyword(k).iter().any(|x| match x.unhidden() {
                                    Ability::Triggered { .. } => true,
                                    // 702.164b: toxic values add up.
                                    Ability::Static { rules, .. } => rules.iter().any(|r| {
                                        matches!(r, Rule::Affect { mods, .. }
                                            if mods.iter().any(|m| matches!(m, Mod::Toxic(_))))
                                            // 702.44d (sunburst), 702.43b: each one enters it with counters.
                                            || matches!(r, Rule::Replace {
                                                action: tcg_ir::ReplaceAction::Modify(cs), ..
                                            } if cs.iter().any(|c| matches!(c, tcg_ir::Change::WithCounters(..))))
                                            // 702.136b riot, 702.82 devour, unleash: an "as it enters" choice is
                                            // made for each instance (Rhythm of the Wild's ruling: two riots give
                                            // two counters, a counter and haste, or haste twice).
                                            || matches!(r, Rule::Replace {
                                                action: tcg_ir::ReplaceAction::AsEnters(_), ..
                                            })
                                    }),
                                    _ => false,
                                })
                            {
                                c.abilities.push(AbilityInst {
                                    def: AbilityRef::Keyword(k.clone()),
                                    args,
                                    provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                                });
                            }
                        }
                    }
                    Mod::Grant { index, .. } => {
                        if let Some(card) = own_card() {
                            c.abilities.push(AbilityInst {
                                def: AbilityRef::Card { card, index: *index },
                                args: grant_args.clone(),
                                provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                            });
                        }
                    }
                    Mod::LoseAbility(k) | Mod::CantHave(k) => {
                        c.abilities.retain(|a| !matches!(&a.def, AbilityRef::Keyword(x) if is_keyword(x, k)))
                    }
                    Mod::LoseAllAbilities => {
                        c.abilities.clear();
                        // 305.6: its basic land types' mana abilities (from layer 4) and lent ones.
                        c.lent_mana = LOST_OWN_MANA;
                    }
                    Mod::SetBasePt(..) | Mod::CdaPt(..) => (c.power, c.toughness) = (Some(pt_a), Some(pt_b)),
                    Mod::ModifyPt(..) => {
                        c.power = c.power.map(|p| p + pt_a);
                        c.toughness = c.toughness.map(|t| t + pt_b);
                    }
                    Mod::SwitchPt => (c.power, c.toughness) = (c.toughness, c.power),
                    Mod::SetBaseToughness(_) => c.toughness = Some(pt_b),
                    // 208.4a, 613.4b: base power only.
                    Mod::SetBasePower(_) => c.power = Some(pt_a),
                    _ => {}
                }
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // Legality and cost reads (arch: engine.chars.layers)
}

pub(super) fn layer_of(m: &Mod) -> Option<Layer> {
    m.layer()
}

/// Does the modification add subtypes (205.3d)?
pub(super) fn gains_subtypes(m: &Mod) -> bool {
    matches!(m, Mod::SetSubtypes(_) | Mod::AddSubtypes(_) | Mod::AddSubtypeValue(_) | Mod::AllCreatureTypes)
}

/// 205.3d: only subtypes that correspond to one of the object's types.
pub(super) fn own_subtypes(c: &mut Chars) {
    let types = &c.types;
    c.subtypes.retain(|s| {
        let set = crate::subtypes::set_of(s);
        types.iter().any(|&t| set.correlated(t))
    });
}

/// Does an amount read a power or toughness (what layer 7 changes)? Decided on its debug form, as
/// it is written, without building the text.
pub(super) fn reads_pt(e: &tcg_ir::Expr) -> bool {
    use core::fmt::Write;
    struct Find(bool);
    impl Write for Find {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            if s.contains("Power") || s.contains("Toughness") {
                self.0 = true;
                return Err(core::fmt::Error);
            }
            Ok(())
        }
    }
    if matches!(e, tcg_ir::Expr::Int(_)) {
        return false;
    }
    let mut f = Find(false);
    let _ = write!(f, "{e:?}");
    f.0
}

/// 122.1a: a counter kind `+X/+Y` or `-X/-Y` (each sign its own: `+1/+0`, `-0/-1`, `+1/-1`), as
/// what it adds to power and toughness; any other kind, `None`.
pub(crate) fn pt_counter(kind: &str) -> Option<(i32, i32)> {
    let (p, t) = kind.split_once('/')?;
    let num = |s: &str| -> Option<i32> {
        let (sign, digits) = match s.as_bytes().first()? {
            b'+' => (1, &s[1..]),
            b'-' => (-1, &s[1..]),
            _ => return None,
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(sign * digits.parse::<i32>().ok()?)
    };
    Some((num(p)?, num(t)?))
}
