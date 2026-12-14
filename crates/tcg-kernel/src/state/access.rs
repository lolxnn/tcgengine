//! Reading the state: zones, objects, players, the stack, last known information (608.2h), and
//! scopes (a batch's changes, committed or rolled back as one).

use super::*;

impl State {
    pub fn new(players: u8, seed: u64, limits: Limits) -> State {
        let player = Player {
            life: 20, // 103.4
            library: Vec::new(),
            hand: Vec::new(),
            graveyard: Vec::new(),
            lost: None,
            drew_from_empty: false,
            lands_played: 0,
            turn_began: 0,
            mulligans: 0,
            mana: Vec::new(),
            counters: Vec::new(),
            left: false,
        };
        State {
            core: Core {
                objects: Arena::new(),
                players: (0..players).map(|_| player.clone()).collect(),
                battlefield: Vec::new(),
                exile: Vec::new(),
                command: Vec::new(),
                stack: Vec::new(),
                stack_data: Vec::new(),
                links: Vec::new(),
                encoded: Vec::new(),
                entered_as: Vec::new(),
                history: Vec::new(),
                turn_marks: (0, 0),
                phased: Vec::new(),
                phased_with: Vec::new(),
                ending: false,
                delayed: Vec::new(),
                next_delayed: 0,
                skip_combat: Vec::new(),
                added_phases: Vec::new(),
                phases_added: 0,
                added_phase: 0,
                player_control: Vec::new(),
                lki: Vec::new(),
                effects: Vec::new(),
                next_effect: 0,
                left_game: 0,
                blessed: Vec::new(),
                monarch: None,
                day_night: None,
                extra_turns: Vec::new(),
                enter_transformed: Vec::new(),
                staging: Vec::new(),
                regular: None,
                adventures: Vec::new(),
                commanders: Vec::new(),
                commander_casts: Vec::new(),
                commander_damage: Vec::new(),
                commander_stays: Vec::new(),
                triggers: Vec::new(),
                drawn_this_turn: Vec::new(),
                triggered_this_turn: Vec::new(),
                ignoring: Vec::new(),
                successors: Vec::new(),
                damaged_players: Vec::new(),
                damage_history: Vec::new(),
                loyalty_used: Vec::new(),
                activated: Vec::new(),
                prepared: Vec::new(),
                pairs: Vec::new(),
                unlocked: Vec::new(),
                cast_via: Vec::new(),
                paid_with: Vec::new(),
                crafting: Vec::new(),
                crafted_with: Vec::new(),
                saddled: Vec::new(),
                saddlers: Vec::new(),
                plotted: Vec::new(),
                warped: Vec::new(),
                foretold: Vec::new(),
                designations: Vec::new(),
                spent_perm: Vec::new(),
                spent_from_perm: Vec::new(),
                prepare_copies: Vec::new(),
                memory: Vec::new(),
                modes_chosen: Vec::new(),
                permissions_used: Vec::new(),
                turn_number: 0,
                active: PlayerId(0),
                step: None,
                starting: None,
                combat: None,
                batches_this_turn: 0,
                rng: Pcg64::new(u128::from(seed), 0x7463_672d_656e_6769_6e65), // stream: "tcg-engine"
                next_timestamp: 1,
                next_event: 0,
                next_batch: 0,
                next_instance: 0,
                outcome: None,
            },
            log: Vec::new(),
            scopes: Vec::new(),
            revealed: Vec::new(),
            limits,
            checks: check::Checks::default(),
        }
    }

    /// Every object in the game, in any zone.
    pub(crate) fn all_objects(&self) -> impl Iterator<Item = &Object> {
        self.core.objects.iter().map(|(_, o)| o)
    }

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.core.objects.get(id.0)
    }

    pub fn players(&self) -> u8 {
        self.core.players.len() as u8
    }

    pub fn player(&self, p: PlayerId) -> &Player {
        &self.core.players[p.0 as usize]
    }

    pub fn battlefield(&self) -> &[ObjectId] {
        &self.core.battlefield
    }

    pub fn exile(&self) -> &[ObjectId] {
        &self.core.exile
    }

    pub fn command(&self) -> &[ObjectId] {
        &self.core.command
    }

    pub fn stack(&self) -> &[ObjectId] {
        &self.core.stack
    }

    /// 724.1: the player controlling `p` right now, if any.
    pub fn controlled_by(&self, p: PlayerId) -> Option<PlayerId> {
        let turn = self.core.turn_number;
        self.core.player_control.iter().find(|(x, _, t)| *x == p && *t == Some(turn)).map(|(_, c, _)| *c)
    }

    pub fn delayed(&self) -> &[DelayedTrigger] {
        &self.core.delayed
    }

    /// 500.11: whether the player skips the combat phase about to begin (which uses it up).
    pub(crate) fn take_combat_skip(&mut self, p: PlayerId) -> bool {
        match self.core.skip_combat.iter().position(|q| *q == p) {
            Some(i) => {
                self.core.skip_combat.remove(i);
                true
            }
            None => false,
        }
    }

    /// 704.5b: a state-based-action check happened, so no player has attempted a draw from an
    /// empty library since the last check (whether or not the check made one lose: a replacement
    /// or a "can't lose the game" effect leaves nothing for a later check to find).
    pub(crate) fn sba_checked(&mut self) {
        for p in &mut self.core.players {
            p.drew_from_empty = false;
        }
    }

    /// 500.8: the phases added after the phase that ended, in the order they were created.
    pub(crate) fn take_added_phases(&mut self) -> Vec<Vec<(tcg_ir::PhaseName, u32)>> {
        core::mem::take(&mut self.core.added_phases)
    }

    /// Which added phase is the current one (0: none).
    pub(crate) fn added_phase(&self) -> u32 {
        self.core.added_phase
    }

    pub(crate) fn set_added_phase(&mut self, id: u32) {
        self.core.added_phase = id;
    }

    pub fn ending_turn(&self) -> bool {
        self.core.ending
    }

    pub fn phased(&self) -> &[ObjectId] {
        &self.core.phased
    }

    /// 702.26b: whether this is a phased-out permanent (treated as though it doesn't exist).
    pub(crate) fn phased_out(&self, o: ObjectId) -> bool {
        self.core.phased.contains(&o)
    }

    /// 702.26g: what phased out indirectly, with what.
    pub(crate) fn phased_with(&self) -> &[(ObjectId, ObjectId)] {
        &self.core.phased_with
    }

    pub fn links(&self) -> &[(ObjectId, ObjectId, bool)] {
        &self.core.links
    }

    /// 702.99b-c: the creature this card is encoded on, while the card is in exile and the creature on
    /// the battlefield (the pair is dropped as either leaves its zone).
    pub(crate) fn encoded_on(&self, card: ObjectId) -> Option<ObjectId> {
        self.core.encoded.iter().find(|(c, _)| *c == card).map(|&(_, on)| on).filter(|&on| {
            self.object(card).is_some_and(|o| o.zone == Zone::Exile)
                && self.object(on).is_some_and(|o| o.zone == Zone::Battlefield)
        })
    }

    pub fn stack_data(&self, id: ObjectId) -> Option<&StackData> {
        self.core.stack_data.iter().find(|(o, _)| *o == id).map(|(_, d)| d)
    }

    pub fn effects(&self) -> &[RecordedEffect] {
        &self.core.effects
    }

    pub fn triggers(&self) -> &[PendingTrigger] {
        &self.core.triggers
    }

    /// 400.7: the object `id` became by its zone change this turn (live or not).
    pub(super) fn hop(&self, id: ObjectId) -> Option<ObjectId> {
        self.core.successors.iter().rev().find(|(a, _)| *a == id).map(|(_, b)| *b)
    }

    /// 400.7: the object `id` became by its most recent zone change, if that object still exists (in
    /// any zone: an effect finds it only in a public one, 400.7e, 400.7j). Read only through
    /// `follow`, which states why (step 6, invariant 4).
    pub(super) fn successor(&self, id: ObjectId) -> Option<ObjectId> {
        self.hop(id).filter(|b| self.object(*b).is_some())
    }

    /// The card an object is, or became through its zone changes (400.7), or was as it last
    /// existed: what a copy of "this object" is made from once it has left (Paradigm's ruling:
    /// the copy is made even if the card has left exile; 707.12).
    pub(crate) fn card_of(&self, id: ObjectId) -> Option<crate::db::CardId> {
        let mut cur = id;
        for _ in 0..64 {
            if let Some(o) = self.object(cur) {
                return Some(o.card);
            }
            match self.follow_hop(cur, crate::invariants::Why::CardIdentity) {
                Some(b) => cur = b,
                None => break,
            }
        }
        self.lki(id).map(|l| l.card)
    }

    /// 700.2: the modes `source`'s ability `ability` chose (this turn only, with `this_turn`).
    pub fn modes_chosen(&self, source: ObjectId, ability: u16, this_turn: bool) -> u32 {
        let turn = self.core.turn_number;
        self.core
            .modes_chosen
            .iter()
            .filter(|(o, a, t, _)| *o == source && *a == ability && (!this_turn || *t == turn))
            .fold(0, |m, x| m | x.3)
    }

    /// 601.3: whether `source`'s once-each-turn permission `rule` (its hash) was used this turn.
    pub fn permission_used(&self, source: ObjectId, rule: u64) -> bool {
        let turn = self.core.turn_number;
        self.core.permissions_used.iter().any(|&(o, k, t)| o == source && k == rule && t == turn)
    }
    pub fn memory(&self, id: ObjectId) -> Option<&Value> {
        self.core.memory.iter().find(|(o, _)| *o == id).map(|(_, v)| v)
    }

    /// 702.95: the recorded pairs (validity is the game's: `Game::paired_with`).
    pub(crate) fn pairs(&self) -> &[(ObjectId, ObjectId, PlayerId)] {
        &self.core.pairs
    }

    /// 601.2h: the mana spent to cast a spell, or the spell a permanent was, by color.
    pub(crate) fn mana_spent(&self, o: ObjectId) -> [u8; 6] {
        self.stack_data(o)
            .map(|d| d.spent)
            .filter(|s| *s != [0; 6])
            .or_else(|| self.core.spent_perm.iter().find(|(x, _)| *x == o).map(|(_, s)| *s))
            // 608.2h: a spell that has left the stack (countered), as it last existed there.
            .or_else(|| self.lki(o).and_then(|l| l.spell.as_ref()).map(|b| b.1.spent))
            .unwrap_or_default()
    }

    /// 106.3: the units of mana spent to cast a spell, or the spell a permanent was, with their
    /// sources (608.2h: as it last existed on the stack if it has left).
    pub(crate) fn mana_spent_from(&self, o: ObjectId) -> Vec<(u8, ManaSource)> {
        self.stack_data(o)
            .map(|d| d.spent_from.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| self.core.spent_from_perm.iter().find(|(x, _)| *x == o).map(|(_, s)| s.clone()))
            .or_else(|| self.lki(o).and_then(|l| l.spell.as_ref()).map(|b| b.1.spent_from.clone()))
            .unwrap_or_default()
    }

    /// 601.2b: whether this named optional additional cost was paid to cast the spell (608.2h:
    /// as it last existed on the stack).
    pub(crate) fn paid_optional(&self, o: ObjectId, label: &str) -> bool {
        self.times_paid(o, label) > 0
    }

    /// 702.157a: how many times it was paid.
    pub(crate) fn times_paid(&self, o: ObjectId, label: &str) -> usize {
        let times = |ls: &[alloc::string::String]| ls.iter().filter(|l| *l == label).count();
        self.stack_data(o)
            .map(|d| times(&d.optional))
            .or_else(|| self.lki(o).and_then(|l| l.spell.as_ref()).map(|b| times(&b.1.optional)))
            .filter(|n| *n > 0)
            // The permanent the spell became.
            .unwrap_or_else(|| self.core.cast_via.iter().filter(|(x, l)| *x == o && l == label).count())
    }

    /// 118.9, 601.2h: what the alternative cost a spell, or the permanent it became, was cast with was
    /// paid with (608.2h: as it last existed on the stack).
    pub(crate) fn paid_with(&self, o: ObjectId) -> Vec<ObjectId> {
        self.stack_data(o)
            .map(|d| d.paid_with.clone())
            .filter(|v| !v.is_empty())
            .or_else(|| self.lki(o).and_then(|l| l.spell.as_ref()).map(|b| b.1.paid_with.clone()))
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| self.core.paid_with.iter().filter(|(x, _)| *x == o).map(|(_, p)| *p).collect())
    }

    /// 702.167c: the exiled cards used to craft the permanent `o`: those its craft ability's cost exiled that
    /// are still in exile (a token exiled with them has ceased to exist, 111.7; a card that left is a new
    /// object, 400.7).
    pub(crate) fn used_to_craft(&self, o: ObjectId) -> Vec<ObjectId> {
        self.core
            .crafted_with
            .iter()
            .filter(|(x, m)| *x == o && self.object(*m).is_some_and(|c| c.zone == Zone::Exile))
            .map(|(_, m)| *m)
            .collect()
    }

    /// 118.9: the named alternative cost a spell, or the permanent it became, was cast with.
    pub(crate) fn cast_via(&self, o: ObjectId) -> Option<&str> {
        self.stack_data(o)
            .and_then(|d| d.via.as_deref())
            .or_else(|| self.core.cast_via.iter().find(|(x, _)| *x == o).map(|(_, l)| l.as_str()))
            .or_else(|| self.lki(o).and_then(|l| l.spell.as_ref()).and_then(|b| b.1.via.as_deref()))
    }

    /// 601.3: whether a spell was cast under this named permission (608.2h: as it last existed on the
    /// stack); the permanent it became has the name in `cast_via`, read by `times_paid`.
    pub(crate) fn cast_under(&self, o: ObjectId, label: &str) -> bool {
        self.stack_data(o)
            .or_else(|| self.lki(o).and_then(|l| l.spell.as_ref()).map(|b| &b.1))
            .is_some_and(|d| d.under.as_deref() == Some(label))
    }

    /// 702.171b: whether the permanent is saddled.
    pub(crate) fn saddled(&self, o: ObjectId) -> bool {
        self.core.saddled.contains(&o)
    }
    /// 701.37b, 701.54b: the value of `o`'s designation of that name, if it has it (608.2h: had
    /// it, as it last existed).
    pub(crate) fn designation(&self, o: ObjectId, name: &str) -> Option<i64> {
        match self.object(o) {
            Some(_) => self.core.designations.iter().find(|(x, n, _)| *x == o && n == name).map(|(.., v)| *v),
            None => self.lki(o)?.designations.iter().find(|(n, _)| n == name).map(|(_, v)| *v),
        }
    }
    pub(crate) fn designations_of(&self, o: ObjectId) -> Vec<(alloc::string::String, i64)> {
        self.core.designations.iter().filter(|(x, ..)| *x == o).map(|(_, n, v)| (n.clone(), *v)).collect()
    }
    /// 702.143a, 702.143c: the turn `o` became foretold, if it is a foretold card in exile or a
    /// spell that was one.
    pub(crate) fn foretold(&self, o: ObjectId) -> Option<u32> {
        if self.object(o).is_none_or(|x| !matches!(x.zone, Zone::Exile | Zone::Stack)) {
            return None;
        }
        self.core.foretold.iter().find(|(x, _)| *x == o).map(|(_, t)| *t)
    }
    /// 702.185b: the turn `o` became warped, if it is a warped card (in exile).
    pub(crate) fn warped(&self, o: ObjectId) -> Option<u32> {
        if self.object(o).is_none_or(|x| x.zone != Zone::Exile) {
            return None;
        }
        self.core.warped.iter().find(|(x, _)| *x == o).map(|(_, t)| *t)
    }
    /// 702.170a: the turn `o` became plotted, if it is a plotted card (in exile).
    pub(crate) fn plotted(&self, o: ObjectId) -> Option<u32> {
        if self.object(o).is_none_or(|x| x.zone != Zone::Exile) {
            return None;
        }
        self.core.plotted.iter().find(|(x, _)| *x == o).map(|(_, t)| *t)
    }
    /// 302.6: whether a permanent `controller` controls hasn't been under their control
    /// continuously since their most recent turn began ("summoning sick"). One that was there
    /// from setup (`control_turn` 0) isn't; one that came under control during or after that
    /// turn is, also on other players' turns (it used to be judged by the current turn alone, so
    /// a creature played on your turn could pay {T} on the next player's turn).
    pub(crate) fn summoning_sick(&self, o: ObjectId, controller: PlayerId) -> bool {
        self.object(o).is_some_and(|x| x.control_turn != 0 && x.control_turn >= self.player(controller).turn_began)
    }
    /// 702.30a: whether the permanent `o` came under `p`'s control since the beginning of `p`'s
    /// last upkeep: it was put onto the battlefield (a move or a token's creation) or its control
    /// changed to `p` after that upkeep began. During `p`'s own upkeep, "last" is the previous
    /// one. With no earlier upkeep of `p`'s, it did (it came under control after the game began).
    /// The log is read, not a turn number: an effect ending as a turn begins (before its upkeep)
    /// returns control in the same turn as that upkeep, but before it.
    pub(crate) fn came_under_control_since_last_upkeep(&self, o: ObjectId, p: PlayerId) -> bool {
        let log = &self.log;
        let current = (self.core.step == Some(Step::Upkeep) && self.core.active == p)
            .then(|| log.iter().rposition(|e| matches!(e.env.event, Event::StepBegan { step: Step::Upkeep })))
            .flatten();
        // The beginning of p's last upkeep: the latest upkeep begun in a turn of p's, other than
        // the current step.
        let mut upkeep = None;
        let mut last = None;
        for (i, e) in log.iter().enumerate().rev() {
            match &e.env.event {
                Event::StepBegan { step: Step::Upkeep } if Some(i) != current => upkeep = Some(i),
                Event::TurnBegan { player, .. } => {
                    if *player == p && upkeep.is_some() {
                        last = upkeep;
                        break;
                    }
                    upkeep = None;
                }
                _ => {}
            }
        }
        let Some(since) = last else { return true };
        // `o` has existed since it came under control, so an event after `since` that names it
        // as entering names this object (an id isn't reused while its object exists).
        log[since..].iter().filter(|e| !e.undone).any(|e| match &e.env.event {
            Event::Move { new: Some(n), to: Zone::Battlefield, .. } => *n == o,
            Event::CreateTokens { created, .. } => created.contains(&o),
            Event::ControlChanged { object, to, .. } => *object == o && *to == p,
            _ => false,
        })
    }
    /// 712.11a: `o`'s move onto the battlefield (being proposed) puts it there transformed.
    pub(crate) fn enters_transformed(&self, o: ObjectId) -> bool {
        self.core.enter_transformed.contains(&o)
    }
    /// 702.171c: the creatures that saddled `o` this turn.
    pub(crate) fn saddlers(&self, o: ObjectId) -> Vec<ObjectId> {
        self.core.saddlers.iter().filter(|(m, _)| *m == o).map(|(_, c)| *c).collect()
    }

    /// 709.5c: a Room's unlocked halves (bit 0 left, bit 1 right).
    pub fn unlocked(&self, o: ObjectId) -> u8 {
        self.core.unlocked.iter().find(|(x, _)| *x == o).map_or(0, |(_, b)| *b)
    }

    /// 723.3a: whether the permanent is prepared.
    pub fn prepared(&self, o: ObjectId) -> bool {
        self.core.prepared.contains(&o)
    }

    /// 723.3c: the prepared permanent a copy in exile was created for.
    pub fn prepare_copy_of(&self, copy: ObjectId) -> Option<ObjectId> {
        self.core.prepare_copies.iter().find(|(c, _)| *c == copy).map(|(_, p)| *p)
    }

    pub fn loyalty_used(&self, o: ObjectId) -> bool {
        self.core.loyalty_used.contains(&o)
    }

    pub fn activated_this_turn(&self, o: ObjectId, ability: u16) -> bool {
        self.core.activated.contains(&(o, ability))
    }

    /// 120.3: `to` was dealt damage this turn (by any source).
    pub fn damaged_object_this_turn(&self, to: ObjectId) -> bool {
        self.core.damage_history.iter().any(|(_, o)| *o == to)
    }

    pub fn dealt_damage(&self, source: ObjectId, to: ObjectId) -> bool {
        self.core.damage_history.contains(&(source, to))
    }

    pub fn damaged_this_turn(&self, p: PlayerId) -> bool {
        self.core.damaged_players.contains(&p)
    }

    pub fn drawn_this_turn(&self, id: ObjectId) -> bool {
        self.core.drawn_this_turn.contains(&id)
    }

    pub fn triggered_this_turn(&self, source: ObjectId, instance: u32) -> bool {
        self.core.triggered_this_turn.contains(&(source, instance))
    }

    /// 608.2h: remember an object's last known information before it leaves (the caller reads the
    /// projection as it was before the batch).
    pub fn remember_lki(&mut self, id: ObjectId, lki: Lki) {
        self.core.lki.push((id, lki));
    }

    /// 608.2h: a permanent that entered this turn, as it was when it entered.
    pub fn remember_entered(&mut self, id: ObjectId, c: alloc::sync::Arc<crate::chars::Chars>) {
        self.core.entered_as.push((id, c));
    }

    /// 608.2i: what the objects of an event were as it happened.
    pub(crate) fn witness(&mut self, event: u64, objects: Vec<Witness>) {
        self.core.history.push((event, objects));
    }

    pub(crate) fn witnesses(&self, event: u64) -> &[Witness] {
        self.core.history.iter().rev().find(|(e, _)| *e == event).map_or(&[], |(_, w)| w)
    }

    /// An object that is gone, as it was in the latest event it is remembered from.
    pub(crate) fn witnessed(&self, id: ObjectId) -> Option<&Witness> {
        self.core.history.iter().rev().find_map(|(_, w)| w.iter().find(|w| w.id == id))
    }

    pub fn entered_as(&self, id: ObjectId) -> Option<&alloc::sync::Arc<crate::chars::Chars>> {
        self.core.entered_as.iter().rev().find(|(o, _)| *o == id).map(|(_, c)| c)
    }

    pub fn lki(&self, id: ObjectId) -> Option<&Lki> {
        self.core.lki.iter().rev().find(|(o, _)| *o == id).map(|(_, l)| l)
    }

    /// 116.2d: whether a player ignores this static ability's effect this turn.
    pub fn ignores(&self, p: PlayerId, source: ObjectId, ability: u32) -> bool {
        self.core.ignoring.contains(&(p, source, ability))
    }

    pub fn turn_number(&self) -> u32 {
        self.core.turn_number
    }

    /// 903.3: the owner of the commander this object is (its physical card), if it is one.
    pub fn commander_of(&self, o: ObjectId) -> Option<PlayerId> {
        let i = self.object(o)?.instance;
        self.core.commanders.iter().find(|(x, _)| *x == i).map(|(_, p)| *p)
    }

    /// 903.3e: the objects that are these players' commanders, in every zone.
    pub fn commanders_of(&self, players: &[PlayerId]) -> Vec<ObjectId> {
        let mut all: Vec<ObjectId> = self.battlefield().to_vec();
        all.extend(self.stack());
        all.extend(self.exile());
        all.extend(self.command());
        for p in 0..self.players() {
            let pl = self.player(PlayerId(p));
            all.extend(pl.hand.iter().chain(&pl.graveyard).chain(&pl.library));
        }
        all.retain(|&o| self.commander_of(o).is_some_and(|p| players.contains(&p)));
        all
    }

    /// 903.8: the casts from the command zone of these players' commanders, in all.
    pub fn commander_casts_by(&self, players: &[PlayerId]) -> u32 {
        self.core
            .commander_casts
            .iter()
            .filter(|(i, _)| self.core.commanders.iter().any(|(x, p)| x == i && players.contains(p)))
            .map(|(_, n)| n)
            .sum()
    }

    /// 903.8: how many times this commander has been cast from the command zone.
    pub fn commander_casts(&self, o: ObjectId) -> u32 {
        let Some(i) = self.object(o).map(|x| x.instance) else { return 0 };
        self.core.commander_casts.iter().find(|(x, _)| *x == i).map_or(0, |(_, n)| *n)
    }

    /// 903.3: the commanders' physical cards and their owners.
    pub fn commander_cards(&self) -> &[(u32, PlayerId)] {
        &self.core.commanders
    }

    /// 903.8: the same count by physical card.
    pub fn commander_casts_of(&self, instance: u32) -> u32 {
        self.core.commander_casts.iter().find(|(x, _)| *x == instance).map_or(0, |(_, n)| *n)
    }

    /// 903.10a: the combat damage commanders have dealt to players: (commander's physical card,
    /// player, total).
    pub fn commander_damage(&self) -> &[(u32, PlayerId, u32)] {
        &self.core.commander_damage
    }

    /// 903.9a: commanders in a graveyard or exile their owner hasn't been asked about yet.
    pub(crate) fn commander_returns(&self) -> Vec<ObjectId> {
        let mut out = Vec::new();
        for p in 0..self.players() {
            out.extend(self.player(PlayerId(p)).graveyard.iter().copied());
        }
        out.extend(self.exile().iter().copied());
        out.retain(|o| self.commander_of(*o).is_some() && !self.core.commander_stays.contains(o));
        out
    }

    /// Setup (903.6, 903.7): designate a commander; set a starting life total.
    pub(crate) fn setup_commander(&mut self, o: ObjectId, owner: PlayerId) {
        let i = self.object(o).expect("commander").instance;
        self.core.commanders.push((i, owner));
    }

    pub(crate) fn setup_life(&mut self, life: i64) {
        for p in &mut self.core.players {
            p.life = life;
        }
    }

    /// 716.3d: whether `p` may cast `o` from exile, having sent it on an Adventure.
    pub fn on_adventure(&self, o: ObjectId, p: PlayerId) -> bool {
        self.core.adventures.contains(&(o, p))
    }

    /// 500.7: take the next extra turn (the most recently created) of a player still in the game.
    pub(crate) fn take_extra_turn(&mut self) -> Option<PlayerId> {
        while let Some(p) = self.core.extra_turns.pop() {
            if self.core.players[p.0 as usize].lost.is_none() {
                return Some(p);
            }
        }
        None
    }

    /// 500.7: whose regular turn came last (the turn order continues from it).
    pub(crate) fn regular_turn(&self) -> Option<PlayerId> {
        self.core.regular
    }

    pub(crate) fn set_regular_turn(&mut self, p: PlayerId) {
        self.core.regular = Some(p);
    }

    /// 702.131c: whether the player has the city's blessing.
    pub fn blessed(&self, p: PlayerId) -> bool {
        self.core.blessed.contains(&p)
    }

    /// 702.174a: the opponent chosen as this named optional cost was paid for the spell, or the permanent it
    /// became.
    pub(crate) fn cost_opponent(&self, o: ObjectId, label: &str) -> Option<PlayerId> {
        (0..self.players()).map(PlayerId).find(|p| self.paid_optional(o, &alloc::format!("{label}:{}", p.0)))
    }

    /// 726: the monarch, if there is one.
    pub fn monarch(&self) -> Option<PlayerId> {
        self.core.monarch
    }

    /// 732.1: day or night (`None`: neither, as the game starts).
    pub fn day_night(&self) -> Option<super::DayNight> {
        self.core.day_night
    }

    pub fn active(&self) -> PlayerId {
        self.core.active
    }

    pub fn step(&self) -> Option<Step> {
        self.core.step
    }

    pub fn starting_player(&self) -> Option<PlayerId> {
        self.core.starting
    }

    /// 103.1: the player determined to choose who plays first.
    pub fn chooser(&self) -> Option<PlayerId> {
        self.log.iter().rev().find_map(|e| match e.env.event {
            Event::ChooserDetermined { player } => Some(player),
            _ => None,
        })
    }

    pub fn combat(&self) -> Option<&Combat> {
        self.core.combat.as_ref()
    }

    /// 506.1: the current step is one of the combat phase's. (The combat record exists only once
    /// a creature attacks; "is there combat" is this, not the record.)
    pub fn in_combat_phase(&self) -> bool {
        matches!(
            self.core.step,
            Some(
                Step::BeginningOfCombat
                    | Step::DeclareAttackers
                    | Step::DeclareBlockers
                    | Step::CombatDamage
                    | Step::EndOfCombat
            )
        )
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.core.outcome
    }

    pub fn log(&self) -> &[LogEntry] {
        &self.log
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn object_count(&self) -> u32 {
        self.core.objects.len()
    }

    /// Objects that are physical cards (abilities on the stack excluded).
    pub fn card_count(&self) -> u32 {
        // Physical cards: not abilities on the stack, not tokens (111.1), not emblems (114.1).
        let here = self.core.objects.iter().filter(|(_, o)| o.instance != NO_INSTANCE && !o.token && !o.emblem).count();
        here as u32 + self.core.left_game
    }

    /// Players still in the game, in turn order starting with `from`.
    pub fn turn_order_from(&self, from: PlayerId) -> Vec<PlayerId> {
        let n = self.players();
        (0..n).map(|i| PlayerId((from.0 + i) % n)).filter(|p| self.player(*p).lost.is_none()).collect()
    }

    pub fn new_batch(&mut self) -> BatchId {
        self.core.next_batch += 1;
        BatchId(self.core.next_batch)
    }

    /// The id of an event that is replaced and never happens: the lineage of its descendants
    /// (614.5, arch: engine.events.envelope).
    pub fn new_lineage(&mut self) -> EventId {
        self.core.next_event += 1;
        EventId(self.core.next_event)
    }

    pub fn envelope(&mut self, batch: BatchId, cause: Cause, event: Event) -> EventEnv {
        self.core.next_event += 1;
        let id = EventId(self.core.next_event);
        EventEnv { id, batch, lineage: id, cause, event }
    }

    /// Scenario setup: counters an object begins the game with (a planeswalker's loyalty).
    pub fn setup_counters(&mut self, id: ObjectId, kind: &str, n: u32) {
        if let Some(o) = self.core.objects.get_mut(id.0) {
            o.counters.push((alloc::string::String::from(kind), n));
            o.counters.sort();
        }
    }

    pub fn setup_card(&mut self, card: CardId, owner: PlayerId, zone: Zone) -> Option<ObjectId> {
        let ts = self.timestamp();
        let instance = self.core.next_instance;
        self.core.next_instance += 1;
        let known_to = match zone {
            z if z.is_public() => PlayerSet::all(self.players()),
            Zone::Hand => PlayerSet::only(owner),
            _ => PlayerSet::EMPTY,
        };
        let id = ObjectId(self.core.objects.insert(Object {
            card,
            instance,
            owner,
            controller: owner,
            zone,
            tapped: false,
            damage: 0,
            timestamp: ts,
            control_turn: 0,
            attached: None,
            counters: Vec::new(),
            token: false,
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
            known_to,
        })?);
        match zone {
            Zone::Library => self.core.players[owner.0 as usize].library.push(id),
            Zone::Battlefield => self.core.battlefield.push(id),
            Zone::Hand => self.core.players[owner.0 as usize].hand.push(id),
            Zone::Graveyard => self.core.players[owner.0 as usize].graveyard.push(id),
            // 903.6: commanders begin the game in the command zone.
            Zone::Command => self.core.command.push(id),
            Zone::Staging => self.core.staging.push(id),
            // Scenario setup: a card already in exile (PlayerSetup::exile; found by XMage tests
            // starting with one: they panicked).
            Zone::Exile => self.core.exile.push(id),
            _ => unreachable!(
                "setup places cards in libraries, hands, graveyards, exile, the battlefield and the command zone"
            ),
        }
        Some(id)
    }

    pub(super) fn timestamp(&mut self) -> u64 {
        let t = self.core.next_timestamp;
        self.core.next_timestamp += 1;
        t
    }

    /// Whether an announcement or payment is in progress (734 scopes open).
    pub fn in_scope(&self) -> bool {
        !self.scopes.is_empty()
    }

    pub fn open_scope(&mut self) {
        self.scopes.push((self.core.clone(), self.log.len()));
    }

    pub fn commit_scope(&mut self) {
        self.scopes.pop();
        if self.scopes.is_empty() {
            self.revealed.clear();
        }
    }

    /// 734: restore the rules state as it was when the scope opened, keeping what players saw.
    /// The log is append-only (arch: engine.api.replay): a `RolledBack` record is appended.
    pub fn rollback_scope(&mut self) {
        let Some((saved, from)) = self.scopes.pop() else { return };
        self.core = saved;
        for e in &mut self.log[from..] {
            e.undone = true;
        }
        let all = PlayerSet::all(self.players());
        let revealed = core::mem::take(&mut self.revealed);
        for (id, _) in self
            .core
            .objects
            .iter()
            .filter(|(_, o)| revealed.contains(&o.instance))
            .map(|(i, o)| (i, o.instance))
            .collect::<Vec<_>>()
        {
            if let Some(o) = self.core.objects.get_mut(id) {
                o.known_to = all;
            }
        }
        if !self.scopes.is_empty() {
            self.revealed = revealed;
        }
        // The record takes no ids from the rules state: rollback restores it exactly.
        let env = EventEnv {
            id: EventId(0),
            batch: BatchId(0),
            lineage: EventId(0),
            cause: Cause::Procedure,
            event: Event::RolledBack,
        };
        self.log.push(LogEntry { env, visibility: Visibility::Public, undone: false });
    }
}
