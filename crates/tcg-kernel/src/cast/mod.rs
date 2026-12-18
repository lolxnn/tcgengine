//! Casting (601), activating (602), mana abilities (605), paying costs (601.2g–h, 118),
//! resolving (608), and what `legal()` offers at priority (117.1a, arch: engine.mana.afford).

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use tcg_ir::{Ability, CardType, Cost, CostPart, ManaCost, ManaSpec, Mod, Program, Stmt, Verb};

use crate::chars::Subject;

use crate::events::propose;
use crate::events::{Cause, Event, Position};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::{Ctx, ProgFrame, ProgKey, program_of, target_candidates};
use crate::protocol::{DecisionKind, ManaAbility, Reason, Response, TargetChoice};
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
    /// 101.2: a "can't play lands" rule applies.
    CantPlayLand,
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
            Unplayable::CantCast | Unplayable::CantPlayLand => "101.2",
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

/// Three-valued affordability (arch: engine.mana.afford).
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
    /// The alternative cost was just recorded: the spell's program may be another one now.
    via: bool,
    /// 702.33a: the kicker question was asked (and is awaiting its answer while `kick_pending`).
    kick_asked: bool,
    kick_pending: bool,
    /// 601.2b: which of an activation cost's alternatives is paid, and those it is being chosen among.
    one_of: Option<u8>,
    one_of_among: Vec<u8>,
    /// 601.2b: how many optional additional costs were asked; the one awaiting its answer.
    opt_asked: u8,
    opt_pending: Option<alloc::string::String>,
    /// 609.4b: what an effect on the card where it was lets be spent (`PayFrame::wild`).
    wild: u8,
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
    /// 702.37c: cast face down (a morph ability), as a 2/2 creature; `alt` is {3}.
    pub face_down: bool,
    /// 702.168b: what it is face down as (disguise: with ward {2}).
    pub down_as: crate::state::FaceDown,
    /// Which face it is cast as (716.3 an Adventure, 712.8b a modal double-faced card's back);
    /// `alt` is that face's mana cost.
    pub face: CastFace,
    /// The name of the alternative cost (`:as evoke`), recorded on the spell when it's paid.
    pub label: Option<alloc::string::String>,
    /// 601.2b, 702.81a: the additional cost of casting it this way (retrace), paid with the rest (601.2f).
    pub extra: Option<Cost>,
    /// 601.3: the name of the permission it is cast under, when that sets no cost ("you may cast this card
    /// from your graveyard. If you do, …"): `alt` and `label` may be another effect's alternative cost.
    pub under: Option<alloc::string::String>,
    /// 601.3: the once-each-turn permissions and alternative costs this way uses ("once during each of your
    /// turns, you may cast …"): each its source and the rule's hash, used up for the turn by the spell cast.
    pub limit: Limits,
    /// 702.190a: this way may be used any time the player could cast an instant (an alternative cost
    /// given `:during` a step of theirs, offered only then); the card's own timing doesn't apply to it.
    pub instant: bool,
}

/// 601.3: once-each-turn limits, each its source and the rule's hash (`CastMode::limit`).
pub type Limits = Vec<(ObjectId, u64)>;

/// The face a card is cast as (716.3, 712.8b).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CastFace {
    Front,
    /// 716.3: as its Adventure.
    Adventure,
    /// 712.8b: a modal double-faced card's back face.
    Back,
    /// 709.3: one half of a split card (0: left, 1: right).
    Half(u8),
    /// 719.3, 702.160a: a prototyped spell.
    Prototype,
    /// 702.103a: a bestowed Aura spell.
    Bestow,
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
            faces: self.modes.iter().map(|m| m.face).collect(),
            labels: self.modes.iter().map(|m| m.label.as_deref().or(m.under.as_deref())).collect(),
            face_down: self.modes.iter().map(|m| m.face_down).collect(),
        }
    }

    pub(crate) fn way_costs(&self, g: &crate::game::Game) -> Vec<tcg_ir::ManaCost> {
        let card = self.object.unwrap_or(self.from);
        self.modes.iter().map(|m| g.mode_mana(self.player, card, m, &tcg_ir::ManaCost::default())).collect()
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
    /// 107.4c: {C} still owed (only colorless mana pays it).
    colorless: u32,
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
    /// 106.12: the cost of a mana ability: its {T} taps the permanent for mana.
    for_mana: bool,
    /// The cost of a spell or an activated ability (a mana ability's included), which rules
    /// forbidding costs restrict (118.3, `cant_pay_life`); not a special action's, nor one paid while
    /// something resolves (118.12).
    pub(crate) spell_or_ability: bool,
    /// The bindings the cost reads (the spell's or ability's, its arguments included).
    pub(crate) env: Vec<Value>,
    /// 601.2b, 601.2h: parts read with other bindings than `env`, by index: an optional
    /// additional cost's parts read their keyword instance's arguments ("casualty N": a creature
    /// with power N or greater, 702.153a), not the spell's.
    pub(crate) part_env: Vec<(u32, Vec<Value>)>,
    /// 400.7j: cards a cost just moved to a public zone (discarded, exiled): rebound to the
    /// objects they became, which the effects can find. (A sacrifice keeps the permanent as it
    /// was: its last known information, 608.2h.)
    rebind: Option<(u16, Vec<ObjectId>, bool)>,
    /// 607.2a, 607.2q: cards a part of the cost just exiled (an exile cost, delve, collect evidence, behold
    /// and exile, craft materials): linked, as the cards they became in exile, to the object the cost is
    /// paid for (the spell, which the permanent it becomes inherits, or the ability's source), whose
    /// other abilities read them with `(linked)`: "the exiled card", "cards exiled with it".
    linking: Vec<ObjectId>,
    /// What the parts paid so far bound, when no object on the stack holds the bindings (a
    /// payment during resolution, a mana ability's cost).
    bound: Vec<(u16, Value)>,
    /// 702.51a: the spell being paid for has convoke.
    pub(crate) convoke: bool,
    /// 118.3: the permanent whose counter is being removed, while its kind is chosen.
    pub(crate) kind_on: Option<ObjectId>,
    /// 702.126a: the spell being paid for has improvise.
    pub(crate) improvise: bool,
    /// 702.66a: the spell being paid for has delve.
    pub(crate) delve: bool,
    /// 609.4b: 1: any mana may pay colored symbols ("as though it were mana of any color"); 2: {C}
    /// too ("of any type").
    pub(crate) wild: u8,
    /// 107.4e: the hybrid symbols still owed, as color masks; bit 7 marks a {2/c} symbol (one
    /// mana of its color or two generic). While there are any, mana not paying a colored or
    /// Phyrexian symbol is committed to `spent` (W U B R G C = 0..5) instead of paying a
    /// particular symbol: which symbol each pays is a matching, kept possible at each spend
    /// (`flexible_fit`), never a greedy guess.
    pub(crate) hybrid: Vec<u8>,
    pub(crate) spent: Vec<u8>,
    /// 701.67a, b: how many more generic mana the payer may pay by tapping an untapped artifact or
    /// creature they control (the waterbend parts' amounts); `waterbends`: the cost had one (701.67c).
    pub(crate) waterbend: u32,
    pub(crate) waterbends: bool,
}

impl PayFrame {
    /// Mana still owed: generic, and W U B R G.
    pub fn owed(&self) -> (u32, [u32; 5]) {
        // 609.4b: any mana pays the colored symbols: owed like generic mana.
        if self.wild > 0 {
            let flexible: u32 =
                self.generic + self.hybrid.iter().map(|&h| if h & 0x80 != 0 { 2 } else { 1 }).sum::<u32>();
            let left = flexible.saturating_sub(self.spent.len() as u32);
            return (left + self.colorless + self.colored.iter().sum::<u32>(), [0; 5]);
        }
        // (Shown to hosts with the generic: which mana may pay it is the kernel's legal spends.)
        if self.hybrid.is_empty() {
            return (self.generic + self.colorless, self.colored);
        }
        // Generic and hybrid together ({2/c}: up to two), less what was committed to them.
        let flexible: u32 = self.generic + self.hybrid.iter().map(|&h| if h & 0x80 != 0 { 2 } else { 1 }).sum::<u32>();
        (flexible.saturating_sub(self.spent.len() as u32) + self.colorless, self.colored)
    }

    /// The cost's non-mana components still to pay, by index (`Response::PayPart`).
    pub fn parts(&self) -> &[(u32, CostPart)] {
        &self.parts
    }

    /// The bindings part `i` is read with (`part_env`, else `env`).
    pub(crate) fn env_of(&self, i: u32) -> &[Value] {
        self.part_env.iter().find(|(j, _)| *j == i).map_or(&self.env[..], |(_, e)| &e[..])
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
        // 107.4h: with {S}, the colored and {C} symbols are matched with the hybrid ones
        // (`hybrid_masks`), not paid first.
        let snow = m.snow > 0;
        // 701.67a: a waterbend part isn't paid on its own: its mana is in the mana; it is the taps allowed.
        // (An X still unannounced allows none.)
        let waterbend = cost
            .parts
            .iter()
            .map(|p| match p {
                CostPart::Waterbend(tcg_ir::Expr::Int(n)) => (*n).clamp(0, i64::from(u32::MAX)) as u32,
                _ => 0,
            })
            .sum();
        let waterbends = cost.parts.iter().any(|p| matches!(p, CostPart::Waterbend(_)));
        PayFrame {
            player,
            object,
            ctx,
            generic: m.generic,
            colored: if snow { [0; 5] } else { m.colored },
            colorless: if snow { 0 } else { m.colorless },
            parts: cost
                .parts
                .iter()
                .filter(|p| !matches!(p, CostPart::Waterbend(_)))
                .cloned()
                .chain(phyrexian)
                .enumerate()
                .map(|(i, p)| (i as u32, p))
                .collect(),
            abilities_phase: m.mana_value() > 0,
            cancellable,
            own_scope,
            choosing: None,
            subject: None,
            for_mana: false,
            spell_or_ability: false,
            env: Vec::new(),
            part_env: Vec::new(),
            rebind: None,
            linking: Vec::new(),
            bound: Vec::new(),
            convoke: false,
            improvise: false,
            kind_on: None,
            delve: false,
            wild: 0,
            hybrid: hybrid_masks(&m),
            spent: Vec::new(),
            waterbend,
            waterbends,
        }
    }
}

/// 107.4e: a cost's hybrid symbols as masks (bit 7: a {2/c} symbol).
/// 107.4h: with {S} symbols, every symbol is matched this way (each colored symbol a mask of its
/// color, bit 5 a {C}, bit 6 an {S}): which unit of mana pays which symbol depends then on the units'
/// sources too, and paying a colored symbol first can leave an {S} that no unit left can pay (a snow
/// Forest's green on the {G} of {G}{S}, a Forest's green left).
pub(crate) fn hybrid_masks(m: &tcg_ir::ManaCost) -> Vec<u8> {
    let mut out = Vec::new();
    for (k, &(a, b)) in tcg_ir::HYBRID_PAIRS.iter().enumerate() {
        out.extend(core::iter::repeat_n((1u8 << a) | (1 << b), m.hybrid[k] as usize));
    }
    for c in 0..5u8 {
        out.extend(core::iter::repeat_n(0x80 | (1u8 << c), m.twobrid[c as usize] as usize));
    }
    if m.snow > 0 {
        out.extend(plain_masks(m.colored, m.colorless, m.snow));
    }
    out
}

/// Colored, {C} and {S} symbols as `hybrid_masks` masks (bits 0..4, 5, 6).
pub(crate) fn plain_masks(colored: [u32; 5], colorless: u32, snow: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for c in 0..5u8 {
        out.extend(core::iter::repeat_n(1u8 << c, colored[c as usize] as usize));
    }
    out.extend(core::iter::repeat_n(0x20, colorless as usize));
    out.extend(core::iter::repeat_n(0x40, snow as usize));
    out
}

/// A unit of mana as `flexible_fit` matches it: its color (W U B R G C = 0..5; 6: spent as though
/// of any color, 609.4b) and bit 3 if a snow source made it (107.4h).
pub(crate) fn unit_code(color: u8, source: Option<&crate::state::ManaSource>) -> u8 {
    let snow = source.is_some_and(|s| s.supertypes.contains(&tcg_ir::Supertype::Snow));
    color | if snow { 8 } else { 0 }
}

/// Whether a symbol (a `hybrid_masks` mask) may be paid with a unit (`unit_code`).
fn accepts(h: u8, u: u8) -> bool {
    let (color, snow) = (u & 7, u & 8 != 0);
    (snow && h & 0x40 != 0)
        || match color {
            // 609.4b: as though it were mana of any color (or type): any symbol but {S}, which
            // asks where the mana came from.
            6 => h & 0x3f != 0,
            5 => h & 0x20 != 0,
            c => h & (1 << c) != 0,
        }
}

/// 107.4e: whether the mana `units` (`unit_code`s) can each pay a different symbol among
/// `generic` generic mana and the `hybrid` symbols (each {2/c} paid either by one mana of its
/// color or by two of any: every way is tried), and whether they pay all of them.
/// Hall's condition: a set of units fits when, for each set K of their kinds (color, snow), the
/// units of a kind in K are no more than the generic mana plus the symbols some kind of K pays.
pub(crate) fn flexible_fit(units: &[u8], generic: u32, hybrid: &[u8]) -> (bool, bool) {
    let twobrids: Vec<usize> = (0..hybrid.len()).filter(|&i| hybrid[i] & 0x80 != 0).collect();
    let ways = 1u32 << twobrids.len().min(8);
    let mut kinds: Vec<u8> = units.to_vec();
    kinds.sort_unstable();
    kinds.dedup();
    let (mut fits, mut complete) = (false, false);
    for way in 0..ways {
        let mut g = generic;
        let mut masks: Vec<u8> = Vec::new();
        for (i, &h) in hybrid.iter().enumerate() {
            match twobrids.iter().position(|&t| t == i) {
                Some(k) if way & (1 << k) != 0 => g += 2,
                _ => masks.push(h & 0x7f),
            }
        }
        let ok = units.len() as u32 <= g + masks.len() as u32
            && (1u32..1 << kinds.len().min(14)).all(|set| {
                let has = |u: u8| kinds.iter().position(|&k| k == u).is_some_and(|i| set & (1 << i) != 0);
                let n = units.iter().filter(|&&u| has(u)).count() as u32;
                let payable = masks
                    .iter()
                    .filter(|&&m| kinds.iter().enumerate().any(|(i, &k)| set & (1 << i) != 0 && accepts(m, k)))
                    .count() as u32;
                n <= g + payable
            });
        if ok {
            fits = true;
            if units.len() as u32 == g + masks.len() as u32 {
                complete = true;
            }
        }
    }
    (fits, complete)
}

mod abilities;
mod activate;
mod announce;
mod casting;
mod check;
mod mana;
mod pay;
mod permissions;
mod resolve;
mod ways;

use ways::*;

/// 608.2: the keyword action that records an ability's resolution (on its stack object), when a
/// card reads it (`CardDb::ability_resolution_recorded`, `Expr::TimesResolvedThisTurn`).
pub(crate) const ABILITY_RESOLVED: &str = "resolve-ability";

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

/// 605.1a: no targets, could add mana, and its effect doesn't move a card to or from a library
/// (drawing, milling, searching: Selvala's ability isn't a mana ability; it used to be).
pub(crate) fn is_mana_ability(p: &Program) -> bool {
    fn library(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| match s {
            Stmt::Verb(Verb::Draw { .. }) => true,
            Stmt::Verb(Verb::Move { objs, to, .. }) => *to == tcg_ir::ZoneName::Library || names_library(objs),
            Stmt::As { stmt, .. } => library(core::slice::from_ref(stmt)),
            Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => library(body),
            Stmt::If { then, otherwise, .. } => library(then) || library(otherwise),
            _ => false,
        })
    }
    // The objects it moves name a library: a library's cards, or a predicate on one.
    fn names_library(objs: &tcg_ir::Expr) -> bool {
        use tcg_ir::{Expr, Pred, ZoneName::Library};
        struct Names(bool);
        impl tcg_ir::Visitor for Names {
            fn expr(&mut self, e: &Expr) {
                self.0 |= match e {
                    Expr::Objects { zones, .. } => zones.contains(&Library),
                    Expr::TopOfLibrary(..)
                    | Expr::BottomOfLibrary(..)
                    | Expr::LibraryUntil(..)
                    | Expr::LibraryUntilTotal(..) => true,
                    _ => false,
                };
            }
            fn pred(&mut self, p: &Pred) {
                self.0 |= matches!(
                    p,
                    Pred::InZone(Library) | Pred::CastFrom(Library) | Pred::ArrivedThisTurn { from: Some(Library), .. }
                );
            }
        }
        let mut n = Names(false);
        tcg_ir::Visit::visit(objs, &mut n);
        n.0
    }
    if library(&p.body) {
        return false;
    }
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

#[cfg(test)]
mod hybrid_tests {
    use super::flexible_fit;
    const W: u8 = 1;
    const U: u8 = 2;
    const B: u8 = 4;

    /// 107.4e: the units committed to hybrid symbols are matched, in any order.
    #[test]
    fn matching_not_greedy() {
        // {W/U}{W/B}: white first fits (it may pay either), then blue completes it.
        assert_eq!(flexible_fit(&[0], 0, &[W | U, W | B]), (true, false));
        assert_eq!(flexible_fit(&[0, 1], 0, &[W | U, W | B]), (true, true));
        // Two blues can't: {W/B} takes no blue.
        assert!(!flexible_fit(&[1, 1], 0, &[W | U, W | B]).0);
        // Generic takes anything, colorless included.
        assert_eq!(flexible_fit(&[5, 1], 1, &[W | U]), (true, true));
        assert!(!flexible_fit(&[5, 5], 1, &[W | U]).0);
    }

    /// 107.4h: {S} takes only mana from a snow source (bit 3), whichever its color; with colored
    /// symbols matched too, a snow green goes to {S} when a plain green can pay the {G}.
    #[test]
    fn snow() {
        use super::{hybrid_masks, unit_code};
        let g_s = hybrid_masks(&tcg_ir::ManaCost::parse("{G}{S}").unwrap());
        let (green, snow_green) = (4u8, 4u8 | 8);
        assert_eq!(flexible_fit(&[snow_green, green], 0, &g_s), (true, true));
        assert_eq!(flexible_fit(&[green, snow_green], 0, &g_s), (true, true));
        assert!(!flexible_fit(&[green, green], 0, &g_s).0);
        // Snow blue pays {S}, not {G}: the {G} is still owed.
        assert_eq!(flexible_fit(&[1 | 8], 0, &g_s), (true, false));
        assert!(!flexible_fit(&[1 | 8, 1 | 8], 0, &g_s).0);
        // Generic takes anything; a snow source's colorless mana pays {S}.
        assert_eq!(
            flexible_fit(&[5 | 8, 0], 1, &hybrid_masks(&tcg_ir::ManaCost::parse("{1}{S}").unwrap())),
            (true, true)
        );
        assert_eq!(unit_code(4, None), 4);
    }

    /// 107.4e: {2/W} is one white or two of anything.
    #[test]
    fn twobrid() {
        let two_w = 0x80 | W;
        assert_eq!(flexible_fit(&[0], 0, &[two_w]), (true, true));
        assert_eq!(flexible_fit(&[2], 0, &[two_w]), (true, false));
        assert_eq!(flexible_fit(&[2, 5], 0, &[two_w]), (true, true));
        assert!(!flexible_fit(&[2, 5, 0], 0, &[two_w]).0);
    }
}
