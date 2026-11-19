//! Casting (601), activating (602), mana abilities (605), paying costs (601.2g–h, 118),
//! resolving (608), and what `legal()` offers at priority (117.1a, v0.5 §5.8.3).

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use tcg_ir::{Ability, CardType, Cost, CostPart, ManaCost, ManaSpec, Mod, Program, Stmt, Verb};

use crate::chars::Subject;

use crate::event::{Cause, Event, Position};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::{Ctx, ProgFrame, ProgKey, program_of, target_candidates};
use crate::protocol::{DecisionKind, ManaAbility, Reason, Response, TargetChoice};
use crate::replace::propose;
use crate::state::Zone;
use crate::value::Value;

/// Why a card can't be played now (a host explains greyed-out cards with it). Each names the
/// rule that stops it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unplayable {
    /// The card language can't express it yet.
    Unsupported,
    /// 305.1: a land is played, not cast.
    Land,
    /// 307.1, 117.1a: sorcery timing: the player's own main phase…
    SorceryTiming,
    /// 307.1: …with an empty stack.
    StackNotEmpty,
    /// 101.2: a "can't cast" rule applies (split second, …).
    CantCast,
    /// 601.2c, 115.1: a target it needs has no legal candidate.
    NoTargets,
    /// 601.2g–h, 118.3: its cost can't be paid.
    CantPay,
    /// 305.2: the land plays for this turn are used.
    LandPlayed,
    /// 305.1: only on the player's own turn…
    NotYourTurn,
    /// 305.1: …in a main phase…
    NotMainPhase,
    /// 305.1: …with an empty stack.
    LandStackNotEmpty,
}

impl Unplayable {
    /// The rule that stops it.
    pub fn rule(self) -> &'static str {
        match self {
            Unplayable::Unsupported => "",
            Unplayable::Land | Unplayable::NotYourTurn | Unplayable::NotMainPhase | Unplayable::LandStackNotEmpty => {
                "305.1"
            }
            Unplayable::SorceryTiming | Unplayable::StackNotEmpty => "307.1",
            Unplayable::CantCast => "101.2",
            Unplayable::NoTargets => "601.2c",
            Unplayable::CantPay => "601.2h",
            Unplayable::LandPlayed => "305.2",
        }
    }
}

/// 700.2, 601.2c: whether a target slot of a mode applies, given the chosen mode (or, for "one or
/// more" modes, 700.2d, the bitmask of the chosen ones).
pub(crate) fn mode_applies(slot: Option<u32>, chosen: Option<u32>, any: bool) -> bool {
    match (slot, chosen) {
        (None, _) => true,
        (Some(m), Some(c)) if any => m >= 1 && c & (1 << (m - 1)) != 0,
        (m, c) => m == c,
    }
}

/// Three-valued affordability (v0.5 §5.8.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Afford {
    Payable,
    Unpayable,
    Unknown,
}

/// 601.2d: (slot, shares so far, targets left, amount left).
type Dividing = (u16, Vec<(TargetChoice, u32)>, Vec<TargetChoice>, u32);

/// 601 / 602: one spell being cast or ability being activated.
#[derive(Clone, Debug)]
pub(crate) struct CastFrame {
    player: PlayerId,
    /// The card being cast, or the source of the ability being activated.
    from: ObjectId,
    /// For an activated ability: its index on the source's card.
    ability: Option<u16>,
    key: ProgKey,
    pub(crate) object: Option<ObjectId>,
    stage: u8,
    slot: u16,
    /// A triggered ability being put on the stack (603.3): its pending index and the bindings
    /// its pattern made.
    trigger: Option<(u32, Vec<Value>)>,
    /// 601.2b, 118.9: the ways this card may be cast now (permission × cost); one is chosen as
    /// it's put on the stack when there are several.
    modes: Vec<CastMode>,
    /// The way it's being cast, once chosen.
    mode: Option<CastMode>,
    /// 601.2c: targets picked so far for the current multi-target slot.
    picked: Vec<TargetChoice>,
    /// 601.2d: a division being announced: (slot, shares so far, targets left, amount left).
    dividing: Option<Dividing>,
    /// 603.7: a delayed trigger's program (not a card's ability).
    rule: Option<alloc::sync::Arc<Program>>,
    /// Cast without paying its mana cost.
    free: bool,
    /// 700.2: the mode has been chosen.
    mode_bound: bool,
    /// An activated ability instance's arguments, bound once it's on the stack.
    args: Vec<Value>,
}

/// 601.2b, 601.3, 118.9: one way to cast a card: an alternative cost (None: its mana cost),
/// whether the spell is then exiled instead of going anywhere else (702.34a), and whether the
/// permission requires that cost.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct CastMode {
    pub alt: Option<Cost>,
    pub exile: bool,
    pub coupled: bool,
}

impl CastFrame {
    /// 603.3d: a triggered ability's targets can't be declined.
    pub fn is_trigger(&self) -> bool {
        self.trigger.is_some()
    }

    /// For hosts: the card (and activated ability) this is about, and the ways it may be cast.
    pub(crate) fn context(&self) -> crate::game::DecisionContext<'_> {
        crate::game::DecisionContext::Cast {
            card: self.key.card,
            ability: self.ability,
            ways: self.modes.iter().map(|m| (m.alt.as_ref(), m.exile)).collect(),
        }
    }
}

/// 601.2g–h, 118: paying a cost. Mana abilities first (601.2g), then every component in any
/// order (601.2h); partial payments aren't allowed, so an incomplete payment fails.
#[derive(Clone, Debug)]
pub(crate) struct PayFrame {
    player: PlayerId,
    /// The spell or ability on the stack whose header binds the cost's results.
    object: Option<ObjectId>,
    ctx: Ctx,
    generic: u32,
    colored: [u32; 5],
    parts: Vec<(u32, CostPart)>,
    /// Still in 601.2g (mana abilities may be activated).
    abilities_phase: bool,
    cancellable: bool,
    /// A payment during resolution: its scope is opened by the caller and settled here.
    own_scope: bool,
    /// Objects chosen so far for the component being paid.
    choosing: Option<(u32, Vec<ObjectId>)>,
    /// 106.6: the spell being cast or the source of the ability being activated, which
    /// restricted mana is tested against (None: a payment during resolution).
    subject: Option<ObjectId>,
    /// The bindings the cost reads (the spell's or ability's, its arguments included).
    env: Vec<Value>,
    /// 400.7j: cards a cost just moved to a public zone (discarded, exiled): rebound to the
    /// objects they became, which the effects can find. (A sacrifice keeps the permanent as it
    /// was: its last known information, 608.2h.)
    rebind: Option<(u16, Vec<ObjectId>, bool)>,
}

impl PayFrame {
    /// Mana still owed: generic, and W U B R G.
    pub fn owed(&self) -> (u32, [u32; 5]) {
        (self.generic, self.colored)
    }

    /// The cost's non-mana components still to pay, by index (`Response::PayPart`).
    pub fn parts(&self) -> &[(u32, CostPart)] {
        &self.parts
    }

    /// What the cost is for: the spell being cast or the source of the ability being activated
    /// (a mana ability's cost has no stack object), else the object paying during resolution.
    pub fn source(&self) -> Option<ObjectId> {
        self.subject.or(self.object)
    }

    pub fn new(
        player: PlayerId,
        object: Option<ObjectId>,
        ctx: Ctx,
        cost: &Cost,
        cancellable: bool,
        own_scope: bool,
    ) -> PayFrame {
        let m = cost.mana.unwrap_or_default();
        // 107.4f: each Phyrexian symbol is a part of its own (its color's mana, or 2 life).
        let phyrexian =
            (0..5u8).flat_map(|c| core::iter::repeat_n(CostPart::Phyrexian(c), m.phyrexian[c as usize] as usize));
        PayFrame {
            player,
            object,
            ctx,
            generic: m.generic,
            colored: m.colored,
            parts: cost.parts.iter().cloned().chain(phyrexian).enumerate().map(|(i, p)| (i as u32, p)).collect(),
            abilities_phase: m.mana_value() > 0,
            cancellable,
            own_scope,
            choosing: None,
            subject: None,
            env: Vec::new(),
            rebind: None,
        }
    }
}

impl Game {
    // ---------------------------------------------------------------------------------------
    // What a player may do with priority (117.1a)

    /// The card's spell program and its index, if it has one.
    fn spell_program(&self, id: ObjectId) -> Option<(u16, &Program)> {
        let card = self.state.object(id)?.card;
        self.db.def(card).abilities.iter().enumerate().find_map(|(i, a)| match a {
            Ability::Spell(p) => Some((i as u16, p)),
            _ => None,
        })
    }

    /// Whether some rule or ability changes how much mana is produced (v0.5 §5.8.3: Unknown).
    fn mana_can_grow(&self) -> bool {
        let replaced = self.with_projection(|p| {
            p.events.iter().any(|r| matches!(&r.rule, tcg_ir::Rule::Replace { pattern, .. } if pattern.kind == tcg_ir::EventKind::AddMana))
        });
        replaced
            || self.state.battlefield().iter().any(|&id| {
                self.card_abilities(id).iter().any(|&(card, i)| {
                    matches!(&self.db.def(card).abilities[i as usize], Ability::Triggered { pattern, .. }
                        if matches!(pattern.kind, tcg_ir::EventKind::Tap | tcg_ir::EventKind::AddMana))
                })
            })
    }

    /// 601.3, 117.1a, 307.1: cards `p` may begin to cast now.
    pub(crate) fn castable(&self, p: PlayerId) -> Vec<ObjectId> {
        let st = &self.state;
        // 601.3: and cards a permission lets them cast from another zone (flashback, "you may
        // cast this card from your graveyard"); cards a rule lets them cast from the top of
        // their library (Garruk's Horde).
        let from_graveyard = st
            .player(p)
            .graveyard
            .iter()
            .chain(st.exile())
            .copied()
            .filter(|&o| st.object(o).is_some_and(|x| x.owner == p) && !self.permissions(p, o).is_empty());
        let top: Vec<ObjectId> = st
            .player(p)
            .library
            .last()
            .copied()
            .filter(|&o| {
                self.legal_mods(Subject::Player(p))
                    .iter()
                    .any(|(m, ctx)| matches!(m, Mod::PlayFromTop(pr) if self.matches(*ctx, &[], o, pr)))
            })
            .into_iter()
            .collect();
        let from_graveyard = from_graveyard.chain(top);
        st.player(p).hand.iter().copied().chain(from_graveyard).filter(|&o| self.cast_check(p, o).is_ok()).collect()
    }

    /// Why `p` can't begin to cast `o` now (the first rule that stops it), or `Ok` if they can:
    /// the checks `castable` makes, in its order. The zone permission (601.3) is the caller's.
    pub(crate) fn cast_check(&self, p: PlayerId, o: ObjectId) -> Result<(), Unplayable> {
        let st = &self.state;
        let Some(c) = self.chars(o) else { return Err(Unplayable::Unsupported) };
        if c.is(CardType::Land) {
            return Err(Unplayable::Land);
        }
        if self.db.support(st.object(o).expect("card").card).is_some_and(|s| s.is_err()) {
            return Err(Unplayable::Unsupported);
        }
        // 702.8a: flash lets a spell be cast any time an instant could be; 601.3b: so does an
        // effect letting the player cast it as though it had flash.
        let flash_for = self
            .legal_mods(Subject::Player(p))
            .iter()
            .any(|(m, ctx)| matches!(m, Mod::FlashFor(pred) if self.matches(*ctx, &[], o, pred)));
        if !(c.is(CardType::Instant) || c.has("flash") || flash_for) {
            if p != st.active() || !st.step().is_some_and(crate::state::Step::is_main) {
                return Err(Unplayable::SorceryTiming);
            }
            if !st.stack().is_empty() {
                return Err(Unplayable::StackNotEmpty);
            }
        }
        // 101.2: "can't cast" rules on the player (split second).
        if self
            .legal_mods(Subject::Player(p))
            .iter()
            .any(|(m, ctx)| matches!(m, Mod::CantCast(pred) if self.matches(*ctx, &[], o, pred)))
        {
            return Err(Unplayable::CantCast);
        }
        let ctx = Ctx { this: o, you: p, it: None };
        let (header_ok, extra) = match self.spell_program(o) {
            Some((_, prog)) => {
                (self.targets_possible(ctx, &[], &prog.header.targets), prog.header.additional_cost.clone())
            }
            // A permanent spell: an Aura targets what it will enchant (303.4a).
            None => {
                let card = self.state.object(o).expect("card").card;
                (self.targets_possible(ctx, &[], &self.aura_targets(card)), self.card_additional_cost(card))
            }
        };
        if !header_ok {
            return Err(Unplayable::NoTargets);
        }
        if self.payable_modes(p, o, extra.as_ref()).is_empty() {
            return Err(Unplayable::CantPay);
        }
        Ok(())
    }

    /// 601.2c, 115.1: whether each target slot that needs a target has a candidate. A slot
    /// that may take none ("up to three") needs nothing; one whose candidates depend on an
    /// earlier choice (cards in the targeted player's graveyard) is checked when it's chosen.
    fn targets_possible(&self, ctx: Ctx, env: &[Value], slots: &[tcg_ir::Target]) -> bool {
        slots.iter().all(|t| {
            t.min == 0
                || t.mode.is_some()
                || alloc::format!("{:?}", t.from).contains("Var(")
                || !target_candidates(self, ctx, env, &t.from).is_empty()
        })
    }

    /// 601.3: the permissions to cast `o` from the zone it's in, for `p` (its owner): each
    /// with the alternative cost it requires, if any, and its exile rider.
    fn permissions(&self, p: PlayerId, o: ObjectId) -> Vec<CastMode> {
        let Some(zone) = self.state.object(o).map(|x| x.zone) else { return Vec::new() };
        self.legal_mods_env(Subject::Object(o))
            .into_iter()
            .filter_map(|(m, ctx, env)| match m {
                Mod::MayCast { from, cost, exile } if crate::interp::zone_of(from) == zone && ctx.you == p => {
                    Some(CastMode { alt: cost.map(|c| self.fix_cost(ctx, &env, c)), exile, coupled: true })
                }
                _ => None,
            })
            .collect()
    }

    /// The ways `p` may cast `o` now (601.2b, 601.3, 118.9): the normal permission (from the
    /// hand, or the top of the library under a rule) and permissions from effects, each with
    /// the mana cost or an alternative cost.
    pub(crate) fn cast_modes(&self, p: PlayerId, o: ObjectId) -> Vec<CastMode> {
        let Some(obj) = self.state.object(o) else { return Vec::new() };
        let alts: Vec<Cost> = self
            .legal_mods_env(Subject::Player(p))
            .into_iter()
            .filter_map(|(m, ctx, env)| match m {
                Mod::AltCost { spells, cost } if self.matches(ctx, &env, o, &spells) => {
                    Some(self.fix_cost(ctx, &env, cost))
                }
                _ => None,
            })
            .collect();
        let normal =
            |exile: bool| {
                core::iter::once(CastMode { alt: None, exile, coupled: false })
                    .chain(alts.iter().map(move |c| CastMode { alt: Some(c.clone()), exile, coupled: false }))
            };
        let mut out: Vec<CastMode> = Vec::new();
        let top = obj.zone == Zone::Library && self.state.player(p).library.last() == Some(&o);
        if obj.zone == Zone::Hand || top {
            out.extend(normal(false));
        }
        for perm in self.permissions(p, o) {
            match perm.alt {
                Some(_) => out.push(perm),
                None => out.extend(normal(perm.exile)),
            }
        }
        out
    }

    /// The cast modes `p` can pay for (with the spell's additional cost).
    fn payable_modes(&self, p: PlayerId, o: ObjectId, extra: Option<&Cost>) -> Vec<CastMode> {
        let ctx = Ctx { this: o, you: p, it: None };
        self.cast_modes(p, o)
            .into_iter()
            .filter(|mode| {
                let mut cost = extra.cloned().unwrap_or_default();
                let mut m = match &mode.alt {
                    // 601.2f: the alternative cost plus increases.
                    Some(alt) => {
                        let mut m = alt.mana.unwrap_or_default();
                        m.generic = m.generic.saturating_add_signed(self.cost_change(o));
                        cost.parts.extend(alt.parts.iter().cloned());
                        m
                    }
                    None => self.prospective_mana_cost(o, p),
                };
                m.x = 0;
                cost.mana = Some(m);
                self.afford(p, ctx, &cost, None) != Afford::Unpayable
            })
            .collect()
    }

    /// A cost with its mana-valued parts fixed (a keyword's cost parameter, 601.2f).
    fn fix_cost(&self, ctx: Ctx, env: &[Value], mut c: Cost) -> Cost {
        let mut m = c.mana.unwrap_or_default();
        let mut any = c.mana.is_some();
        c.parts.retain(|part| match part {
            CostPart::Mana(e) => {
                if let Value::Mana(v) = self.eval(ctx, env, e) {
                    m.generic += v.generic;
                    m.x += v.x;
                    for k in 0..5 {
                        m.colored[k] += v.colored[k];
                        m.phyrexian[k] += v.phyrexian[k];
                    }
                    any = true;
                } else {
                    // No mana cost: this way of casting isn't available (an impossible cost).
                    m.generic = u32::MAX / 4;
                    any = true;
                }
                false
            }
            _ => true,
        });
        if any {
            c.mana = Some(m);
        }
        c
    }

    /// 601.2f: mana cost plus cost increases.
    /// 601.2f for a card not yet cast: its total mana cost as the spell it would become. Rules
    /// for "spells" see it (the casting probe), and its own cost changes that function on the
    /// stack (Stoic Rebuttal) count when their condition holds.
    pub(crate) fn prospective_mana_cost(&self, card: ObjectId, p: PlayerId) -> ManaCost {
        self.casting_probe.set(Some(card));
        let mut m = self.total_mana_cost(card);
        self.casting_probe.set(None);
        let Some(def) = self.state.object(card).map(|o| self.db.def(o.card)) else { return m };
        let ctx = Ctx { this: card, you: p, it: None };
        let own: i32 = def
            .abilities
            .iter()
            .filter_map(|a| match a {
                Ability::Static { opts, rules } if opts.zone == Some(tcg_ir::ZoneName::Stack) => Some((opts, rules)),
                _ => None,
            })
            .filter(|(opts, _)| opts.cond.as_ref().is_none_or(|c| self.eval(ctx, &[], c).truthy()))
            .flat_map(|(_, rules)| rules.iter())
            .map(|r| match r {
                tcg_ir::Rule::CostChange { spells, generic } if self.matches(ctx, &[], card, spells) => {
                    self.eval(ctx, &[], generic).int() as i32
                }
                _ => 0,
            })
            .sum();
        m.generic = m.generic.saturating_add_signed(own);
        m
    }

    pub(crate) fn total_mana_cost(&self, card: ObjectId) -> ManaCost {
        let m = self.chars(card).and_then(|c| c.mana_cost).unwrap_or_default();
        self.total_from(card, m)
    }

    /// 601.2f: the total mana cost from a base (the mana cost or an alternative cost).
    fn total_from(&self, card: ObjectId, mut m: ManaCost) -> ManaCost {
        // 601.2f: increases, then reductions; the generic part can't go below {0}.
        m.generic = m.generic.saturating_add_signed(self.cost_change(card));
        // 107.3: each X is the announced value ("spend only black mana on X": colored pips).
        let x = m.x * self.state.stack_data(card).map_or(0, |d| d.x);
        match self.spell_program(card).and_then(|(_, p)| p.header.x_color) {
            Some(c) => m.colored[c as usize] += x,
            None => m.generic += x,
        }
        m.x = 0;
        m
    }

    /// Whether activating non-mana (or, with `mana`, mana) abilities of `o` is forbidden for `p`.
    fn activation_forbidden(&self, p: PlayerId, o: ObjectId, mana: bool) -> bool {
        self.legal_mods(Subject::Player(p))
            .into_iter()
            .chain(self.legal_mods(Subject::Object(o)))
            .any(|(m, _)| matches!(m, Mod::CantActivate { non_mana } if !(mana && non_mana)))
    }

    /// 602.2: non-mana activated abilities `p` may activate now, from the battlefield and from
    /// zones abilities say they function in (113.6).
    pub(crate) fn activatable(&self, p: PlayerId) -> Vec<(ObjectId, crate::db::CardId, u16, u16)> {
        let st = &self.state;
        let mut out = Vec::new();
        let mut objects: Vec<(ObjectId, Zone)> = st.battlefield().iter().map(|&o| (o, Zone::Battlefield)).collect();
        objects.extend(st.player(p).graveyard.iter().map(|&o| (o, Zone::Graveyard)));
        for (o, zone) in objects {
            let Some(c) = self.chars(o) else { continue };
            if zone == Zone::Battlefield && c.controller != p {
                continue;
            }
            for (card, i, nth, args) in self.ability_instances(o) {
                let Ability::Activated { cost, opts, program } = self.db.def(card).abilities[i as usize].unhidden()
                else {
                    continue;
                };
                // The instance's arguments are its program's first bindings.
                let mut env = args.clone();
                env.resize(program.binds.len().max(env.len()), Value::None);
                // 606.3: one loyalty ability per permanent per turn; "only once each turn".
                if (opts.loyalty && self.state.loyalty_used(o))
                    || (opts.once_each_turn && self.state.activated_this_turn(o, i))
                {
                    continue;
                }
                let functions_in = opts.zone.map_or(Zone::Battlefield, crate::interp::zone_of);
                // 605.1a: a loyalty ability is never a mana ability, even when it adds mana.
                if (is_mana_ability(program) && !opts.loyalty)
                    || functions_in != zone
                    || self.activation_forbidden(p, o, false)
                {
                    continue;
                }
                if opts.your_turn && p != st.active() {
                    continue;
                }
                // 602.5b
                if let Some(cond) = &opts.cond
                    && !self.eval(crate::interp::Ctx { this: o, you: p, it: None }, &env, cond).truthy()
                {
                    continue;
                }
                if opts.sorcery
                    && !(p == st.active()
                        && st.step().is_some_and(crate::state::Step::is_main)
                        && st.stack().is_empty())
                {
                    continue;
                }
                let ctx = Ctx { this: o, you: p, it: None };
                // With X in the cost the targets may depend on X, unknown before it's announced
                // (602.2b): their existence is checked when they're chosen.
                let x_cost = cost.mana.as_ref().is_some_and(|m| m.x > 0);
                if !x_cost && !self.targets_possible(ctx, &env, &program.header.targets) {
                    continue;
                }
                if self.afford_env(p, ctx, &env, cost, Some(o)) != Afford::Unpayable {
                    out.push((o, card, i, nth));
                }
            }
        }
        out
    }

    /// An upper bound on the mana `p` could have now: the pool plus one activation of each mana
    /// ability they can activate, counting what its `add-mana` statements add (106.4, 605).
    pub(crate) fn mana_potential(&self, p: PlayerId) -> u32 {
        fn added(g: &Game, ctx: crate::interp::Ctx, stmts: &[Stmt]) -> u32 {
            stmts
                .iter()
                .map(|s| match s {
                    Stmt::Verb(Verb::AddMana { mana, times, .. }) => {
                        let each = match mana {
                            tcg_ir::ManaSpec::Exactly(m) => m.generic + m.colored.iter().sum::<u32>(),
                            _ => 1,
                        };
                        let n = times.as_ref().map_or(1, |t| g.eval(ctx, &[], t).int().max(0) as u32);
                        each * n
                    }
                    Stmt::As { stmt, .. } => added(g, ctx, core::slice::from_ref(stmt)),
                    Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => added(g, ctx, body),
                    Stmt::If { then, otherwise, .. } => added(g, ctx, then).max(added(g, ctx, otherwise)),
                    _ => 0,
                })
                .sum()
        }
        let pool: u32 = self.state.player(p).pool.iter().sum();
        let abilities: u32 = self
            .mana_abilities(p)
            .into_iter()
            .map(|(o, a)| match a {
                ManaAbility::Intrinsic(_) => 1,
                ManaAbility::Printed { card, ability } => {
                    match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
                        Some(Ability::Activated { program, .. }) => {
                            added(self, crate::interp::Ctx { this: o, you: p, it: None }, &program.body)
                        }
                        _ => 1,
                    }
                }
            })
            .sum();
        pool + abilities
    }

    /// 605: mana abilities `p` can activate now (sources untapped; creatures not summoning sick,
    /// 302.6).
    pub(crate) fn mana_abilities(&self, p: PlayerId) -> Vec<(ObjectId, ManaAbility)> {
        let st = &self.state;
        let mut out = Vec::new();
        for &o in st.battlefield() {
            let Some(c) = self.chars(o) else { continue };
            let obj = st.object(o).expect("permanent");
            if c.controller != p {
                continue;
            }
            // 302.6, 702.10b: a {T} cost needs an untapped permanent that isn't summoning sick.
            let sick = c.is(CardType::Creature)
                && obj.control_turn >= st.turn_number()
                && obj.control_turn != 0
                && !c.has("haste");
            let can_tap = !obj.tapped && !sick;
            if c.is(CardType::Land) && can_tap {
                for (i, t) in ["plains", "island", "swamp", "mountain", "forest"].iter().enumerate() {
                    if c.subtypes.iter().any(|s| s == t) {
                        out.push((o, ManaAbility::Intrinsic(i as u8)));
                    }
                }
            }
            if self.activation_forbidden(p, o, true) {
                continue;
            }
            for (card, i) in self.card_abilities(o) {
                if let Ability::Activated { cost, program, opts } = &self.db.def(card).abilities[i as usize]
                    && is_mana_ability(program)
                    && !opts.loyalty
                    && (can_tap || !cost.parts.contains(&CostPart::Tap))
                    // 605.3a: its other costs must be payable (no mana: no recursion).
                    && (cost.mana.is_some()
                        || cost.parts.iter().all(|x| matches!(x, CostPart::Tap))
                        || self.afford(p, crate::interp::Ctx { this: o, you: p, it: None }, &Cost { mana: None, parts: cost.parts.iter().filter(|x| !matches!(x, CostPart::Tap)).cloned().collect() }, Some(o)) != Afford::Unpayable)
                    // 602.5b (Mox Opal)
                    && opts.cond.as_ref().is_none_or(|c| {
                        self.eval(crate::interp::Ctx { this: o, you: p, it: None }, &[], c).truthy()
                    })
                {
                    out.push((o, ManaAbility::Printed { card, ability: i }));
                }
            }
        }
        out
    }

    /// A mana ability's cost (an intrinsic one is {T}, 305.6).
    fn mana_ability_cost(&self, a: ManaAbility) -> Cost {
        match a {
            ManaAbility::Intrinsic(_) => Cost { mana: None, parts: alloc::vec![CostPart::Tap] },
            ManaAbility::Printed { card, ability } => {
                match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
                    Some(Ability::Activated { cost, .. }) => cost.clone(),
                    _ => Cost::default(),
                }
            }
        }
    }

    /// 106.6: the spending restriction of a mana ability's mana, if any.
    fn restricted_producer(&self, source: ObjectId, a: ManaAbility) -> Option<tcg_ir::Pred> {
        let _ = source;
        let ManaAbility::Printed { card, ability } = a else { return None };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => program.body.iter().find_map(|s| match s {
                Stmt::Verb(Verb::AddMana { only: Some(p), .. }) => Some(p.clone()),
                _ => None,
            }),
            _ => None,
        }
    }

    /// The colors one activation of a mana ability can produce, and how many units.
    fn produces(&self, source: ObjectId, a: ManaAbility) -> (u8, u32) {
        match a {
            ManaAbility::Intrinsic(c) => (1 << c, 1),
            ManaAbility::Printed { card, ability: i } => {
                let Ability::Activated { program, .. } = self.db.def(card).abilities[i as usize].unhidden() else {
                    return (0, 0);
                };
                let mut mask = 0u8;
                let mut units = 0u32;
                for s in &program.body {
                    if let Stmt::Verb(Verb::AddMana { mana, times, .. }) = s {
                        // "Add {G} for each …": that many times.
                        let k = times.as_ref().map_or(1, |t| {
                            let you = self.chars(source).map_or(PlayerId(0), |c| c.controller);
                            self.eval(Ctx { this: source, you, it: None }, &[], t).int().max(0) as u32
                        });
                        match mana {
                            ManaSpec::OneOf(cs) => {
                                cs.iter().for_each(|&c| mask |= 1 << c);
                                units += k;
                            }
                            ManaSpec::Exactly(m) => {
                                for (c, n) in m.colored.iter().enumerate() {
                                    if *n > 0 {
                                        mask |= 1 << c;
                                        units += n * k;
                                    }
                                }
                                if m.generic > 0 {
                                    mask |= 1 << 5;
                                    units += m.generic * k;
                                }
                            }
                        }
                    }
                }
                (mask, units)
            }
        }
    }

    /// v0.5 §5.8.3: whether `p` can pay `cost`. Exact (Hall's condition over the five colors)
    /// while every mana source gives one unit of one of a set of colors; `Unknown` otherwise.
    pub(crate) fn afford(&self, p: PlayerId, ctx: Ctx, cost: &Cost, source: Option<ObjectId>) -> Afford {
        self.afford_env(p, ctx, &[], cost, source)
    }

    /// `afford`, with the bindings the cost reads (an ability instance's arguments).
    pub(crate) fn afford_env(
        &self,
        p: PlayerId,
        ctx: Ctx,
        env: &[Value],
        cost: &Cost,
        source: Option<ObjectId>,
    ) -> Afford {
        // Mana replacement effects and triggered mana abilities (Mana Reflection, Overgrowth)
        // can make more mana than the sources show: their total isn't known in advance.
        let mut unknown = self.mana_can_grow();
        // Non-mana components.
        let mut reserved: Vec<ObjectId> = Vec::new();
        let mut extra_mana = tcg_ir::ManaCost::default();
        for part in &cost.parts {
            match part {
                CostPart::Tap => {
                    // A source that left (e.g. sacrificed as another part of this cost) can't tap.
                    let ok = source.is_some_and(|s| {
                        let Some(o) = self.state.object(s) else { return false };
                        let creature = self.chars(s).is_some_and(|c| c.is(CardType::Creature));
                        !(o.tapped
                            || creature
                                && o.control_turn >= self.state.turn_number()
                                && o.control_turn != 0
                                && !self.chars(s).is_some_and(|c| c.has("haste")))
                    });
                    if !ok {
                        return Afford::Unpayable;
                    }
                    reserved.extend(source);
                }
                // 701.17b, 118.3: milling N as a cost needs N cards.
                CostPart::Mill(n) => {
                    if (self.state.player(p).library.len() as u32) < *n {
                        return Afford::Unpayable;
                    }
                }
                CostPart::PayLife(n) => {
                    // 119.4
                    if self.state.player(p).life < i64::from(*n) {
                        return Afford::Unpayable;
                    }
                }
                // 107.4f: 2 life, or else one mana of its color.
                CostPart::Phyrexian(c) => {
                    if self.state.player(p).life < 2 {
                        extra_mana.colored[*c as usize] += 1;
                    }
                }
                // 606.4, 118.3: counters to remove must be there.
                CostPart::Loyalty(n) if *n < 0 => {
                    if source.is_none_or(|s| self.counters_on(s, "loyalty") < n.unsigned_abs()) {
                        return Afford::Unpayable;
                    }
                }
                CostPart::Loyalty(_) => {}
                CostPart::RemoveCounters { kind, n } => {
                    if source.is_none_or(|s| self.counters_on(s, kind) < *n) {
                        return Afford::Unpayable;
                    }
                }
                CostPart::TapUntapped { from, count, .. } => {
                    let c: Vec<ObjectId> = self
                        .eval(ctx, env, from)
                        .objects()
                        .into_iter()
                        .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped && x.zone == Zone::Battlefield))
                        .collect();
                    if (c.len() as u32) < *count {
                        return Afford::Unpayable;
                    }
                }
                CostPart::GenericMana(_) => unknown = true,
                // X may be 0 (announced later, 601.2b).
                CostPart::ExileX { .. } => {}
                // A mana cost given by an expression: part of the mana to pay (none: unpayable).
                // (X in a mana cost paid this way is 0.)
                CostPart::Mana(e) => match self.eval(ctx, env, e) {
                    Value::Mana(c) => {
                        extra_mana.generic += c.generic;
                        for k in 0..5 {
                            extra_mana.colored[k] += c.colored[k];
                            extra_mana.phyrexian[k] += c.phyrexian[k];
                        }
                    }
                    // It depends on a choice made while paying ("pay its mana cost"): unknown.
                    _ => unknown = true,
                },
                CostPart::Sacrifice { from, count, .. }
                | CostPart::Discard { from, count, .. }
                | CostPart::ExileFrom { from, count, .. } => {
                    let c = self.eval(ctx, env, from).objects();
                    if (c.len() as u32) < *count {
                        return Afford::Unpayable;
                    }
                    reserved.extend(c);
                }
            }
        }
        let mut m = cost.mana.unwrap_or_default();
        m.generic += extra_mana.generic;
        for k in 0..5 {
            m.colored[k] += extra_mana.colored[k];
            m.phyrexian[k] += extra_mana.phyrexian[k];
        }
        // 107.4f, 119.4: Phyrexian symbols are paid with 2 life each while the life lasts, else
        // with mana of their color. Life for some but not all: which ones is a choice (Unknown).
        let phyrexian: u32 = m.phyrexian.iter().sum();
        if phyrexian > 0 {
            let life = self.state.player(p).life;
            if life < 2 {
                for k in 0..5 {
                    m.colored[k] += m.phyrexian[k];
                }
            } else if life < 2 * i64::from(phyrexian) {
                unknown = true;
            }
            m.phyrexian = [0; 5];
        }
        if m.mana_value() == 0 {
            return if unknown { Afford::Unknown } else { Afford::Payable };
        }
        // Supply: pool units, then sources (a source reserved by another component, e.g. a
        // creature that might be sacrificed, makes the answer Unknown).
        let pool = self.state.player(p).pool;
        let mut units: Vec<u8> = Vec::new();
        for (c, n) in pool.iter().enumerate() {
            units.extend(core::iter::repeat_n(1u8 << c, *n as usize));
        }
        // 106.6: restricted mana counts when it may pay for this (the spell, or the ability's
        // source: `ctx.this`).
        for (c, r) in &self.state.player(p).restricted {
            if self.matches(Ctx { this: r.this, you: r.you, it: None }, &[], ctx.this, &r.only) {
                units.push(1u8 << c);
            }
        }
        // A source's {T} abilities share one tap: they're one supply (the union of their
        // colors). An ability that also costs mana (a filter, "{1}, {T}: Add one mana of any
        // color") is an alternative use of the tap whose mana cost joins the demand.
        // Per source: (free colors, free units, filter: (colors, units, its mana cost)).
        type Filter = Option<(u8, u32, tcg_ir::ManaCost)>;
        let mut tapped: Vec<(ObjectId, u8, u32, Filter)> = Vec::new();
        let mut over = false;
        for (o, a) in self.mana_abilities(p) {
            let (mask, n) = self.produces(o, a);
            if let Some(only) = self.restricted_producer(o, a)
                && !self.matches(Ctx { this: o, you: p, it: None }, &[], ctx.this, &only)
            {
                continue;
            }
            if reserved.contains(&o) {
                unknown = true;
                continue;
            }
            // Several units of one color ({C}{C}) are exact; mixed or chosen colors aren't.
            if n != 1 && mask.count_ones() != 1 {
                unknown = true;
            }
            let cost = self.mana_ability_cost(a);
            if !cost.parts.contains(&CostPart::Tap) {
                if cost.mana.is_some() {
                    unknown = true;
                }
                units.extend(core::iter::repeat_n(mask, n as usize));
                continue;
            }
            let i = match tapped.iter().position(|t| t.0 == o) {
                Some(i) => i,
                None => {
                    tapped.push((o, 0, 0, None));
                    tapped.len() - 1
                }
            };
            let t = &mut tapped[i];
            match cost.mana {
                Some(c) => {
                    if t.3.is_some() {
                        unknown = true; // two filters on one source: not modelled
                    }
                    t.3 = Some((mask, n, c));
                }
                None => {
                    // One tap, either ability: the union of colors is exact when both make the
                    // same amount ({W} or {B}: Plains made a Swamp); with different amounts the
                    // union at the larger amount is an upper bound (it may say yes wrongly,
                    // never no).
                    if t.2 != 0 && t.2 != n {
                        over = true;
                    }
                    t.1 |= mask;
                    t.2 = t.2.max(n);
                }
            }
        }
        // Which filters are used: every combination (few sources have one).
        let filters: Vec<usize> = (0..tapped.len()).filter(|&i| tapped[i].3.is_some()).collect();
        if filters.len() > 6 {
            unknown = true;
        }
        let combos = if filters.len() > 6 { 1u32 } else { 1u32 << filters.len() };
        let mut any_ok = false;
        for combo in 0..combos {
            let mut units = units.clone();
            let mut m = m;
            for (i, t) in tapped.iter().enumerate() {
                let used = filters.iter().position(|&f| f == i).is_some_and(|k| combo & (1 << k) != 0);
                match (&t.3, used) {
                    (Some((mask, n, c)), true) => {
                        units.extend(core::iter::repeat_n(*mask, *n as usize));
                        m.generic += c.generic;
                        for k in 0..5 {
                            m.colored[k] += c.colored[k];
                            m.phyrexian[k] += c.phyrexian[k];
                        }
                    }
                    _ => units.extend(core::iter::repeat_n(t.1, t.2 as usize)),
                }
            }
            if Self::hall(&units, &m) {
                any_ok = true;
                break;
            }
        }
        match (any_ok, unknown, over) {
            (_, true, _) => Afford::Unknown,
            (true, false, true) => Afford::Unknown,
            (true, false, false) => Afford::Payable,
            // Even the upper bound can't pay.
            (false, false, _) => Afford::Unpayable,
        }
    }

    /// Whether these mana units (each a set of colors) can pay `m`: enough units, and Hall's
    /// condition over subsets of the five colors.
    fn hall(units: &[u8], m: &tcg_ir::ManaCost) -> bool {
        if (units.len() as u32) < m.mana_value() {
            return false;
        }
        (1u8..32).all(|subset| {
            let demand: u32 = (0..5).filter(|c| subset & (1 << c) != 0).map(|c| m.colored[c]).sum();
            demand <= units.iter().filter(|&&u| u & subset != 0).count() as u32
        })
    }

    // ---------------------------------------------------------------------------------------
    // Casting and activating (601.2a–i, 602.2)

    pub(crate) fn begin_cast(&self, player: PlayerId, card: ObjectId) -> Frame {
        let key = ProgKey {
            card: self.state.object(card).expect("card").card,
            ability: self.spell_program(card).map_or(u16::MAX, |(i, _)| i),
        };
        let extra = match self.spell_program(card) {
            Some((_, prog)) => prog.header.additional_cost.clone(),
            None => self.card_additional_cost(self.state.object(card).expect("card").card),
        };
        let modes = self.payable_modes(player, card, extra.as_ref());
        Frame::Cast(Box::new(CastFrame {
            player,
            from: card,
            ability: None,
            key,
            object: None,
            stage: 0,
            slot: 0,
            trigger: None,
            mode: (modes.len() == 1).then(|| modes[0].clone()),
            modes,
            picked: Vec::new(),
            dividing: None,
            rule: None,
            free: false,
            mode_bound: false,
            args: Vec::new(),
        }))
    }

    pub(crate) fn begin_activate(
        &self,
        player: PlayerId,
        source: ObjectId,
        card: crate::db::CardId,
        ability: u16,
        nth: u16,
    ) -> Frame {
        // A copy's abilities are the copied card's (707.2); a granted one, the granting card's.
        let key = ProgKey { card, ability };
        let args = self
            .ability_instances(source)
            .into_iter()
            .find(|x| x.0 == card && x.1 == ability && x.2 == nth)
            .map(|x| x.3)
            .unwrap_or_default();
        Frame::Cast(Box::new(CastFrame {
            player,
            from: source,
            ability: Some(ability),
            key,
            object: None,
            stage: 0,
            slot: 0,
            trigger: None,
            modes: Vec::new(),
            mode: None,
            picked: Vec::new(),
            dividing: None,
            rule: None,
            free: false,
            mode_bound: false,
            args,
        }))
    }

    /// 603.3: put a pending triggered ability on the stack (no cost; targets chosen now).
    pub(crate) fn begin_trigger(&self, t: crate::state::PendingTrigger, index: u32) -> Frame {
        Frame::Cast(Box::new(CastFrame {
            player: t.controller,
            from: t.source,
            ability: Some(t.ability),
            key: ProgKey { card: t.card, ability: t.ability },
            object: None,
            stage: 10,
            slot: 0,
            trigger: Some((index, t.env)),
            modes: Vec::new(),
            mode: None,
            picked: Vec::new(),
            dividing: None,
            rule: t.program,
            free: false,
            mode_bound: false,
            args: Vec::new(),
        }))
    }

    /// Cast a card without paying its mana cost, as part of a resolving effect.
    pub(crate) fn begin_cast_free(&self, player: PlayerId, card: ObjectId) -> Frame {
        let Frame::Cast(mut c) = self.begin_cast(player, card) else { unreachable!() };
        c.free = true;
        c.modes = Vec::new();
        c.mode = Some(CastMode { alt: None, exile: false, coupled: false });
        Frame::Cast(c)
    }

    /// The target slots of what a cast frame announces.
    fn frame_targets(&self, c: &CastFrame) -> Vec<tcg_ir::Target> {
        let all = match &c.rule {
            Some(p) => p.header.targets.clone(),
            None => self.targets_of(c.key),
        };
        // 700.2, 601.2c: a mode's targets only if that mode was chosen.
        let any = self.frame_header(c).is_some_and(|h| h.modes_any);
        let chosen = c.object.and_then(|o| {
            let bind = self.frame_header(c)?.mode?;
            self.state.stack_data(o).and_then(|d| d.env.get(bind.0 as usize).cloned()).map(|v| v.int() as u32)
        });
        all.into_iter().filter(|t| mode_applies(t.mode, chosen, any)).collect()
    }

    /// The program header of what a cast frame announces (none for a permanent spell).
    fn frame_header(&self, c: &CastFrame) -> Option<tcg_ir::Header> {
        match &c.rule {
            Some(p) => Some(p.header.clone()),
            None => self.header(c.key).map(|p| p.header.clone()),
        }
    }

    fn header(&self, key: ProgKey) -> Option<&Program> {
        (key.ability != u16::MAX).then(|| program_of(self, key))
    }

    /// 303.4a: an Aura spell targets what it will enchant ("Enchant [quality]").
    fn enchant_pred(&self, card: crate::db::CardId) -> Option<tcg_ir::Pred> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::Enchant(p) => Some(p.clone()),
            _ => None,
        })
    }

    /// 118.8: a permanent card's "As an additional cost to cast this spell".
    fn card_additional_cost(&self, card: crate::db::CardId) -> Option<Cost> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::AdditionalCost(c) => Some(c.clone()),
            _ => None,
        })
    }

    /// 702.5d: the players an "Enchant player" Aura can enchant.
    pub(crate) fn enchant_players(&self, card: crate::db::CardId) -> Option<tcg_ir::Expr> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::EnchantPlayer(e) => Some(e.clone()),
            _ => None,
        })
    }

    /// The target slots of what is being cast or activated.
    fn targets_of(&self, key: ProgKey) -> Vec<tcg_ir::Target> {
        match self.header(key) {
            Some(p) => p.header.targets.clone(),
            None => self.aura_targets(key.card),
        }
    }

    /// 303.4a, 702.5d: an Aura spell's target slot, from its "Enchant …" ability (none for other
    /// cards).
    fn aura_targets(&self, card: crate::db::CardId) -> Vec<tcg_ir::Target> {
        match () {
            _ if self.enchant_players(card).is_some() => alloc::vec![tcg_ir::Target {
                bind: tcg_ir::Bind(0),
                from: self.enchant_players(card).expect("enchant player"),
                min: 1,
                max: 1,
                divide: None,
                evenly: false,
                shares: None,
                other_than: Vec::new(),
                mode: None,
            }],
            _ => self
                .enchant_pred(card)
                .map(|pred| {
                    alloc::vec![tcg_ir::Target {
                        bind: tcg_ir::Bind(0),
                        from: tcg_ir::Expr::Objects {
                            zones: alloc::vec![tcg_ir::ZoneName::Battlefield],
                            owner: None,
                            pred
                        },
                        min: 1,
                        max: 1,
                        divide: None,
                        evenly: false,
                        shares: None,
                        other_than: Vec::new(),
                        mode: None,
                    }]
                })
                .unwrap_or_default(),
        }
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
            // The bindings its pattern made (ir-v2 §9).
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
                self.state.open_scope();
                c.stage = 1;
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
                    },
                };
                Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![e]))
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
                // 700.2a: the mode is chosen first.
                if !c.mode_bound
                    && c.trigger.is_none()
                    && let Some(h) = self.frame_header(&c)
                    && h.modes > 0
                {
                    let player = c.player;
                    // 700.2d: one or more modes: any nonempty set of them, as a bitmask.
                    let max = if h.modes_any { (1u32 << h.modes) - 1 } else { h.modes };
                    return Next::Ask(
                        Frame::Cast(c),
                        player,
                        DecisionKind::ChooseNumber { reason: Reason::Mode, min: 1, max },
                    );
                }
                // 601.2b, 602.2b: announce the value of X (a spell's mana cost, or an activation
                // cost).
                let ability_x = c.ability.is_some_and(|i| {
                    matches!(self.db.def(c.key.card).abilities.get(i as usize).map(Ability::unhidden),
                        Some(Ability::Activated { cost, .. }) if cost.mana.as_ref().is_some_and(|m| m.x > 0))
                });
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
                if ability_x || (c.ability.is_none() && self.db.def(c.key.card).mana_cost.is_some_and(|m| m.x > 0)) {
                    let pool: u32 = self.state.player(c.player).pool.iter().sum();
                    let sources = self.mana_abilities(c.player).len() as u32;
                    let max = pool + if self.mana_can_grow() { 4 * sources } else { sources };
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
                    // An ability's `this` is its source (ir-v2 §7.1).
                    let this = if c.ability.is_some() { c.from } else { object };
                    let ctx = Ctx { this, you: c.player, it: None };
                    let mut among = target_candidates(self, ctx, &[], &t.from);
                    among.retain(|x| !c.picked.contains(x));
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
                    // 601.2d: each target of an uneven division receives at least one, so there
                    // are at most as many targets as there is to divide.
                    let mut t = t.clone();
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
                    if t.max == 1 && t.min == 1 {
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
                let cost = match c.ability {
                    None => {
                        let mut cost = self
                            .header(c.key)
                            .and_then(|p| p.header.additional_cost.clone())
                            .or_else(|| self.card_additional_cost(c.key.card))
                            .unwrap_or_default();
                        let alt = c.mode.as_ref().and_then(|m| m.alt.clone());
                        let mut m = match (&alt, c.free) {
                            (_, true) => ManaCost::default(),
                            // 118.9: an alternative cost instead of the mana cost.
                            (Some(a), false) => {
                                cost.parts.extend(a.parts.iter().cloned());
                                self.total_from(object, a.mana.unwrap_or_default())
                            }
                            (None, false) => self.total_mana_cost(object),
                        };
                        // 601.2f: extra generic from the choices made (Fireball).
                        if let Some(e) = self.header(c.key).and_then(|p| p.header.extra_generic.clone()) {
                            let env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                            m.generic +=
                                self.eval(Ctx { this: object, you: c.player, it: None }, &env, &e).int().max(0) as u32;
                        }
                        cost.mana = Some(m);
                        cost
                    }
                    Some(i) => match self.db.def(c.key.card).abilities[i as usize].unhidden() {
                        Ability::Activated { cost, .. } => cost.clone(),
                        _ => Cost::default(),
                    },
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
                    m.generic += m.x * self.state.stack_data(object).map_or(0, |d| d.x);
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
                        m.generic += c.generic;
                        for k in 0..5 {
                            m.colored[k] += c.colored[k];
                            m.phyrexian[k] += c.phyrexian[k];
                        }
                        cost.mana = Some(m);
                    }
                }
                let mut pay = PayFrame::new(c.player, Some(object), ctx, &cost, true, false);
                pay.subject = Some(ctx.this);
                pay.env = self.state.stack_data(object).map(|d| d.env.clone()).unwrap_or_default();
                c.stage = 4;
                self.last_pay = None;
                Next::Call(Frame::Cast(c), Frame::Pay(Box::new(pay)))
            }
            // 601.2i / 602.2e: it becomes cast or activated.
            _ => {
                if self.last_pay.take() != Some(true) {
                    return self.abandon_cast();
                }
                self.state.commit_scope();
                if c.trigger.is_some() {
                    return Next::Pop;
                }
                let object = c.object.expect("on the stack");
                let e = if c.ability.is_some() {
                    Event::Activated { ability: object }
                } else {
                    Event::Cast { spell: object }
                };
                Next::Then(propose(Cause::Cast, vec![e]))
            }
        }
    }

    /// 601.2c–d: a multi-target slot is complete: bind its targets, then its division.
    fn finish_slot(&mut self, mut c: Box<CastFrame>, object: ObjectId) -> Next {
        let t = self.frame_targets(&c)[c.slot as usize].clone();
        let picked = core::mem::take(&mut c.picked);
        let slot = c.slot;
        c.slot += 1;
        let mut events = vec![Event::Bound { object, slot: t.bind.0, value: Value::Targets(picked.clone()) }];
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
    fn abandon_cast(&mut self) -> Next {
        self.state.rollback_scope();
        Next::Pop
    }

    pub(crate) fn handle_cast(&mut self, mut c: Box<CastFrame>, r: Response) -> Next {
        match r {
            // A multi-target slot: one more target (bound when the slot ends).
            Response::Target(t)
                if self.frame_targets(&c).get(c.slot as usize).is_some_and(|x| !(x.min == 1 && x.max == 1)) =>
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
            // 601.2b: the way it's cast.
            Response::Number(n) if c.ability.is_none() && c.mode.is_none() && c.modes.len() > 1 => {
                c.mode = c.modes.get(n as usize).cloned();
                Next::Keep(Frame::Cast(c))
            }
            Response::Number(n) if !c.mode_bound && self.frame_header(&c).is_some_and(|h| h.modes > 0) => {
                let object = c.object.expect("on the stack");
                c.mode_bound = true;
                let bind = self.frame_header(&c).and_then(|h| h.mode).expect("mode binding").0;
                Next::Call(
                    Frame::Cast(c),
                    propose(Cause::Cast, vec![Event::Bound { object, slot: bind, value: Value::Int(i64::from(n)) }]),
                )
            }
            Response::Number(x) => {
                let object = c.object.expect("on the stack");
                Next::Call(Frame::Cast(c), propose(Cause::Cast, vec![Event::ChooseX { object, x }]))
            }
            Response::Cancel => self.abandon_cast(),
            other => unreachable!("cast response {other:?}"),
        }
    }

    // ---------------------------------------------------------------------------------------
    // Mana abilities (605.3b): resolve immediately, no stack.

    pub(crate) fn step_mana_ability(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        ability: ManaAbility,
        stage: u8,
    ) -> Next {
        match (ability, stage) {
            // 305.6: "{T}: Add [mana]": the cost and the mana in one action.
            (ManaAbility::Intrinsic(c), _) => Next::Then(propose(
                Cause::TapForMana,
                vec![Event::Tap { object: source }, Event::AddMana { player, color: c, amount: 1 }],
            )),
            (ManaAbility::Printed { card, ability: i }, 0) => {
                let cost = match self.db.def(card).abilities.get(i as usize).map(Ability::unhidden) {
                    Some(Ability::Activated { cost, .. }) => cost.clone(),
                    _ => Cost::default(),
                };
                if cost.mana.is_none() && cost.parts == [CostPart::Tap] {
                    return Next::Call(
                        Frame::ManaAbility { player, source, ability, stage: 1 },
                        propose(Cause::TapForMana, vec![Event::Tap { object: source }]),
                    );
                }
                // 605.3: any other cost is paid like a cost, in its own scope (a failed payment
                // is rolled back); then the ability's effect.
                self.state.open_scope();
                let mut pay =
                    PayFrame::new(player, None, Ctx { this: source, you: player, it: None }, &cost, true, true);
                pay.subject = Some(source);
                self.last_pay = None;
                Next::Call(Frame::ManaAbility { player, source, ability, stage: 2 }, Frame::Pay(Box::new(pay)))
            }
            (ManaAbility::Printed { .. }, 2) if self.last_pay.take() != Some(true) => Next::Pop,
            (ManaAbility::Printed { card, ability: i }, _) => {
                let tapped_for_mana = stage == 1;
                match self.chars(source).map(|_| card) {
                    Some(card) => {
                        let key = ProgKey { card, ability: i };
                        let mut pf = ProgFrame::new(
                            key,
                            Ctx { this: source, you: player, it: None },
                            vec![Value::None; program_of(self, key).binds.len()],
                        );
                        // 106.12: a {T} mana ability taps its permanent for mana.
                        if tapped_for_mana {
                            pf.mana_cause = Some(Cause::TapForMana);
                        }
                        Next::Then(Frame::Program(Box::new(pf)))
                    }
                    None => Next::Pop,
                }
            }
        }
    }

    /// 116.2d: static abilities whose effect applies to `p`, that `p` may pay to ignore now.
    pub(crate) fn ignorable(&self, p: PlayerId) -> Vec<(ObjectId, u16)> {
        let mods = self.legal_mods(crate::chars::Subject::Player(p));
        let mut out = Vec::new();
        for &o in self.state.battlefield() {
            if !mods.iter().any(|(_, ctx)| ctx.this == o) {
                continue;
            }
            for (card, i) in self.card_abilities(o) {
                if let Ability::Static { opts, .. } = self.db.def(card).abilities[i as usize].unhidden()
                    && let Some(cost) = &opts.ignore
                    && !self.state.ignores(p, o, u32::from(i))
                    && self.afford(p, Ctx { this: o, you: p, it: None }, cost, None) != Afford::Unpayable
                {
                    out.push((o, i));
                }
            }
        }
        out
    }

    pub(crate) fn step_ignore(&mut self, player: PlayerId, source: ObjectId, ability: u16, stage: u8) -> Next {
        match stage {
            0 => {
                let cost = self
                    .chars(source)
                    .and_then(|c| match self.db.def(c.card).abilities.get(ability as usize).map(Ability::unhidden) {
                        Some(Ability::Static { opts, .. }) => opts.ignore.clone(),
                        _ => None,
                    })
                    .unwrap_or_default();
                self.state.open_scope();
                let pay = PayFrame::new(player, None, Ctx { this: source, you: player, it: None }, &cost, true, true);
                self.last_pay = None;
                Next::Call(Frame::Ignore { player, source, ability, stage: 1 }, Frame::Pay(Box::new(pay)))
            }
            _ if self.last_pay.take() == Some(true) => Next::Then(propose(
                Cause::Procedure,
                vec![Event::Ignore { player, source, ability: u32::from(ability) }],
            )),
            _ => Next::Pop,
        }
    }

    // ---------------------------------------------------------------------------------------
    // Paying (601.2g–h, 118)

    fn finish_pay(&mut self, f: &PayFrame, paid: bool) -> Next {
        if f.own_scope {
            if paid {
                self.state.commit_scope();
            } else {
                self.state.rollback_scope();
            }
        }
        self.last_pay = Some(paid);
        Next::Pop
    }

    /// What can be spent now: a color of the pool (0..5), or 6 + the index of a restricted
    /// mana whose restriction the payment's subject meets (106.6).
    fn spendable(&self, f: &PayFrame) -> Vec<u8> {
        let p = self.state.player(f.player);
        let phyrexian = |c: u8| f.parts.iter().any(|(_, p)| *p == CostPart::Phyrexian(c));
        let fits = |c: u8| (c < 5 && (f.colored[c as usize] > 0 || phyrexian(c))) || f.generic > 0;
        let mut out: Vec<u8> = (0..6u8).filter(|&c| p.pool[c as usize] > 0 && fits(c)).collect();
        if let Some(s) = f.subject {
            for (i, (c, r)) in p.restricted.iter().enumerate().take(249) {
                let ctx = Ctx { this: r.this, you: r.you, it: None };
                if fits(*c) && self.matches(ctx, &[], s, &r.only) {
                    out.push(6 + i as u8);
                }
            }
        }
        out
    }

    fn part_payable(&self, f: &PayFrame, part: &CostPart) -> bool {
        // A pending mana part is added to the mana owed, not paid as a part.
        if matches!(part, CostPart::Mana(_)) {
            return false;
        }
        // 107.4f, 119.4: paying a Phyrexian symbol as a part is paying 2 life (its mana is
        // spent like any other).
        if matches!(part, CostPart::Phyrexian(_)) {
            return self.state.player(f.player).life >= 2;
        }
        let cost = Cost { mana: None, parts: vec![part.clone()] };
        self.afford_env(f.player, f.ctx, &f.env, &cost, Some(f.ctx.this)) != Afford::Unpayable
    }

    pub(crate) fn step_pay(&mut self, mut f: Box<PayFrame>) -> Next {
        let player = f.player;
        // 400.7j: the cards a cost moved to a public zone, as the objects they became.
        if let (Some((slot, old, many)), Some(object)) = (f.rebind.take(), f.object) {
            let new: Vec<ObjectId> = old
                .iter()
                .filter_map(|&o| {
                    self.state.successor(o).filter(|n| self.state.object(*n).is_some_and(|x| x.zone.is_public()))
                })
                .collect();
            if new.len() == old.len() {
                let value = if many { Value::Objects(new) } else { Value::Object(new[0]) };
                return Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::Bound { object, slot, value }]));
            }
        }
        // A mana cost that depends on what another part chose ("pay its mana cost"): added to
        // the mana owed once it can be read (the bindings are the spell's or ability's).
        if f.parts.iter().any(|(_, p)| matches!(p, CostPart::Mana(_))) {
            if let Some(o) = f.object
                && let Some(d) = self.state.stack_data(o)
            {
                f.env = d.env.clone();
            }
            let ctx = f.ctx;
            let env = f.env.clone();
            let mut added = tcg_ir::ManaCost::default();
            let mut any = false;
            f.parts.retain(|(_, p)| match p {
                CostPart::Mana(e) => match self.eval(ctx, &env, e) {
                    Value::Mana(c) => {
                        added.generic += c.generic;
                        for k in 0..5 {
                            added.colored[k] += c.colored[k];
                            added.phyrexian[k] += c.phyrexian[k];
                        }
                        any = true;
                        false
                    }
                    _ => true,
                },
                _ => true,
            });
            if any {
                f.generic += added.generic;
                for k in 0..5 {
                    f.colored[k] += added.colored[k];
                }
                // 107.4f: its Phyrexian symbols become parts of their own.
                let mut next = f.parts.iter().map(|(j, _)| j + 1).max().unwrap_or(0).max(1000);
                for c in 0..5u8 {
                    for _ in 0..added.phyrexian[c as usize] {
                        f.parts.push((next, CostPart::Phyrexian(c)));
                        next += 1;
                    }
                }
                f.abilities_phase = added.mana_value() > 0;
            }
        }
        if f.abilities_phase {
            if self.mana_abilities(player).is_empty() {
                let mut f = f;
                f.abilities_phase = false;
                return Next::Keep(Frame::Pay(f));
            }
            return Next::Ask(Frame::Pay(f), player, DecisionKind::ManaAbilities);
        }
        if let Some((i, chosen)) = &f.choosing {
            let (i, chosen) = (*i, chosen.clone());
            let (from, count) = match &f.parts.iter().find(|(j, _)| *j == i).expect("part").1 {
                CostPart::Sacrifice { from, count, .. }
                | CostPart::Discard { from, count, .. }
                | CostPart::ExileFrom { from, count, .. } => (self.eval(f.ctx, &f.env, from).objects(), *count),
                CostPart::TapUntapped { from, count, .. } => (
                    self.eval(f.ctx, &f.env, from)
                        .objects()
                        .into_iter()
                        .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped))
                        .collect(),
                    *count,
                ),
                _ => unreachable!("choosing for a non-choice part"),
            };
            let left: Vec<ObjectId> = from.into_iter().filter(|o| !chosen.contains(o)).collect();
            let remaining = count - chosen.len() as u32;
            return Next::Ask(
                Frame::Pay(f),
                player,
                DecisionKind::ChooseObject { reason: Reason::Cost, from: left, remaining, can_stop: false },
            );
        }
        if f.generic == 0 && f.colored == [0; 5] && f.parts.is_empty() {
            return self.finish_pay(&f, true);
        }
        let can_spend = !self.spendable(&f).is_empty();
        let can_part = f.parts.iter().any(|(_, p)| self.part_payable(&f, p));
        if !can_spend && !can_part && !f.cancellable {
            return self.finish_pay(&f, false);
        }
        if !can_spend && !can_part {
            // Only Cancel remains: the payment can't be completed (118.3).
            let (generic, colored, parts) = (f.generic, f.colored, f.parts.len() as u32);
            return Next::Ask(Frame::Pay(f), player, DecisionKind::Pay { generic, colored, parts });
        }
        let (generic, colored, parts) = (f.generic, f.colored, f.parts.len() as u32);
        Next::Ask(Frame::Pay(f), player, DecisionKind::Pay { generic, colored, parts })
    }

    pub(crate) fn handle_pay(&mut self, mut f: Box<PayFrame>, r: Response) -> Next {
        match r {
            Response::ActivateMana { source, ability } => {
                let player = f.player;
                Next::Call(Frame::Pay(f), Frame::ManaAbility { player, source, ability, stage: 0 })
            }
            Response::Done => {
                f.abilities_phase = false;
                Next::Keep(Frame::Pay(f))
            }
            Response::Cancel => self.finish_pay(&f, false),
            Response::Spend(s) => {
                let player = f.player;
                let (c, event) = if s >= 6 {
                    let index = u32::from(s - 6);
                    (self.state.player(player).restricted[index as usize].0, Event::SpendRestricted { player, index })
                } else {
                    (s, Event::SpendMana { player, color: s })
                };
                // Colored first, then a Phyrexian symbol of that color (only its color or life
                // pays it, so this is never worse than paying generic), then generic.
                let phyrexian = f.parts.iter().position(|(_, p)| c < 5 && *p == CostPart::Phyrexian(c));
                if c < 5 && f.colored[c as usize] > 0 {
                    f.colored[c as usize] -= 1;
                } else if let Some(k) = phyrexian {
                    f.parts.remove(k);
                } else {
                    f.generic -= 1;
                }
                Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![event]))
            }
            Response::PayPart(i) => {
                let part = f.parts.iter().find(|(j, _)| *j == i).expect("part").1.clone();
                match part {
                    CostPart::Tap => {
                        f.parts.retain(|(j, _)| *j != i);
                        let object = f.ctx.this;
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::Tap { object }]))
                    }
                    // 701.17a: the top N cards into the graveyard.
                    CostPart::Mill(n) => {
                        f.parts.retain(|(j, _)| *j != i);
                        let lib = self.state.player(f.player).library.clone();
                        let events = lib
                            .iter()
                            .rev()
                            .take(n as usize)
                            .map(|&o| crate::frames::move_to(o, Zone::Graveyard, Position::Top))
                            .collect();
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
                    }
                    // 107.4f: a Phyrexian symbol paid with 2 life.
                    CostPart::Phyrexian(_) => {
                        f.parts.retain(|(j, _)| *j != i);
                        let player = f.player;
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::LifeLoss { player, amount: 2 }]))
                    }
                    CostPart::PayLife(n) => {
                        f.parts.retain(|(j, _)| *j != i);
                        let player = f.player;
                        // 119.4: paying life is losing it.
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::LifeLoss { player, amount: n }]))
                    }
                    // 606.4: loyalty counters as the cost (and 606.3's once per turn).
                    CostPart::Loyalty(n) => {
                        f.parts.retain(|(j, _)| *j != i);
                        let object = f.ctx.this;
                        let kind = alloc::string::String::from("loyalty");
                        let mut events = vec![Event::LoyaltyActivated { object }];
                        match n {
                            1.. => events.push(Event::PutCounters { object, kind, amount: n as u32 }),
                            ..0 => events.push(Event::RemoveCounters { object, kind, amount: n.unsigned_abs() }),
                            0 => {}
                        }
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
                    }
                    CostPart::RemoveCounters { kind, n } => {
                        f.parts.retain(|(j, _)| *j != i);
                        let object = f.ctx.this;
                        Next::Call(
                            Frame::Pay(f),
                            propose(Cause::Cost, vec![Event::RemoveCounters { object, kind, amount: n }]),
                        )
                    }
                    _ => {
                        f.choosing = Some((i, Vec::new()));
                        Next::Keep(Frame::Pay(f))
                    }
                }
            }
            Response::Object(o) => {
                let (i, mut chosen) = f.choosing.take().expect("choosing");
                chosen.push(o);
                let part = f.parts.iter().find(|(j, _)| *j == i).expect("part").1.clone();
                if let CostPart::TapUntapped { bind, count, .. } = part {
                    if (chosen.len() as u32) < count {
                        f.choosing = Some((i, chosen));
                        return Next::Keep(Frame::Pay(f));
                    }
                    f.parts.retain(|(j, _)| *j != i);
                    let mut events: Vec<Event> = Vec::new();
                    if let Some(object) = f.object {
                        let value = if count == 1 { Value::Object(chosen[0]) } else { Value::Objects(chosen.clone()) };
                        events.push(Event::Bound { object, slot: bind.0, value });
                    }
                    events.extend(chosen.iter().map(|&object| Event::Tap { object }));
                    return Next::Call(Frame::Pay(f), propose(Cause::Cost, events));
                }
                let (bind, count, to, cause) = match part {
                    CostPart::Sacrifice { bind, count, .. } => (bind, count, Zone::Graveyard, Cause::Sacrifice),
                    CostPart::Discard { bind, count, .. } => (bind, count, Zone::Graveyard, Cause::Discard),
                    CostPart::ExileFrom { bind, count, .. } => (bind, count, Zone::Exile, Cause::Exile),
                    _ => unreachable!(),
                };
                if (chosen.len() as u32) < count {
                    f.choosing = Some((i, chosen));
                    return Next::Keep(Frame::Pay(f));
                }
                f.parts.retain(|(j, _)| *j != i);
                let mut events: Vec<Event> = Vec::new();
                // The binding is Live: the objects as they were (608.2h reads their LKI).
                if let Some(object) = f.object {
                    let value = if count == 1 { Value::Object(chosen[0]) } else { Value::Objects(chosen.clone()) };
                    events.push(Event::Bound { object, slot: bind.0, value });
                    if cause != Cause::Sacrifice {
                        f.rebind = Some((bind.0, chosen.clone(), count != 1));
                    }
                }
                events.extend(chosen.iter().map(|&o| Event::Move {
                    object: o,
                    card: None,
                    from: to,
                    to,
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: None,
                }));
                // 701.21a: sacrificing as a cost is sacrificing ("whenever you sacrifice"); other
                // cost moves keep the Cost cause.
                let cause = if cause == Cause::Sacrifice { Cause::Sacrifice } else { Cause::Cost };
                Next::Call(Frame::Pay(f), propose(cause, events))
            }
            other => unreachable!("pay response {other:?}"),
        }
    }

    pub(crate) fn legal_pay(&self, f: &PayFrame, out: &mut Vec<Response>) {
        if f.abilities_phase {
            out.extend(
                self.mana_abilities(f.player)
                    .into_iter()
                    .map(|(source, ability)| Response::ActivateMana { source, ability }),
            );
            out.push(Response::Done);
        } else if let Some((i, chosen)) = &f.choosing {
            let from = match &f.parts.iter().find(|(j, _)| j == i).expect("part").1 {
                CostPart::Sacrifice { from, .. }
                | CostPart::Discard { from, .. }
                | CostPart::ExileFrom { from, .. } => self.eval(f.ctx, &f.env, from).objects(),
                CostPart::TapUntapped { from, .. } => self
                    .eval(f.ctx, &f.env, from)
                    .objects()
                    .into_iter()
                    .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped))
                    .collect(),
                _ => Vec::new(),
            };
            out.extend(from.into_iter().filter(|o| !chosen.contains(o)).map(Response::Object));
        } else {
            out.extend(self.spendable(f).into_iter().map(Response::Spend));
            out.extend(f.parts.iter().filter(|(_, p)| self.part_payable(f, p)).map(|(i, _)| Response::PayPart(*i)));
        }
        if f.cancellable {
            out.push(Response::Cancel);
        }
    }

    // ---------------------------------------------------------------------------------------
    // Resolving (608)

    pub(crate) fn step_resolve(&mut self, object: ObjectId, stage: u8) -> Next {
        // 303.4f: an Aura that entered becomes attached to what it targeted.
        if stage == 2 {
            let target = self.state.log().iter().rev().find_map(|e| match e.env.event {
                Event::BecameTarget { object: o, target, .. } if o == object => Some(target),
                _ => None,
            });
            return match (self.state.successor(object), target) {
                (Some(aura), Some(to)) if self.state.object(aura).is_some_and(|a| a.zone == Zone::Battlefield) => {
                    let e = match to {
                        TargetChoice::Object(to) => Event::Attach { object: aura, to, from: None },
                        TargetChoice::Player(to) => Event::AttachPlayer { object: aura, to },
                    };
                    Next::Then(propose(Cause::Resolve, vec![e]))
                }
                _ => Next::Pop,
            };
        }
        let Some(obj) = self.state.object(object) else { return Next::Pop };
        if obj.zone != Zone::Stack {
            return Next::Pop;
        }
        let card = obj.card;
        let controller = obj.controller;
        let data = self.state.stack_data(object).cloned().unwrap_or_default();
        let is_ability = data.ability.is_some();
        let key = match data.ability {
            Some((_, i)) => Some(ProgKey { card, ability: i }),
            None => self.spell_program(object).map(|(i, _)| ProgKey { card, ability: i }),
        };
        if stage == 1 {
            // 608.2n: an instant or sorcery goes to its owner's graveyard; an ability ceases to exist.
            let e = if is_ability {
                Event::AbilityRemoved { object }
            } else {
                Event::Move {
                    object,
                    card: None,
                    from: Zone::Stack,
                    to: Zone::Graveyard,
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: None,
                }
            };
            return Next::Then(propose(Cause::Resolve, vec![e]));
        }
        let Some(key) = key else {
            // 608.3b: an Aura spell whose target is illegal doesn't resolve.
            let players = self.enchant_players(card);
            let pred = self.enchant_pred(card);
            if pred.is_some() || players.is_some() {
                let sctx = Ctx { this: object, you: controller, it: None };
                let legal = data.targets.first().copied().flatten().is_some_and(|t| {
                    // Still a legal target (hexproof, protection …) and still enchantable.
                    let candidates = self.targets_of(ProgKey { card, ability: u16::MAX });
                    let still = candidates.first().is_some_and(|slot| {
                        crate::interp::target_candidates(self, sctx, &data.env, &slot.from).contains(&t)
                    });
                    still
                        && match (t, &pred, &players) {
                            (TargetChoice::Object(o), Some(pred), _) => {
                                self.state.object(o).is_some_and(|x| x.zone == Zone::Battlefield)
                                    && self.matches(sctx, &[], o, pred)
                            }
                            (TargetChoice::Player(p), _, Some(_)) => self.state.player(p).lost.is_none(),
                            _ => false,
                        }
                });
                let e = Event::Move {
                    object,
                    card: None,
                    from: Zone::Stack,
                    to: if legal { Zone::Battlefield } else { Zone::Graveyard },
                    position: Position::Top,
                    tapped: false,
                    controller: if legal { Some(controller) } else { None },
                    new: None,
                };
                if !legal {
                    return Next::Then(propose(Cause::Fizzle, vec![e]));
                }
                return Next::Call(Frame::Resolve { object, stage: 2 }, propose(Cause::Resolve, vec![e]));
            }
            // 608.3: a permanent spell enters the battlefield under its controller's control.
            return Next::Then(propose(
                Cause::Resolve,
                vec![Event::Move {
                    object,
                    card: None,
                    from: Zone::Stack,
                    to: Zone::Battlefield,
                    position: Position::Top,
                    tapped: false,
                    controller: Some(controller),
                    new: None,
                }],
            ));
        };
        let prog = match &data.program {
            Some(p) => (**p).clone(),
            None => program_of(self, key).clone(),
        };
        let this = data.ability.map_or(object, |(src, _)| src);
        let ctx = Ctx { this, you: controller, it: None };
        let mut env = data.env.clone();
        // 603.4: an intervening "if" is checked again as the ability resolves.
        if let Some((_, i)) = data.ability
            && data.program.is_none()
            && let Some(tcg_ir::Ability::Triggered { opts, .. }) =
                self.db.def(card).abilities.get(i as usize).map(|a| a.unhidden())
            && let Some(cond) = &opts.cond
        {
            let mut e2 = env.clone();
            e2.resize(prog.binds.len().max(e2.len()), Value::None);
            if !self.eval(ctx, &e2, cond).truthy() {
                return Next::Then(propose(Cause::Resolve, vec![Event::AbilityRemoved { object }]));
            }
        }
        env.resize(prog.binds.len(), Value::None);
        // 608.2b: targets still legal? (700.2: only the chosen mode's, indexed as when cast.)
        let chosen_mode = prog.header.mode.and_then(|b| env.get(b.0 as usize)).map(|v| v.int() as u32);
        let slots: Vec<&tcg_ir::Target> =
            prog.header.targets.iter().filter(|t| mode_applies(t.mode, chosen_mode, prog.header.modes_any)).collect();
        let mut any_legal = slots.is_empty();
        for (slot, t) in slots.into_iter().enumerate() {
            let candidates = target_candidates(self, Ctx { this, you: controller, it: None }, &env, &t.from);
            if !(t.min == 1 && t.max == 1) {
                // A multi-target slot: illegal targets are dropped (608.2b); with none left it's
                // as if it had none.
                let kept: Vec<TargetChoice> = match &env[t.bind.0 as usize] {
                    Value::Targets(v) => v.iter().copied().filter(|x| candidates.contains(x)).collect(),
                    _ => Vec::new(),
                };
                if !kept.is_empty() || t.min == 0 {
                    any_legal = true;
                }
                env[t.bind.0 as usize] = Value::Targets(kept);
                continue;
            }
            let chosen = data.targets.get(slot).copied().flatten();
            let legal = chosen.is_some_and(|c| candidates.contains(&c));
            if legal {
                any_legal = true;
            } else {
                env[t.bind.0 as usize] = Value::None;
            }
        }
        if !any_legal {
            let e = if is_ability {
                Event::AbilityRemoved { object }
            } else {
                Event::Move {
                    object,
                    card: None,
                    from: Zone::Stack,
                    to: Zone::Graveyard,
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: None,
                }
            };
            return Next::Then(propose(Cause::Fizzle, vec![e]));
        }
        let mut pf = match &data.program {
            Some(p) => ProgFrame::rule(crate::interp::Prog::Rule(p.clone()), ctx, env),
            None => ProgFrame::new(key, ctx, env),
        };
        pf.stack = Some(object);
        Next::Call(Frame::Resolve { object, stage: 1 }, Frame::Program(Box::new(pf)))
    }
}

/// 605.1a: no targets, could add mana.
pub(crate) fn is_mana_ability(p: &Program) -> bool {
    fn adds(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| match s {
            Stmt::Verb(Verb::AddMana { .. }) => true,
            Stmt::As { stmt, .. } => adds(core::slice::from_ref(stmt)),
            Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => adds(body),
            Stmt::If { then, otherwise, .. } => adds(then) || adds(otherwise),
            _ => false,
        })
    }
    p.header.targets.is_empty() && adds(&p.body)
}
