//! Evaluating expressions and predicates (arch: engine.interp.expressions): values, object sets, counts, characteristics
//! (projected, or last known information, 608.2h), and whether an object matches a predicate.

use super::*;

mod casting;
mod characteristics;
mod history;
mod objects;
mod players;
mod values;
mod votes;
use crate::invariants::Why;

/// 701.38: whether a vote (an option's number, an object, a player) is for `x`.
fn vote_matches(vote: &Value, x: &Value) -> bool {
    match vote {
        Value::Int(n) => matches!(x, Value::Int(m) if m == n),
        Value::Object(o) => x.objects().contains(o),
        Value::Player(p) => x.players().contains(p),
        _ => false,
    }
}

impl Game {
    pub(crate) fn eval(&self, ctx: Ctx, env: &[Value], e: &Expr) -> Value {
        self.eval_in(&|id| self.chars(id), ctx, env, e)
    }

    /// Evaluate against a characteristics view: the projection, or inside the layer loop the
    /// partial projection (arch: engine.interp.expressions).
    pub(crate) fn eval_in(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        match e {
            Expr::Int { .. }
            | Expr::Bool { .. }
            | Expr::PredLit { .. }
            | Expr::CostLit { .. }
            | Expr::Mana { .. }
            | Expr::Var { .. }
            | Expr::X
            | Expr::Add { .. }
            | Expr::Sub { .. }
            | Expr::Mul { .. }
            | Expr::Div { .. }
            | Expr::Compare { .. }
            | Expr::And { .. }
            | Expr::Or { .. }
            | Expr::Not { .. }
            | Expr::When { .. }
            | Expr::ManaTimes { .. }
            | Expr::MaxOver { .. }
            | Expr::SumOver { .. }
            | Expr::Share { .. } => self.eval_values(cv, ctx, env, e),
            Expr::You
            | Expr::ActivePlayer
            | Expr::Opponents { .. }
            | Expr::Players
            | Expr::PlayersFrom { .. }
            | Expr::PlayersExcept { .. }
            | Expr::PlayersOrObjects { .. }
            | Expr::SomePlayer { .. }
            | Expr::DefendingPlayer
            | Expr::DefendingPlayers
            | Expr::DefendingPlayerOf { .. }
            | Expr::EnchantedPlayer
            | Expr::OwnerOf { .. }
            | Expr::ControllerOf { .. }
            | Expr::CostOpponent { .. }
            | Expr::CommandersOf { .. }
            | Expr::StartingLife { .. }
            | Expr::Life { .. }
            | Expr::LifeCanBecome { .. }
            | Expr::LifeCanChange { .. }
            | Expr::YourTurn
            | Expr::During { .. }
            | Expr::PlayersAmongOr { .. } => self.eval_players(cv, ctx, env, e),
            Expr::This
            | Expr::It
            | Expr::Objects { .. }
            | Expr::Union { .. }
            | Expr::Count { .. }
            | Expr::Exists { .. }
            | Expr::Holds { .. }
            | Expr::Was { .. }
            | Expr::NewObject { .. }
            | Expr::Chosen
            | Expr::RememberedObjects { .. }
            | Expr::Linked
            | Expr::Enchanted
            | Expr::EncodedOn { .. }
            | Expr::PairedWith { .. }
            | Expr::Saddlers { .. }
            | Expr::UsedToCraft { .. }
            | Expr::TopOfLibrary { .. }
            | Expr::BottomOfLibrary { .. }
            | Expr::LibraryUntil { .. }
            | Expr::LibraryUntilTotal { .. }
            | Expr::StackAbilities { .. }
            | Expr::Emblems { .. }
            | Expr::CanSearch { .. }
            | Expr::AttackTarget { .. } => self.eval_objects(cv, ctx, env, e),
            Expr::Power { .. }
            | Expr::Toughness { .. }
            | Expr::ManaValue { .. }
            | Expr::ManaCostOf { .. }
            | Expr::Counters { .. }
            | Expr::CountersOfKind { .. }
            | Expr::CounterKinds { .. }
            | Expr::Devotion { .. }
            | Expr::CardTypesAmong { .. }
            | Expr::NamesAmong { .. }
            | Expr::ColorsAmong { .. }
            | Expr::PartySize { .. }
            | Expr::UnlockedDoors { .. } => self.eval_characteristics(cv, ctx, env, e),
            Expr::ThisTurn { .. }
            | Expr::ThisTurnTotal { .. }
            | Expr::LifeThisTurn { .. }
            | Expr::CastBefore { .. }
            | Expr::AttackedThisCombat { .. }
            | Expr::DealtDamageThisTurn { .. }
            | Expr::TimesResolvedThisTurn
            | Expr::CommanderCasts { .. }
            | Expr::ExcessDamage { .. }
            | Expr::ActionTimes { .. }
            | Expr::LastTurn { .. }
            | Expr::ThisGame { .. } => self.eval_history(cv, ctx, env, e),
            Expr::ManaSpent { .. }
            | Expr::ColorsSpent { .. }
            | Expr::PaidWith { .. }
            | Expr::TimesPaid { .. }
            | Expr::TimesKicked
            | Expr::Kicked
            | Expr::ManaPotential { .. } => self.eval_casting(cv, ctx, env, e),
            Expr::VotesFor { .. }
            | Expr::VotesCast { .. }
            | Expr::MostVoted { .. }
            | Expr::IsMonarch { .. }
            | Expr::HasCityBlessing { .. }
            | Expr::IsDayNight { .. }
            | Expr::DesignationValue { .. } => self.eval_votes(cv, ctx, env, e),
        }
    }

    /// 122.1: counters of a kind on an object.
    /// 701.3b, 301.5c, 303.4: whether `what` can be attached to `to` (on the battlefield): an
    /// Equipment only to a creature; an Aura only to what its enchant ability allows; neither to
    /// a permanent with protection from it (702.16c).
    pub(crate) fn attachment_legal(&self, what: ObjectId, to: ObjectId) -> bool {
        let on_field = |o: ObjectId| self.state.object(o).is_some_and(|x| x.zone == Zone::Battlefield);
        if what == to || !on_field(to) {
            return false;
        }
        let (Some(w), Some(t)) = (self.chars(what), self.chars(to)) else { return false };
        if w.subtypes.iter().any(|s| s == "equipment") && !t.is(tcg_ir::CardType::Creature) {
            return false;
        }
        // 301.5c, 303.4d: what is also a creature can't be attached (an Equipment with reconfigure can).
        if w.is(tcg_ir::CardType::Creature) && !w.has("reconfigure") {
            return false;
        }
        if let Some(pred) = self.db.def(self.copied_card(what)).abilities.iter().find_map(|a| match a {
            tcg_ir::Ability::Enchant(p) => Some(p),
            _ => None,
        }) {
            let ctx = Ctx { this: what, you: w.controller, it: None };
            if !self.matches(ctx, &[], to, pred) {
                return false;
            }
        }
        !self
            .legal_mods_env(crate::chars::Subject::Object(to))
            .iter()
            .any(|(m, ctx, env)| matches!(m, tcg_ir::Mod::Protection(p) if self.matches(*ctx, env, what, p)))
    }

    /// The counters of `kind` on an object; `any` counts every kind (122.1).
    pub(crate) fn counters_on(&self, id: ObjectId, kind: &str) -> u32 {
        match self.state.object(id) {
            Some(o) => count_kind(&o.counters, kind),
            // 608.2h: a departed object's counters as it last existed, for a resolving spell or
            // ability. A continuous effect computed now reads the object as it is: gone, with no
            // counters (Gutter Grime's Oozes become 0/0 when it leaves, ruling 2011-09-22).
            None if self.projecting.get() => 0,
            None => self.state.lki(id).map_or(0, |l| count_kind(&l.counters, kind)),
        }
    }

    pub(crate) fn player_counters(&self, p: PlayerId, kind: &str) -> u32 {
        count_kind(&self.state.player(p).counters, kind)
    }

    /// Whether ability `i` of `src`'s card is a triggered ability on its own entering the
    /// battlefield (107.3m).
    fn enters_trigger(&self, src: ObjectId, i: u16) -> bool {
        // (608.2h: it may have left before its trigger resolves.)
        let card = self.state.object(src).map(|o| o.card).or_else(|| self.state.lki(src).map(|l| l.card));
        let Some(card) = card else { return false };
        matches!(self.db.def(card).abilities.get(i as usize).map(|a| a.unhidden()),
            Some(tcg_ir::Ability::Triggered { pattern, .. })
                if pattern.kind == tcg_ir::EventKind::Move && pattern.to == Some(tcg_ir::ZoneName::Battlefield))
    }

    /// 107.3m: the X chosen for the spell that became this permanent, if it was one.
    pub(crate) fn cast_x(&self, permanent: ObjectId) -> Option<u32> {
        let spell = self.state.log().iter().rev().find_map(|e| match e.env.event {
            crate::events::Event::Move { object, new: Some(n), from: Zone::Stack, .. } if n == permanent => {
                Some(object)
            }
            _ => None,
        })?;
        self.state.stack_data(spell).map(|d| d.x).or_else(|| self.state.lki(spell)?.spell.as_ref().map(|s| s.1.x))
    }

    /// 120.10: where in the log the damage dealt "this way" starts: where the resolving spell or
    /// ability began to. 0 (all of it) for a triggered ability on damage, which reads the damage it
    /// triggered on, and outside a resolution (a trigger's condition).
    fn dealt_this_way_from(&self) -> usize {
        let resolving = self.frames.iter().rev().find_map(|f| match f {
            crate::frames::Frame::Resolve { object, began, .. } => Some((*object, *began)),
            _ => None,
        });
        let Some((object, began)) = resolving else { return 0 };
        let on_damage = self.state.stack_data(object).is_some_and(|d| {
            d.program.is_none()
                && d.ability.is_some_and(|(_, i)| {
                    self.state.object(object).is_some_and(|o| {
                        matches!(self.db.def(o.card).abilities.get(usize::from(i)).map(|a| a.unhidden()),
                            Some(tcg_ir::Ability::Triggered { pattern, .. }) if pattern.kind == tcg_ir::EventKind::Damage)
                    })
                })
        });
        if on_damage { 0 } else { began }
    }

    /// 608.2: how many times the ability of `this` now resolving has resolved this turn, this
    /// resolution included: the resolutions recorded this turn (`ability_resolved`) of an ability
    /// put on the stack from the same source, card and ability. 0 outside its resolution.
    fn times_resolved_this_turn(&self, this: ObjectId) -> usize {
        let resolving = self.frames.iter().rev().find_map(|f| match f {
            crate::frames::Frame::Resolve { object, .. }
                if self.state.stack_data(*object).is_some_and(|d| d.ability.is_some_and(|(s, _)| s == this)) =>
            {
                Some(*object)
            }
            _ => None,
        });
        let Some(now) = resolving else { return 0 };
        let log = self.state.log();
        // The ability a stack object was, from the latest event that put it on the stack before `at`.
        let ability_of = |o: ObjectId, at: usize| {
            log[..at].iter().rev().filter(|e| !e.undone).find_map(|e| match &e.env.event {
                Event::AbilityOnStack { source, card, ability, object: Some(x), .. } if *x == o => {
                    Some((*source, *card, *ability))
                }
                _ => None,
            })
        };
        let Some(me) = ability_of(now, log.len()) else { return 0 };
        let start = log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
        (start..log.len())
            .filter(|&i| {
                let e = &log[i];
                !e.undone
                    && matches!(&e.env.event, Event::KeywordAction { action, object: Some(o), .. }
                        if action == crate::cast::ABILITY_RESOLVED && ability_of(*o, i) == Some(me))
            })
            .count()
    }

    /// A spell or ability's decisions on the stack, or, once it left, as it last existed there (608.2h).
    pub(super) fn stack_data_or_lki(&self, id: ObjectId) -> Option<&crate::state::StackData> {
        self.state.stack_data(id).or_else(|| {
            self.state.object(id).is_none().then(|| self.state.lki(id)?.spell.as_ref().map(|s| &s.1)).flatten()
        })
    }

    pub(crate) fn power_or_lki(&self, cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>, id: ObjectId) -> i32 {
        cv(id).and_then(|c| c.power).or_else(|| self.state.lki(id).and_then(|l| l.power)).unwrap_or(0)
    }

    pub(super) fn controller_or_lki(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        id: ObjectId,
    ) -> PlayerId {
        match cv(id) {
            Some(c) => c.controller,
            None => self.state.lki(id).map_or(self.state.active(), |l| l.controller),
        }
    }
}

impl Game {
    /// 800.4i: while turn history is asked ("if an opponent lost life this turn"), `players` and
    /// `opponents` include those who have left the game: what they did is found.
    pub(crate) fn with_departed(&self) -> Departed<'_> {
        self.history_read.set(true);
        Departed(&self.departed, self.departed.replace(true))
    }

    /// The players an expression ranges over, in turn order: also those who have left, while turn
    /// history is asked (800.4i: see `with_departed`), and those who lost in the event, while a
    /// "loses the game" pattern looks back (603.10f).
    fn players_now(&self) -> Vec<PlayerId> {
        let from = self.state.active();
        let (departed, losers) = (self.departed.get(), self.losers_are_players.get());
        if !departed && !losers {
            return self.state.turn_order_from(from);
        }
        let n = self.state.players();
        (0..n)
            .map(|i| PlayerId((from.0 + i) % n))
            .filter(|p| departed || self.state.player(*p).lost.is_none() || !self.state.player(*p).left)
            .collect()
    }
}

/// Resets `Game::departed` when dropped.
pub(crate) struct Departed<'a>(&'a core::cell::Cell<bool>, bool);

impl Drop for Departed<'_> {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

/// 201.2a, 709.4a: an object's names: a split card's (or a Room's) "A // B" is two; no name is
/// none.
pub(crate) fn names_of(name: &str) -> impl Iterator<Item = &str> {
    name.split(" // ").filter(|n| !n.is_empty())
}
