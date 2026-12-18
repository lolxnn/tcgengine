//! The walk over the IR: every part of an ability, in written order, children before the node's own
//! hook. One definition, two forms: `Walk` changes what it visits (the normal form, `normal.rs`);
//! `Visit` reads it (what a card says: the kernel's database, the compiler's checks). A question about
//! a card is asked here, of its typed parts, never of its `Debug` text (arch: language.normal.bindings).

use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::prog::*;
use crate::{CardDef, ManaCost};

/// What a pass does at the nodes it cares about; the walk visits everything else.
pub(crate) trait Pass {
    fn bind(&mut self, _b: &mut Bind) {}
    /// A definition a program carries (an emblem's, a face-down permanent's, a replacement's
    /// tokens'): a card of its own (its abilities have their own environments). Not entered by
    /// default.
    fn card(&mut self, _c: &mut CardDef) {}
    /// The definition of the tokens `CreateTokens` makes; by default, as `card`.
    fn token(&mut self, c: &mut CardDef) {
        self.card(c);
    }
    /// After the program's parts.
    fn binds(&mut self, _kinds: &mut Vec<BindKind>) {}
    fn pred(&mut self, _p: &mut Pred) {}
    fn expr(&mut self, _e: &mut Expr) {}
    fn mods(&mut self, _v: &mut Vec<Mod>) {}
    fn modif(&mut self, _m: &mut Mod) {}
    fn target(&mut self, _t: &mut Target) {}
    fn cost_part(&mut self, _p: &mut CostPart) {}
    fn mana(&mut self, _m: &mut ManaSpec) {}
    /// Every mana cost in a program: a cost's, a spec's, an expression's, a predicate's.
    fn mana_cost(&mut self, _m: &mut ManaCost) {}
    /// After the verb's parts.
    fn verb(&mut self, _v: &mut Verb) {}
    /// After the pattern's parts.
    fn pattern(&mut self, _p: &mut EventPattern) {}
    /// After the ability's parts.
    fn ability(&mut self, _a: &mut Ability) {}
}

pub(crate) trait Walk {
    fn walk<P: Pass>(&mut self, p: &mut P);
}

/// What a reader does at the nodes it cares about; the walk visits everything else. The hooks are
/// `Pass`'s, read only.
pub trait Visitor {
    fn bind(&mut self, _b: &Bind) {}
    /// A definition a program carries (an emblem's, a face-down permanent's, a replacement's
    /// tokens'): a card of its own. Not entered by default: `visit_card` enters it.
    fn card(&mut self, _c: &CardDef) {}
    /// The definition of the tokens `CreateTokens` makes; by default, as `card`.
    fn token(&mut self, c: &CardDef) {
        self.card(c);
    }
    /// After the program's parts.
    fn binds(&mut self, _kinds: &[BindKind]) {}
    fn pred(&mut self, _p: &Pred) {}
    fn expr(&mut self, _e: &Expr) {}
    fn mods(&mut self, _v: &[Mod]) {}
    fn modif(&mut self, _m: &Mod) {}
    fn target(&mut self, _t: &Target) {}
    fn cost_part(&mut self, _p: &CostPart) {}
    fn mana(&mut self, _m: &ManaSpec) {}
    /// Every mana cost: a cost's, a spec's, an expression's, a predicate's, and a card's own
    /// (`visit_card`).
    fn mana_cost(&mut self, _m: &ManaCost) {}
    /// After the verb's parts.
    fn verb(&mut self, _v: &Verb) {}
    /// After the pattern's parts.
    fn pattern(&mut self, _p: &EventPattern) {}
    /// After the ability's parts.
    fn ability(&mut self, _a: &Ability) {}
}

/// A part of the IR a `Visitor` reads.
pub trait Visit {
    fn visit<V: Visitor>(&self, v: &mut V);
}

/// A card definition read whole: its mana cost and abilities, and those of its other faces, halves
/// and alternative characteristics (bestow's, with its cost). The definitions its programs carry
/// (tokens, emblems) are the visitor's to enter, from `card` and `token`.
pub fn visit_card<V: Visitor>(c: &CardDef, v: &mut V) {
    if let Some(m) = &c.mana_cost {
        v.mana_cost(m);
    }
    for face in [&c.back, &c.adventure, &c.prototype, &c.prepare].into_iter().flatten() {
        visit_card(face, v);
    }
    if let Some((def, cost)) = &c.bestow {
        visit_card(def, v);
        cost.visit(v);
    }
    for h in &c.halves {
        visit_card(h, v);
    }
    c.abilities.visit(v);
}

/// Whether some expression in `x` is one `f` accepts (the definitions it carries aside: their
/// expressions are their own).
pub fn any_expr<T: Visit + ?Sized>(x: &T, f: impl Fn(&Expr) -> bool) -> bool {
    struct Any<F>(F, bool);
    impl<F: Fn(&Expr) -> bool> Visitor for Any<F> {
        fn expr(&mut self, e: &Expr) {
            self.1 = self.1 || (self.0)(e);
        }
    }
    let mut a = Any(f, false);
    x.visit(&mut a);
    a.1
}

/// Whether some verb in `x` is one `f` accepts.
pub fn any_verb<T: Visit + ?Sized>(x: &T, f: impl Fn(&Verb) -> bool) -> bool {
    struct Any<F>(F, bool);
    impl<F: Fn(&Verb) -> bool> Visitor for Any<F> {
        fn verb(&mut self, v: &Verb) {
            self.1 = self.1 || (self.0)(v);
        }
    }
    let mut a = Any(f, false);
    x.visit(&mut a);
    a.1
}

/// Whether `x` reads a binding (`Expr::Var`): what the program bound as it ran (a target, a cost's
/// result, a chosen value), unknown before it runs.
pub fn reads_binding<T: Visit + ?Sized>(x: &T) -> bool {
    any_expr(x, |e| matches!(e, Expr::Var(_)))
}

impl<T: Walk + Clone> Walk for Arc<T> {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        Arc::make_mut(self).walk(p);
    }
}

impl<T: Visit> Visit for Arc<T> {
    fn visit<V: Visitor>(&self, v: &mut V) {
        (**self).visit(v);
    }
}

/// The walk, once for both forms: `&mut` (`Walk`, `Pass`) and `&` (`Visit`, `Visitor`).
macro_rules! walks {
    ($Walk:ident, $walk:ident, $Pass:ident, $iter:ident $(, $m:ident)?) => {
        impl<T: $Walk> $Walk for Vec<T> {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                for x in self {
                    x.$walk(p);
                }
            }
        }

        impl<T: $Walk> $Walk for Option<T> {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                if let Some(x) = self {
                    x.$walk(p);
                }
            }
        }

        impl<T: $Walk> $Walk for alloc::boxed::Box<T> {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                (**self).$walk(p);
            }
        }

        impl $Walk for Bind {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                p.bind(self);
            }
        }

        impl $Walk for Ability {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Ability::Spell(prog) | Ability::OpeningHand(prog) => prog.$walk(p),
                    Ability::Activated { cost, opts, program } => {
                        cost.$walk(p);
                        opts.cond.$walk(p);
                        program.$walk(p);
                    }
                    Ability::Static { opts, rules } => {
                        opts.cond.$walk(p);
                        opts.ignore.$walk(p);
                        rules.$walk(p);
                    }
                    Ability::AdditionalCost(c) => c.$walk(p),
                    Ability::Hidden(a) => a.$walk(p),
                    Ability::Enchant(pred) => pred.$walk(p),
                    Ability::EnchantPlayer(e) => e.$walk(p),
                    Ability::Triggered { pattern, opts, program } => {
                        pattern.$walk(p);
                        opts.cond.$walk(p);
                        opts.count.$walk(p);
                        opts.total.$walk(p);
                        opts.objects.$walk(p);
                        opts.players.$walk(p);
                        program.$walk(p);
                    }
                    Ability::Keyword(_, args) => args.$walk(p),
                }
                p.ability(self);
            }
        }

        impl $Walk for Program {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                self.header.$walk(p);
                self.body.$walk(p);
                p.binds(&$($m)? self.binds);
            }
        }

        impl $Walk for Header {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                self.targets.$walk(p);
                self.additional_cost.$walk(p);
                self.extra_generic.$walk(p);
                self.mode.$walk(p);
                self.modes_any_if.$walk(p);
                self.modes_all_if.$walk(p);
                self.cond.$walk(p);
                for c in self.mode_costs.$iter().flatten() {
                    c.$walk(p);
                }
            }
        }

        impl $Walk for Target {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                self.bind.$walk(p);
                self.from.$walk(p);
                self.divide.$walk(p);
                self.shares.$walk(p);
                self.other_than.$walk(p);
                if let Some((e, _)) = &$($m)? self.count {
                    e.$walk(p);
                }
                self.whose.$walk(p);
                if let Some((_, e)) = &$($m)? self.total {
                    e.$walk(p);
                }
                self.among.$walk(p);
                p.target(self);
            }
        }

        impl $Walk for Among {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Among::Distinct(e) | Among::Same(e) => e.$walk(p),
                    Among::DifferentNames => {}
                }
            }
        }

        impl $Walk for Cost {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                self.parts.$walk(p);
                if let Some(m) = &$($m)? self.mana {
                    p.mana_cost(m);
                }
            }
        }

        impl $Walk for CostPart {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    CostPart::Sacrifice { bind, from, .. }
                    | CostPart::Discard { bind, from, .. }
                    | CostPart::ExileFrom { bind, from, .. }
                    | CostPart::ReturnToHand { bind, from, .. }
                    | CostPart::ExileX { bind, from }
                    | CostPart::Blight { bind, from, .. }
                    | CostPart::Materials { bind, from, .. }
                    | CostPart::TapUntapped { bind, from, .. } => {
                        bind.$walk(p);
                        from.$walk(p);
                    }
                    CostPart::Behold { from, .. } => from.$walk(p),
                    CostPart::TapPower { bind, from, power } => {
                        bind.$walk(p);
                        from.$walk(p);
                        power.$walk(p);
                    }
                    CostPart::PayEnergy(e)
                    | CostPart::PayLifeExpr(e)
                    | CostPart::GenericMana(e)
                    | CostPart::Mana(e)
                    | CostPart::Waterbend(e)
                    | CostPart::CollectEvidence(e)
                    | CostPart::Given(e) => e.$walk(p),
                    CostPart::RemoveFrom { from, n, .. } => {
                        from.$walk(p);
                        n.$walk(p);
                    }
                    CostPart::OneOf(costs) => costs.$walk(p),
                    CostPart::Tap
                    | CostPart::Exert
                    | CostPart::PayLife(_)
                    | CostPart::Phyrexian(_)
                    | CostPart::Loyalty(_)
                    | CostPart::LoyaltyMinusX
                    | CostPart::RemoveCounters { .. }
                    | CostPart::Mill(_) => {}
                }
                p.cost_part(self);
            }
        }

        impl $Walk for EventPattern {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                self.object.$walk(p);
                self.object_pred.$walk(p);
                self.player.$walk(p);
                self.players.$walk(p);
                self.source.$walk(p);
                self.source_pred.$walk(p);
                self.amount.$walk(p);
                self.phase.$walk(p);
                self.state.$walk(p);
                self.by.$walk(p);
                self.when.$walk(p);
                p.pattern(self);
            }
        }

        impl $Walk for Count {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Count::Exactly(e) | Count::UpTo(e) => e.$walk(p),
                }
            }
        }

        impl $Walk for Duration {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Duration::DuringNextTurnOf(e) | Duration::ThroughNextUntapOf(e) | Duration::While(e) => e.$walk(p),
                    Duration::EndOfTurn
                    | Duration::Forever
                    | Duration::NextTime { .. }
                    | Duration::UntilYourNextTurn
                    | Duration::ThroughYourNextTurn
                    | Duration::UntilYourNextEndStep
                    | Duration::UntilControlLost => {}
                }
            }
        }

        impl $Walk for Stmt {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Stmt::Let { bind, expr } => {
                        bind.$walk(p);
                        expr.$walk(p);
                    }
                    Stmt::As { bind, stmt } => {
                        bind.$walk(p);
                        stmt.$walk(p);
                    }
                    Stmt::Choose { bind, from, by, count, total, among, .. } => {
                        bind.$walk(p);
                        from.$walk(p);
                        by.$walk(p);
                        count.$walk(p);
                        if let Some((_, e)) = total {
                            e.$walk(p);
                        }
                        among.$walk(p);
                    }
                    Stmt::May { by, body } => {
                        by.$walk(p);
                        body.$walk(p);
                    }
                    Stmt::If { cond, then, otherwise } => {
                        cond.$walk(p);
                        then.$walk(p);
                        otherwise.$walk(p);
                    }
                    Stmt::ForEach { bind, over, body } => {
                        bind.$walk(p);
                        over.$walk(p);
                        body.$walk(p);
                    }
                    Stmt::Yield(e) | Stmt::Remember(e) => e.$walk(p),
                    Stmt::DidOnce => {}
                    Stmt::Together(body) => body.$walk(p),
                    Stmt::Pay { cost, by, .. } => {
                        cost.$walk(p);
                        by.$walk(p);
                    }
                    Stmt::ChooseValue { bind, by, of, .. } => {
                        bind.$walk(p);
                        by.$walk(p);
                        of.$walk(p);
                    }
                    Stmt::Delayed { pattern, program, .. } => {
                        pattern.$walk(p);
                        program.$walk(p);
                    }
                    Stmt::Reflexive { program } => program.$walk(p),
                    Stmt::ChooseNumber { bind, by, max, counters, .. } => {
                        bind.$walk(p);
                        by.$walk(p);
                        max.$walk(p);
                        if let Some(c) = counters {
                            c.0.$walk(p);
                            c.1.$walk(p);
                        }
                    }
                    Stmt::ChooseRandom { bind, from, count } => {
                        bind.$walk(p);
                        from.$walk(p);
                        count.$walk(p);
                    }
                    Stmt::CascadeActions { player, exiled } => {
                        player.$walk(p);
                        exiled.$walk(p);
                    }
                    Stmt::ChooseRandomPlayer { bind, from } => {
                        bind.$walk(p);
                        from.$walk(p);
                    }
                    Stmt::ChoosePlayer { bind, from, by } => {
                        bind.$walk(p);
                        from.$walk(p);
                        by.$walk(p);
                    }
                    Stmt::ChooseNewTargets { spell, by } => {
                        spell.$walk(p);
                        by.$walk(p);
                    }
                    Stmt::RecordVote { into, voter, choice, .. } => {
                        into.$walk(p);
                        voter.$walk(p);
                        choice.$walk(p);
                    }
                    Stmt::RevealVotes(into) => into.$walk(p),
                    Stmt::Effect { duration, rules } => {
                        duration.$walk(p);
                        rules.$walk(p);
                    }
                    Stmt::Verb(v) => v.$walk(p),
                }
            }
        }

        impl $Walk for Rule {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Rule::Affect { set, mods } => {
                        set.$walk(p);
                        mods.$walk(p);
                        p.mods(mods);
                    }
                    Rule::CostChange { spells, generic } => {
                        spells.$walk(p);
                        generic.$walk(p);
                    }
                    Rule::CostAdd { spells, cost } => {
                        spells.$walk(p);
                        cost.$walk(p);
                    }
                    Rule::AsYouCascade { exiled, program } => {
                        exiled.$walk(p);
                        program.$walk(p);
                    }
                    Rule::AbilityCostChange { sources, generic, targeting, .. } => {
                        sources.$walk(p);
                        generic.$walk(p);
                        if let Some(t) = targeting {
                            t.$walk(p);
                        }
                    }
                    Rule::Forbid(pattern) => pattern.$walk(p),
                    Rule::Replace { pattern, cond, optional, action, .. } => {
                        pattern.$walk(p);
                        cond.$walk(p);
                        optional.$walk(p);
                        action.$walk(p);
                    }
                    Rule::TriggerMod { pattern, sources, .. } => {
                        pattern.$walk(p);
                        sources.$walk(p);
                    }
                }
            }
        }

        impl $Walk for ReplaceAction {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    ReplaceAction::Modify(changes) => changes.$walk(p),
                    ReplaceAction::Instead(prog) | ReplaceAction::AsEnters(prog) => prog.$walk(p),
                    ReplaceAction::Prevent(e) => e.$walk(p),
                    ReplaceAction::PreventThen(e, prog, bind) => {
                        e.$walk(p);
                        prog.$walk(p);
                        bind.$walk(p);
                    }
                }
            }
        }

        impl $Walk for Change {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Change::Amount(e) | Change::DamageToPlayer(e) | Change::WithCounters(_, e) | Change::Attacks(e) => {
                        e.$walk(p)
                    }
                    Change::PlusTokens(e, def) => {
                        p.card(def);
                        e.$walk(p);
                    }
                    Change::To(..) | Change::Tapped | Change::Attacking | Change::Prepared => {}
                }
            }
        }

        impl $Walk for Mod {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Mod::CopyOf(e, mods) => {
                        e.$walk(p);
                        mods.$walk(p);
                        p.mods(mods);
                    }
                    Mod::CopyEntersWith(_, e, pred) => {
                        e.$walk(p);
                        pred.$walk(p);
                    }
                    Mod::Grant { args, .. } => args.$walk(p),
                    Mod::Control(e)
                    | Mod::AddSubtypeValue(e)
                    | Mod::SetBaseToughness(e)
                    | Mod::SetBasePower(e)
                    | Mod::MaxHandSize(e, _)
                    | Mod::BlockAdditional(e)
                    | Mod::Toxic(e)
                    | Mod::Goaded(e)
                    | Mod::MustAttackOtherThan(e)
                    | Mod::MustBlock(e) => e.$walk(p),
                    Mod::CdaPt(a, b) | Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) => {
                        a.$walk(p);
                        b.$walk(p);
                    }
                    Mod::AddAbility(a) => a.$walk(p),
                    Mod::SpellsHave(pred, a) => {
                        pred.$walk(p);
                        a.$walk(p);
                    }
                    Mod::CantAttackUnless { bind, cond } => {
                        bind.$walk(p);
                        cond.$walk(p);
                    }
                    Mod::AttackTax { player, cost, .. } => {
                        player.$walk(p);
                        cost.$walk(p);
                    }
                    Mod::FlashFor(pred)
                    | Mod::SpendOnlyFrom(pred)
                    | Mod::SpendManaAs { what: pred, .. }
                    | Mod::BlockRestriction(pred)
                    | Mod::CantCast(pred)
                    | Mod::CantCastMore { pred, .. }
                    | Mod::PlayFromTop(pred)
                    | Mod::CanBlockOnly(pred)
                    | Mod::Protection(pred)
                    | Mod::CantBeCounteredBy(pred)
                    | Mod::CantBeTargetedBy(pred)
                    | Mod::HexproofFrom(pred)
                    | Mod::CantPlayLands(pred)
                    | Mod::CantSacrificeForCosts(pred) => pred.$walk(p),
                    Mod::MustAttack(e) => e.$walk(p),
                    Mod::AbilitiesOf { from, .. } => from.$walk(p),
                    Mod::CastFromTop(pred, additional, _) => {
                        pred.$walk(p);
                        additional.$walk(p);
                    }
                    Mod::MayCast { cost, additional, as_spell, .. } => {
                        cost.$walk(p);
                        additional.$walk(p);
                        as_spell.$walk(p);
                    }
                    Mod::MayCastNamed { cost, additional, .. } => {
                        cost.$walk(p);
                        additional.$walk(p);
                    }
                    Mod::OptionalCost { cost, .. } => cost.$walk(p),
                    Mod::AltCost { spells, cost, .. } | Mod::AltCostNamed { spells, cost, .. } => {
                        spells.$walk(p);
                        cost.$walk(p);
                    }
                    Mod::DamageCantBePrevented { source, .. } => source.$walk(p),
                    Mod::GrantOwn(_)
                    | Mod::NoManaCost
                    | Mod::SetTypes(_)
                    | Mod::RemoveTypes(_)
                    | Mod::AddTypes(_)
                    | Mod::RemoveSupertypes(_)
                    | Mod::AddSupertypes(_)
                    | Mod::AllCreatureTypes
                    | Mod::NoCreatureTypes
                    | Mod::SetSubtypes(_)
                    | Mod::AddSubtypes(_)
                    | Mod::SetColors(_)
                    | Mod::AddColors(_)
                    | Mod::LoseAbility(_)
                    | Mod::CantHave(_)
                    | Mod::LoseAllAbilities
                    | Mod::SwitchPt
                    | Mod::CantAttack
                    | Mod::CantAttackDefender
                    | Mod::AssignAsThoughUnblocked
                    | Mod::MayExertAsAttacks
                    | Mod::UntapsDuringOthersUntapSteps
                    | Mod::MayPlay
                    | Mod::MayPlayLand
                    | Mod::MayPlayFree
                    | Mod::AttacksDespiteDefender
                    | Mod::CantHaveCounters(_)
                    | Mod::CantBlock
                    | Mod::CantActivate { .. }
                    | Mod::MinBlockers(_)
                    | Mod::MustBeBlockedByAll
                    | Mod::MustBeBlocked
                    | Mod::NoMaxHandSize
                    | Mod::KeepMana(_)
                    | Mod::Ascends
                    | Mod::LookAtTop
                    | Mod::RevealTop
                    | Mod::LandsFromTop
                    | Mod::CantSearch
                    | Mod::Hexproof
                    | Mod::Indestructible
                    | Mod::Unblockable
                    | Mod::Landwalk(_)
                    | Mod::CantBeRegenerated
                    | Mod::CantBeCountered
                    | Mod::ExtraLandDrops(_)
                    | Mod::RepeatAction(..)
                    | Mod::LifeCantChange
                    | Mod::CantGainLife
                    | Mod::CantPayLifeForCosts
                    | Mod::MustBlockAny
                    | Mod::DamageByToughness
                    | Mod::SkipStep(_)
                    | Mod::ExtraVote { .. }
                    | Mod::ProtectionFromEverything => {}
                }
                p.modif(self);
            }
        }

        impl $Walk for ManaSpec {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    ManaSpec::Identity(e)
                    | ManaSpec::TappedFor(e)
                    | ManaSpec::CouldProduce { of: e, .. }
                    | ManaSpec::ColorsOf(e) => e.$walk(p),
                    ManaSpec::Colors(v) => v.$walk(p),
                    ManaSpec::Exactly(m) => p.mana_cost(m),
                    ManaSpec::OneOf(_) => {}
                }
                p.mana(self);
            }
        }

        impl $Walk for Verb {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Verb::Move { objs, under, attacks, attached_to, with_counters, is, down_as, .. } => {
                        objs.$walk(p);
                        is.$walk(p);
                        if let Some(d) = down_as {
                            p.card(d);
                        }
                        under.$walk(p);
                        attacks.$walk(p);
                        attached_to.$walk(p);
                        if let Some((_, e)) = with_counters {
                            e.$walk(p);
                        }
                    }
                    Verb::Destroy { objs, .. }
                    | Verb::DoubleCounters { objs, .. }
                    | Verb::PutFaceDown { objs, .. }
                    | Verb::TurnFace { objs, .. }
                    | Verb::ExileLinked { objs, .. } => objs.$walk(p),
                    Verb::RemoveDamage(e)
                    | Verb::RemoveFromCombat(e)
                    | Verb::ControlNextTurn(e)
                    | Verb::FlipCoin(e)
                    | Verb::SkipNextCombat(e)
                    | Verb::Reveal(e)
                    | Verb::CopyCard(e)
                    | Verb::PhaseOut(e)
                    | Verb::ExileUntil(e)
                    | Verb::Sacrifice(e)
                    | Verb::Discard(e)
                    | Verb::Counter(e, _)
                    | Verb::WinGame(e)
                    | Verb::LoseGame(e)
                    | Verb::GetCityBlessing(e)
                    | Verb::BecomeMonarch(e)
                    | Verb::ExtraTurn(e)
                    | Verb::Unattach(e)
                    | Verb::Transform(e)
                    | Verb::Shuffle(e)
                    | Verb::Tap(e)
                    | Verb::Untap(e)
                    | Verb::Prepare(e)
                    | Verb::Unprepare(e)
                    | Verb::Plot(e)
                    | Verb::Warp(e)
                    | Verb::Foretell(e)
                    | Verb::UnlockDoor(e, _) => e.$walk(p),
                    Verb::CraftReturn(card, materials) => {
                        card.$walk(p);
                        materials.$walk(p);
                    }
                    Verb::CreateTokens { def, count, under, attacks, pt, .. } => {
                        p.token(def);
                        count.$walk(p);
                        under.$walk(p);
                        attacks.$walk(p);
                        if let Some((a, b)) = pt {
                            a.$walk(p);
                            b.$walk(p);
                        }
                    }
                    Verb::CreateTokensWithCounters { create, amount, .. } => {
                        create.$walk(p);
                        amount.$walk(p);
                    }
                    Verb::CreateEmblem { def, under } => {
                        p.card(def);
                        under.$walk(p);
                    }
                    Verb::CreateTokenCopy { of, count, under, except, attacks, .. } => {
                        of.$walk(p);
                        count.$walk(p);
                        under.$walk(p);
                        except.$walk(p);
                        p.mods(except);
                        attacks.$walk(p);
                    }
                    Verb::PutCounters { objs, n, by, .. } => {
                        objs.$walk(p);
                        n.$walk(p);
                        by.$walk(p);
                    }
                    Verb::MoveCounters { from, to, n, kind_index, .. } => {
                        from.$walk(p);
                        to.$walk(p);
                        n.$walk(p);
                        kind_index.$walk(p);
                    }
                    Verb::AddCounterOfEachKind(a, b) => {
                        a.$walk(p);
                        b.$walk(p);
                    }
                    Verb::PutCountersOf { of, onto } => {
                        of.$walk(p);
                        onto.$walk(p);
                    }
                    Verb::RollDie(a, b) | Verb::Pair(a, b) => {
                        a.$walk(p);
                        b.$walk(p);
                    }
                    Verb::LookAt { who, objs } => {
                        who.$walk(p);
                        objs.$walk(p);
                    }
                    Verb::PlayFree(e, pred) => {
                        e.$walk(p);
                        pred.$walk(p);
                    }
                    Verb::CastPaying(e, cost, pred) => {
                        e.$walk(p);
                        cost.$walk(p);
                        pred.$walk(p);
                    }
                    Verb::CopySpell { spell, by } => {
                        spell.$walk(p);
                        by.$walk(p);
                    }
                    Verb::Retarget { spell, to, .. } => {
                        spell.$walk(p);
                        to.$walk(p);
                    }
                    Verb::RemoveCounters { objs, n, .. } => {
                        objs.$walk(p);
                        n.$walk(p);
                    }
                    Verb::Draw { who, n } | Verb::GainLife { who, n } | Verb::LoseLife { who, n } => {
                        who.$walk(p);
                        n.$walk(p);
                    }
                    Verb::Damage { source, amount, to, .. } => {
                        source.$walk(p);
                        amount.$walk(p);
                        to.$walk(p);
                    }
                    Verb::Attach { what, to } | Verb::Encode { card: what, on: to } => {
                        what.$walk(p);
                        to.$walk(p);
                    }
                    Verb::AddMana { who, mana, times, only, rider, until: _, when_spent } => {
                        who.$walk(p);
                        mana.$walk(p);
                        times.$walk(p);
                        only.$walk(p);
                        if let Some((pred, mods)) = rider {
                            pred.$walk(p);
                            mods.$walk(p);
                            p.mods(mods);
                        }
                        if let Some(w) = when_spent {
                            w.spells.$walk(p);
                            w.spell.$walk(p);
                            w.program.$walk(p);
                        }
                    }
                    Verb::BecomeSaddled(e, by) => {
                        e.$walk(p);
                        by.$walk(p);
                    }
                    Verb::Designate(e, _, v) => {
                        e.$walk(p);
                        v.$walk(p);
                    }
                    Verb::KeywordAction(e, _, by, with) => {
                        e.$walk(p);
                        by.$walk(p);
                        with.$walk(p);
                    }
                    Verb::EnterWithCounters(_, n) => n.$walk(p),
                    Verb::EndTurn | Verb::AddPhases(_) | Verb::EnterTapped | Verb::BecomeDayNight(_) => {}
                }
                p.verb(self);
            }
        }

        impl $Walk for Pred {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Pred::ControlSinceLastUpkeep(e)
                    | Pred::ControlledBy(e)
                    | Pred::AttachedTo(e)
                    | Pred::OwnedBy(e)
                    | Pred::Is(e)
                    | Pred::SameNameAs(e)
                    | Pred::Power(_, e)
                    | Pred::Toughness(_, e)
                    | Pred::ManaValue(_, e)
                    | Pred::ColorIs(e)
                    | Pred::Named(e)
                    | Pred::SubtypeValue(e)
                    | Pred::TypeValue(e)
                    | Pred::DealtDamageBy(e)
                    | Pred::SharesColorWith(e)
                    | Pred::SharesTypeWith(e)
                    | Pred::SharesCreatureTypeWith(e)
                    | Pred::CouldTarget(e)
                    | Pred::Counters(_, _, e)
                    | Pred::AttackingPlayers(e)
                    | Pred::BlockingAny(e)
                    | Pred::BlockedBy(e)
                    | Pred::TargetsPlayer(e)
                    | Pred::Param(e) => e.$walk(p),
                    Pred::Targets(q) | Pred::TargetsOnly(q) | Pred::Not(q) | Pred::AsSpell(q) => q.$walk(p),
                    Pred::And(v) | Pred::Or(v) => v.$walk(p),
                    Pred::Any
                    | Pred::Type(_)
                    | Pred::Supertype(_)
                    | Pred::Subtype(_)
                    | Pred::Token
                    | Pred::Transformed
                    | Pred::Prepared
                    | Pred::CastFrom(_)
                    | Pred::Paired
                    | Pred::Saddled
                    | Pred::Plotted
                    | Pred::Warped
                    | Pred::Designated(_)
                    | Pred::Foretold
                    | Pred::CastVia(_)
                    | Pred::Tapped
                    | Pred::Untapped
                    | Pred::FaceDown
                    | Pred::PhyrexianMana
                    | Pred::Other
                    | Pred::Has(_)
                    | Pred::Color(_)
                    | Pred::ColorCount(..)
                    | Pred::DrawnThisTurn
                    | Pred::NameIs(_)
                    | Pred::DamagedThisTurn
                    | Pred::InZone(_)
                    | Pred::Spell
                    | Pred::Enchanted
                    | Pred::Unblocked
                    | Pred::Modified
                    | Pred::Attacking
                    | Pred::Blocking
                    | Pred::Equipped
                    | Pred::ManaValueEven(_)
                    | Pred::XInManaCost
                    | Pred::Commander
                    | Pred::ArrivedThisTurn { .. } => {}
                    Pred::ManaCostIs(m) => p.mana_cost(m),
                }
                p.pred(self);
            }
        }

        impl $Walk for Expr {
            fn $walk<P: $Pass>(&$($m)? self, p: &mut P) {
                match self {
                    Expr::PredLit(q) | Expr::StackAbilities(_, q) => q.$walk(p),
                    Expr::CostLit(c) => c.$walk(p),
                    Expr::CommandersOf(e)
                    | Expr::CommanderCasts(e)
                    | Expr::PlayersFrom(e)
                    | Expr::Opponents(e)
                    | Expr::ControllerOf(e)
                    | Expr::OwnerOf(e)
                    | Expr::LifeCanChange(e)
                    | Expr::Count(e)
                    | Expr::Power(e)
                    | Expr::Toughness(e)
                    | Expr::ManaValue(e)
                    | Expr::Life(e)
                    | Expr::Exists(e)
                    | Expr::Not(e)
                    | Expr::HasCityBlessing(e)
                    | Expr::ColorsSpent(e)
                    | Expr::ActionTimes(e, _)
                    | Expr::AttackedThisCombat(e)
                    | Expr::PaidWith(e)
                    | Expr::UsedToCraft(e)
                    | Expr::VotesCast(e, _)
                    | Expr::MostVoted(e)
                    | Expr::CostOpponent(e, _)
                    | Expr::TimesPaid(e, _)
                    | Expr::RememberedObjects(e)
                    | Expr::IsMonarch(e)
                    | Expr::ManaCostOf(e)
                    | Expr::CanSearch(e)
                    | Expr::DefendingPlayerOf(e)
                    | Expr::AttackTarget(e)
                    | Expr::ManaPotential(e)
                    | Expr::DealtDamageThisTurn(e)
                    | Expr::LifeThisTurn(e, _)
                    | Expr::PartySize(e)
                    | Expr::Devotion(e, _)
                    | Expr::CardTypesAmong(e)
                    | Expr::NamesAmong(e)
                    | Expr::CounterKinds(e)
                    | Expr::Emblems(e, _)
                    | Expr::DesignationValue(e, _)
                    | Expr::ColorsAmong(e)
                    | Expr::Counters(e, _)
                    | Expr::PairedWith(e)
                    | Expr::EncodedOn(e)
                    | Expr::Saddlers(e)
                    | Expr::UnlockedDoors(e)
                    | Expr::CastBefore(e)
                    | Expr::ExcessDamage(e)
                    | Expr::StartingLife(e)
                    | Expr::NewObject(e) => e.$walk(p),
                    Expr::TopOfLibrary(a, b)
                    | Expr::LifeCanBecome(a, b)
                    | Expr::BottomOfLibrary(a, b)
                    | Expr::Add(a, b)
                    | Expr::Sub(a, b)
                    | Expr::Mul(a, b)
                    | Expr::Div(a, b)
                    | Expr::Compare(_, a, b)
                    | Expr::CountersOfKind(a, b)
                    | Expr::LibraryUntilTotal(a, b)
                    | Expr::PlayersExcept(a, b)
                    | Expr::When(a, b)
                    | Expr::ManaTimes(a, b) => {
                        a.$walk(p);
                        b.$walk(p);
                    }
                    Expr::VotesFor { votes, choice, by } => {
                        votes.$walk(p);
                        if let Some(c) = choice {
                            c.$walk(p);
                        }
                        if let Some(b) = by {
                            b.$walk(p);
                        }
                    }
                    Expr::Var(b) => b.$walk(p),
                    Expr::Objects { owner, pred, .. } => {
                        owner.$walk(p);
                        pred.$walk(p);
                    }
                    Expr::PlayersAmongOr { players, objects } => {
                        players.$walk(p);
                        objects.$walk(p);
                    }
                    Expr::PlayersOrObjects { objects, .. } => objects.$walk(p),
                    Expr::Share { shares, target } => {
                        shares.$walk(p);
                        target.$walk(p);
                    }
                    Expr::And(v) | Expr::Or(v) | Expr::Union(v) => v.$walk(p),
                    Expr::ThisTurn(pat) | Expr::LastTurn(pat) | Expr::ThisGame(pat) => pat.$walk(p),
                    Expr::ThisTurnTotal(pat, e) => {
                        pat.$walk(p);
                        e.$walk(p);
                    }
                    Expr::LibraryUntil(e, pred) | Expr::Holds(e, pred) | Expr::Was(e, pred) => {
                        e.$walk(p);
                        pred.$walk(p);
                    }
                    Expr::ManaSpent(e, _, pred) => {
                        e.$walk(p);
                        pred.$walk(p);
                    }
                    Expr::SomePlayer { bind, over, cond: value }
                    | Expr::MaxOver { bind, over, value }
                    | Expr::SumOver { bind, over, value } => {
                        bind.$walk(p);
                        over.$walk(p);
                        value.$walk(p);
                    }
                    Expr::Int(_)
                    | Expr::Bool(_)
                    | Expr::This
                    | Expr::You
                    | Expr::Players
                    | Expr::It
                    | Expr::X
                    | Expr::ActivePlayer
                    | Expr::YourTurn
                    | Expr::TimesKicked
                    | Expr::TimesResolvedThisTurn
                    | Expr::Kicked
                    | Expr::IsDayNight(_)
                    | Expr::During(_)
                    | Expr::DefendingPlayer
                    | Expr::DefendingPlayers
                    | Expr::Chosen
                    | Expr::Enchanted
                    | Expr::EnchantedPlayer
                    | Expr::Linked => {}
                    Expr::Mana(m) => p.mana_cost(m),
                }
                p.expr(self);
            }
        }
    };
}

walks!(Walk, walk, Pass, iter_mut, mut);
walks!(Visit, visit, Visitor, iter);
