//! Costs (118, arch: language.ir.families): mana and the other cost parts.

use super::*;

/// A cost's parts with their bindings set to `Bind::ALT` (see there).
pub fn alt_bound(parts: &[CostPart]) -> Vec<CostPart> {
    let mut out = unbound(parts);
    for p in &mut out {
        match p {
            CostPart::Sacrifice { bind, .. }
            | CostPart::Discard { bind, .. }
            | CostPart::ExileFrom { bind, .. }
            | CostPart::ReturnToHand { bind, .. }
            | CostPart::ExileX { bind, .. }
            | CostPart::TapUntapped { bind, .. }
            | CostPart::TapPower { bind, .. }
            | CostPart::Materials { bind, .. }
            | CostPart::Blight { bind, .. } => *bind = Bind::ALT,
            _ => {}
        }
    }
    out
}
/// A cost's parts with their bindings set to `Bind::NONE` (see there).
pub fn unbound(parts: &[CostPart]) -> Vec<CostPart> {
    parts
        .iter()
        .cloned()
        .map(|mut p| {
            match &mut p {
                CostPart::Sacrifice { bind, .. }
                | CostPart::Discard { bind, .. }
                | CostPart::ExileFrom { bind, .. }
                | CostPart::ReturnToHand { bind, .. }
                | CostPart::ExileX { bind, .. }
                | CostPart::TapUntapped { bind, .. }
                | CostPart::TapPower { bind, .. }
                | CostPart::Materials { bind, .. }
                | CostPart::Blight { bind, .. } => *bind = Bind::NONE,
                _ => {}
            }
            p
        })
        .collect()
}
/// What the parts of a cost bind.
pub fn binds_of(parts: &[CostPart]) -> impl Iterator<Item = Bind> + '_ {
    parts.iter().filter_map(|p| match p {
        CostPart::Sacrifice { bind, .. }
        | CostPart::Discard { bind, .. }
        | CostPart::ExileFrom { bind, .. }
        | CostPart::ReturnToHand { bind, .. }
        | CostPart::ExileX { bind, .. }
        | CostPart::TapUntapped { bind, .. }
        | CostPart::TapPower { bind, .. }
        | CostPart::Materials { bind, .. }
        | CostPart::Blight { bind, .. } => (*bind != Bind::NONE && *bind != Bind::ALT).then_some(*bind),
        _ => None,
    })
}
/// One component of a cost (arch: language.ir.families).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum CostPart {
    /// {T} (107.5)
    Tap,
    /// 701.43a: exert the source ("{T}, Exert this creature:"): it doesn't untap during its
    /// controller's next untap step.
    Exert,
    Sacrifice {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    Discard {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    ExileFrom {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    /// Return permanents to their owner's hand as a cost (ninjutsu: "return an unblocked attacker
    /// you control to hand", 702.49a).
    ReturnToHand {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    /// "Exile X cards from your graveyard" (Harvest Pyre): X is announced as the spell is
    /// cast (601.2b); the part becomes `ExileFrom` with that count when the cost is fixed.
    ExileX {
        bind: Bind,
        from: Expr,
    },
    PayLife(u32),
    /// 107.14: pay N {E}: remove that many energy counters from the paying player; payable only
    /// if they have that many (118.3).
    PayEnergy(Expr),
    /// 119.4: pay an amount of life given by an expression ("pay X life", "life equal to its
    /// mana value"), read as the cost is paid. A literal amount is `PayLife`.
    PayLifeExpr(Expr),
    /// 107.4f: one Phyrexian mana symbol of a color (0..5) still owed: one mana of that color
    /// or 2 life. Not written by cards: a payment makes one per symbol of its mana cost.
    Phyrexian(u8),
    /// 606.4: put (+) or remove (−) loyalty counters on this permanent.
    Loyalty(i32),
    /// 118.3: remove counters of a kind from this permanent.
    RemoveCounters {
        kind: alloc::string::String,
        n: u32,
    },
    /// 118.3: remove N counters, each of the payer's choice, from among permanents of the set (all from the
    /// same one with `one`).
    RemoveFrom {
        from: alloc::boxed::Box<Expr>,
        n: alloc::boxed::Box<Expr>,
        one: bool,
    },
    /// 601.2b: one of these costs, the payer's choice, announced (activation costs only).
    OneOf(Vec<Cost>),
    /// 701.17a: mill N cards (as a cost).
    Mill(u32),
    /// Tap untapped permanents (not {T}: summoning sickness doesn't matter, 302.6).
    TapUntapped {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    /// 702.122a: tap any number of untapped permanents from the set with total power at least
    /// `power` (crew). Not {T}: summoning sickness doesn't matter (302.6).
    TapPower {
        bind: Bind,
        from: Expr,
        power: Expr,
    },
    /// Generic mana chosen during resolution ({X} paid by a resolving ability).
    GenericMana(Expr),
    /// A mana cost given by an expression ("its mana cost", a keyword's cost parameter),
    /// fixed when the total cost is (601.2f).
    Mana(Expr),
    /// A whole cost given by an expression (`Expr::CostLit`, a keyword's cost parameter: "ward—pay
    /// 3 life", 702.21a). The only part of its cost; written from its payer's point of view
    /// (`you` is the player paying). Paid during resolution only (the capability gate refuses it
    /// elsewhere).
    Given(Expr),
    /// 606.4, 107.3: remove X loyalty counters from this permanent ("−X"), X announced as the ability is
    /// activated (602.2b).
    LoyaltyMinusX,
    /// 701.67a, b: "waterbend {N}": its N generic mana is in the cost's mana; this part says how many of
    /// them the payer may pay by tapping an untapped artifact or creature they control instead (`Int`,
    /// or `X` until the announced X is known). Paying a cost with it is waterbending (701.67c).
    Waterbend(Expr),
    /// 701.68a: "blight N" as a cost: put N -1/-1 counters on a creature of `from` (the payer's creatures),
    /// chosen as it's paid (`bind`: the blighted creature, 701.68c); none to choose, it can't be paid
    /// (701.68b). Paying it is blighting (701.68d).
    Blight {
        bind: Bind,
        from: Expr,
        n: u32,
    },
    /// 701.59a: "collect evidence N": exile any number of cards from the payer's graveyard with total mana
    /// value N or greater, chosen as it's paid; unable to, the payer can't choose to (701.59b). Paying it is
    /// collecting evidence (the keyword action `collect-evidence`).
    CollectEvidence(Expr),
    /// 701.4a: "behold a [quality]": reveal a card of `from` from the payer's hand or choose a permanent of
    /// `from` they control (`from` is both), judged as it's chosen (701.4b); `exile`: "and exile it".
    Behold {
        from: Expr,
        exile: bool,
    },
    /// 702.167a: the materials of a craft ability: exile from `from` (permanents the payer controls and/or
    /// cards in their graveyard) at least `min` and at most `max` objects, chosen as it's paid.
    Materials {
        bind: Bind,
        from: Expr,
        min: u32,
        max: u32,
    },
}
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Canon)]
pub struct Cost {
    pub mana: Option<ManaCost>,
    pub parts: Vec<CostPart>,
}
