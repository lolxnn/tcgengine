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
    /// 702.33a: the kicker question was asked (and is awaiting its answer while `kick_pending`).
    kick_asked: bool,
    kick_pending: bool,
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
    /// 702.51a: the spell being paid for has convoke.
    pub(crate) convoke: bool,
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
            convoke: false,
        }
    }
}

mod abilities;
mod announce;
mod casting;
mod check;
mod mana;
mod pay;
mod resolve;

/// 106.3, 109.2: whether mana from this source may be spent where only mana "produced by
/// [description]" may: the source was a permanent matching the description when it produced
/// the mana (types, supertypes, subtypes; and, or, not).
pub(crate) fn source_from(s: &crate::state::ManaSource, p: &tcg_ir::Pred) -> bool {
    fn m(s: &crate::state::ManaSource, p: &tcg_ir::Pred) -> bool {
        use tcg_ir::Pred;
        match p {
            Pred::Any => true,
            Pred::Type(t) => s.types.contains(t),
            Pred::Supertype(t) => s.supertypes.contains(t),
            Pred::Subtype(t) => s.subtypes.iter().any(|x| x.eq_ignore_ascii_case(t)),
            Pred::And(ps) => ps.iter().all(|p| m(s, p)),
            Pred::Or(ps) => ps.iter().any(|p| m(s, p)),
            Pred::Not(p) => !m(s, p),
            _ => false,
        }
    }
    s.permanent && m(s, p)
}

/// Two units' sources are the same kind for every rule that looks at sources (106.3).
pub(crate) fn same_kind(a: Option<&crate::state::ManaSource>, b: Option<&crate::state::ManaSource>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.permanent == b.permanent && a.types == b.types && a.supertypes == b.supertypes && a.subtypes == b.subtypes
        }
        (None, None) => true,
        _ => false,
    }
}

/// A unit of mana from a source matching `p` (see [`source_from`]).
pub(crate) fn unit_from(u: &crate::state::ManaUnit, p: &tcg_ir::Pred) -> bool {
    u.source.as_ref().is_some_and(|s| source_from(s, p))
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
