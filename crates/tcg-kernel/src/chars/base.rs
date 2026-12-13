//! The printed characteristics of an object: its card's face, a room's unlocked doors, a face-down
//! object (708.2), a token's definition.

use super::*;

impl Game {
    /// The definition whose characteristics an object has: 712.6c-d the face that's up (the
    /// front everywhere but a transformed permanent); 716.3b, 716.4 an adventurer card's
    /// Adventure while it is a spell cast as one, its normal characteristics anywhere else.
    pub(crate) fn face_card(&self, id: ObjectId) -> CardId {
        self.state.object(id).map_or(CardId(0), |o| self.face_of(o, self.state.stack_data(id)))
    }

    /// `face_card`, or for a permanent that is a copy the card it copies (707.2): where its enchant ability is.
    pub(crate) fn copied_card(&self, id: ObjectId) -> CardId {
        self.chars(id).map_or_else(|| self.face_card(id), |c| c.card)
    }

    /// `face_card`, of an object in hand (a spell as it last existed on the stack, 608.2h).
    pub(crate) fn face_of(&self, o: &crate::state::Object, data: Option<&crate::state::StackData>) -> CardId {
        if o.transformed
            && let Some(b) = self.db.back_of(o.card)
        {
            return b;
        }
        // 719.3b, 719.4: a prototyped spell or permanent has the prototype's characteristics.
        if o.prototyped
            && matches!(o.zone, Zone::Stack | Zone::Battlefield)
            && let Some(p) = self.db.prototype_of(o.card)
        {
            return p;
        }
        // 702.103b: a bestowed Aura spell or permanent.
        if o.bestowed
            && matches!(o.zone, Zone::Stack | Zone::Battlefield)
            && let Some(b) = self.db.bestow_of(o.card)
        {
            return b;
        }
        if o.zone == Zone::Stack
            && data.is_some_and(|d| d.adventure)
            && let Some(a) = self.db.adventure_of(o.card)
        {
            return a;
        }
        // 709.3b: a split spell has only the characteristics of the half being cast.
        if o.zone == Zone::Stack
            && let Some(h) = data.map(|d| d.half).filter(|h| *h != 0)
            && let Some((l, r)) = self.db.halves_of(o.card)
        {
            return if h == 1 { l } else { r };
        }
        o.card
    }

    /// 709.5: a Room permanent's characteristics: the name, mana cost and rules text of its
    /// unlocked halves only (709.5a: the shared types always); `bits` are its unlocked
    /// designations (709.5c). `None` for a card that isn't a Room.
    pub(crate) fn room_chars(&self, room: CardId, bits: u8, controller: PlayerId) -> Option<Chars> {
        let (l, r) = self.db.halves_of(room)?;
        if !self.db.def(l).subtypes.iter().any(|t| t == "room") {
            return None;
        }
        let open: Vec<CardId> =
            [(0, l), (1, r)].into_iter().filter(|(h, _)| bits & (1 << h) != 0).map(|(_, c)| c).collect();
        let d = self.db.def(room);
        let mana_cost =
            open.iter().filter_map(|&c| self.db.def(c).mana_cost).fold(None, |acc: Option<tcg_ir::ManaCost>, m| {
                let mut a = acc.unwrap_or_default();
                a.add(&m);
                Some(a)
            });
        let name = open.iter().map(|&c| self.db.def(c).name.clone()).collect::<Vec<_>>().join(" // ");
        let abilities = open
            .iter()
            .flat_map(|&c| {
                self.db.def(c).abilities.iter().enumerate().filter_map(move |(i, a)| match a {
                    Ability::Keyword(k, args) => Some(AbilityInst {
                        def: AbilityRef::Keyword(k.clone()),
                        args: args.iter().map(crate::interp::constant).collect(),
                        provenance: Provenance::Printed,
                    }),
                    Ability::Hidden(_) => None,
                    _ => Some(AbilityInst::printed(AbilityRef::Card { card: c, index: i as u16 })),
                })
            })
            .collect();
        Some(Chars {
            card: room,
            name,
            mana_cost,
            colors: colors_of(mana_cost),
            supertypes: d.supertypes.clone(),
            types: d.types.clone(),
            subtypes: d.subtypes.clone(),
            power: None,
            toughness: None,
            mana_value: mana_cost.map_or(0, |c| c.mana_value()),
            controller,
            abilities,
            lent_mana: 0,
        })
    }

    /// 708.2a: a face-down object's characteristics: with `two`, a 2/2 creature with no text, name,
    /// subtypes or mana cost (702.168a, 701.58a: disguised or cloaked, with ward {2}); else none.
    pub(super) fn face_down_chars(
        &self,
        card: crate::db::CardId,
        controller: PlayerId,
        down_as: crate::state::FaceDown,
        two: bool,
    ) -> Chars {
        // 708.2: the characteristics the effect that put it there lists.
        if two && let crate::state::FaceDown::Put(Some(listed)) = down_as {
            return Chars { card, ..self.card_chars(listed, controller, true) };
        }
        Chars {
            card,
            name: String::new(),
            mana_cost: None,
            colors: 0,
            supertypes: Vec::new(),
            types: if two { alloc::vec![tcg_ir::CardType::Creature] } else { Vec::new() },
            subtypes: Vec::new(),
            power: two.then_some(2),
            toughness: two.then_some(2),
            mana_value: 0,
            controller,
            abilities: if two && down_as.ward() {
                alloc::vec![AbilityInst {
                    def: AbilityRef::Keyword("ward".into()),
                    args: alloc::vec![crate::value::Value::Cost(alloc::sync::Arc::new(tcg_ir::Cost {
                        mana: Some(ManaCost { generic: 2, ..Default::default() }),
                        parts: Vec::new(),
                    }))],
                    provenance: Provenance::Printed,
                }]
            } else {
                Vec::new()
            },
            lent_mana: 0,
        }
    }

    /// The copiable values of an object (613.1): its card's printed characteristics.
    pub(crate) fn base_chars(&self, id: ObjectId) -> Option<Chars> {
        let o = self.state.object(id)?;
        // 406.3a, 708.2: a face-down card has no characteristics; 708.2a: a face-down spell or
        // permanent is a 2/2 creature with no text, no name, no subtypes and no mana cost (its
        // copiable values: other effects apply on top).
        if o.face_down {
            // 701.40a, 701.58a: a card manifested or cloaked is a 2/2 face-down creature card as soon
            // as it is turned face down, before it is put onto the battlefield (Grafdigger's Cage's
            // ruling: a creature card in a library that can't enter); 708.3: so is one an effect puts there.
            let two = matches!(o.zone, Zone::Stack | Zone::Battlefield) || o.down_as.entering();
            return Some(self.face_down_chars(o.card, o.controller, o.down_as, two));
        }
        let card = self.face_card(id);
        // 709.5: a Room on the battlefield has the name, mana cost and rules text of its unlocked
        // halves only (709.5a: the shared types always).
        if o.zone == Zone::Battlefield
            && let Some(c) = self.room_chars(o.card, self.state.unlocked(id), o.controller)
        {
            return Some(c);
        }
        // An ability on the stack has no abilities of its own.
        let mut c = self.card_chars(card, o.controller, o.instance != NO_INSTANCE);
        // 111.3: a token's P/T set by the effect that created it.
        if let Some((p, t)) = o.base_pt {
            (c.power, c.toughness) = (Some(p), Some(t));
        }
        // 712.6d: a nonmodal card back face up has its front face's mana value; a modal back face, an
        // Adventure (716.3b) and a split half (709.3b) have their own.
        if o.transformed && !self.db.def(o.card).modal {
            c.mana_value = self.db.def(o.card).mana_cost.map_or(0, |m| m.mana_value());
        }
        // 202.3e: on the stack, each {X} counts as the number chosen for it (it was left out: Blaze
        // with X=3 had mana value 1; found by XMage).
        if o.zone == Zone::Stack
            && let Some(x) = c.mana_cost.map(|m| m.x).filter(|x| *x > 0)
        {
            c.mana_value += x * self.state.stack_data(id).map_or(0, |sd| sd.x);
        }
        Some(c)
    }

    /// 111.1, 614.1a: whether the tokens an event would create ("if one or more artifact tokens would be
    /// created") match `q`: their definition, or a token copy's copiable values, judged as an object under
    /// `controller` that doesn't exist yet. A bound: a token copy's exceptions (707.9: "except it's an
    /// artifact") aren't applied here.
    pub(crate) fn token_def_matches(
        &self,
        ctx: crate::interp::Ctx,
        env: &[crate::value::Value],
        card: CardId,
        controller: PlayerId,
        copy: Option<&crate::events::CopyOrigin>,
        q: &tcg_ir::Pred,
    ) -> bool {
        const TOKEN: ObjectId = ObjectId(tcg_base::Id { slot: u32::MAX - 1, generation: u32::MAX });
        let chars = Arc::new(match copy.and_then(|c| c.values.as_deref()) {
            Some(v) => Chars { controller, ..v.clone() },
            None => self.card_chars(card, controller, true),
        });
        self.matches_in(&|id| if id == TOKEN { Some(chars.clone()) } else { self.chars(id) }, ctx, env, TOKEN, q)
    }

    /// The characteristics printed on a definition (a face's, for a card with several).
    pub(super) fn card_chars(&self, card: CardId, controller: PlayerId, with_abilities: bool) -> Chars {
        let d = self.db.def(card);
        let abilities = if with_abilities {
            d.abilities
                .iter()
                .enumerate()
                .filter_map(|(i, a)| match a {
                    // A printed keyword's arguments are constants (`flashback {2}{U}`).
                    Ability::Keyword(k, args) => Some(AbilityInst {
                        def: AbilityRef::Keyword(k.clone()),
                        args: args.iter().map(crate::interp::constant).collect(),
                        provenance: Provenance::Printed,
                    }),
                    // A hidden ability is only granted by an effect of the card (`GrantOwn`).
                    Ability::Hidden(_) => None,
                    _ => Some(AbilityInst::printed(AbilityRef::Card { card, index: i as u16 })),
                })
                .collect()
        } else {
            Vec::new()
        };
        Chars {
            card,
            name: d.name.clone(),
            mana_cost: d.mana_cost,
            // 202.2e, 111.3: stated colors, else the mana cost's.
            colors: if d.colors.is_empty() {
                colors_of(d.mana_cost)
            } else {
                // A stated color "colorless" (index 5) has no bit: the object is colorless.
                d.colors.iter().filter(|&&c| c < 5).fold(0, |m, c| m | 1 << c)
            },
            supertypes: d.supertypes.clone(),
            types: d.types.clone(),
            // 702.73a: changeling is a characteristic-defining ability (every creature type),
            // applied first in layer 4 (613.3): part of the base here, so a later "loses all
            // abilities" doesn't take the types away, and a copy has it through the keyword.
            subtypes: if d.abilities.iter().any(|a| matches!(a, Ability::Keyword(k, _) if k == "changeling")) {
                let mut s = d.subtypes.clone();
                s.extend(tcg_ir::CREATURE_TYPES.iter().map(|t| String::from(*t)));
                s.sort();
                s.dedup();
                s
            } else {
                d.subtypes.clone()
            },
            power: d.power,
            toughness: d.toughness,
            mana_value: d.mana_cost.map_or(0, |c| c.mana_value()),
            controller,
            abilities,
            lent_mana: 0,
        }
    }
}

/// 205.3i: land types (setting one replaces the land types, 205.1a).
pub(super) const BASIC_LAND_TYPES: [&str; 5] = ["plains", "island", "swamp", "mountain", "forest"];

pub(super) fn colors_of(cost: Option<ManaCost>) -> u8 {
    // 202.2: the colors of its mana symbols (a Phyrexian symbol is of its color, a hybrid
    // symbol of both, 105.2).
    cost.map_or(0, |c| c.color_bits())
}
