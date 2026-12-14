//! The normal form of the IR (master plan, step 3; `docs/reports/2026-12-01-step-3-order-free.md`,
//! "Approved"): two cards whose normal forms are equal mean the same, for comparison and for the
//! derived language version. The kernel never runs it: it runs the IR as compiled.
//!
//! Exactly these normalizations, each proven order-free from the kernel code that reads it:
//! - `Pred::And`/`Or`, `Expr::And`/`Or` sorted (pure all/any);
//! - the lists of type, supertype, subtype and color modifications, `CardDef.colors`,
//!   `ManaSpec::OneOf`/`Colors`, `Target.other_than` and `CostPart::OneOf` sorted (sets, masks, or
//!   the payer's choice, 601.2b);
//! - `Expr::Add`/`Mul` operands ordered; `Compare(op, a, b)` written as `Compare(flip op, b, a)`
//!   when `b` comes first;
//! - a list of modifications (an `affect`, copy and token-copy exceptions, a mana rider) grouped by
//!   layer (613.1: each layer is its own pass, [`Mod::layer`]; modifications of no layer, read after
//!   the layers, last), and inside a layer only runs of modifications that commute with each other
//!   sorted ([`commutes`]); any other keeps its written place (613.6, 608.2c);
//! - bindings renumbered by first use in each ability (its programs share one environment), and
//!   every `Program.binds` permuted to match.
//!
//! Everything else keeps its written order: statements, rules, targets, abilities, unions, zones,
//! cost parts, replacement changes (the report's "Order matters").
//!
//! The order the lists are sorted in is the IR's derived `Ord`, with bindings compared last (a list
//! is sorted first as if every binding were the same, so that renaming doesn't reorder it); not
//! its `Debug` text.

use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::CardDef;
use crate::prog::*;

/// The normal form of a card (its faces, halves and alternative characteristics included).
pub fn card(c: &CardDef) -> CardDef {
    let mut c = c.clone();
    norm_card(&mut c);
    c
}

/// The normal form of one ability, on its own.
pub fn ability(a: &Ability) -> Ability {
    let mut a = a.clone();
    scope(&mut a);
    a
}

fn norm_card(c: &mut CardDef) {
    // 105.1: a color indicator is a set (a bitmask, `tcg-kernel/src/chars/`).
    c.colors.sort();
    for face in [&mut c.back, &mut c.adventure, &mut c.prototype, &mut c.prepare].into_iter().flatten() {
        norm_card(face);
    }
    if let Some((def, cost)) = &mut c.bestow {
        norm_card(def);
        scope(cost);
    }
    for h in &mut c.halves {
        norm_card(h);
    }
    for a in &mut c.abilities {
        scope(a);
    }
}

/// One environment of bindings: sort, renumber, until neither changes anything (renumbering can
/// reorder lists whose items differ only by their bindings; bounded, it settles in one or two).
fn scope<T: Walk + Clone + PartialEq>(x: &mut T) {
    for _ in 0..8 {
        let before = x.clone();
        x.walk(&mut Sort);
        renumber(x);
        if *x == before {
            break;
        }
    }
}

/// 613.1: the layer a modification applies in (`None`: not a layered one: legality, costs and
/// permissions, read after the layers, arch: engine.chars.layers; copy effects' riders).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Layer {
    /// 613.1a
    Copy,
    /// 613.1b
    Control,
    /// 613.1d
    Type,
    /// 613.1e
    Color,
    /// 613.1f
    Ability,
    /// 613.4a
    PtCda,
    /// 613.4b
    PtSet,
    /// 613.4c
    PtModify,
    /// 613.4d
    PtSwitch,
}

/// Layers and sublayers in order (613.1–613.4). There are no text-changing effects (layer 3).
pub const LAYERS: [Layer; 9] = [
    Layer::Copy,
    Layer::Control,
    Layer::Type,
    Layer::Color,
    Layer::Ability,
    Layer::PtCda,
    Layer::PtSet,
    Layer::PtModify,
    Layer::PtSwitch,
];

impl Mod {
    /// 613.1: the layer this modification applies in; `None` for one that isn't layered.
    pub fn layer(&self) -> Option<Layer> {
        Some(match self {
            Mod::CopyOf(..) => Layer::Copy,
            Mod::Control(_) => Layer::Control,
            Mod::SetTypes(_)
            | Mod::RemoveTypes(_)
            | Mod::AddTypes(_)
            | Mod::RemoveSupertypes(_)
            | Mod::AddSupertypes(_)
            | Mod::AllCreatureTypes
            | Mod::NoCreatureTypes
            | Mod::SetSubtypes(_)
            | Mod::AddSubtypes(_)
            | Mod::AddSubtypeValue(_) => Layer::Type,
            Mod::CdaPt(..) => Layer::PtCda,
            Mod::SetColors(_) | Mod::AddColors(_) => Layer::Color,
            Mod::AddAbility(_)
            | Mod::LoseAbility(_)
            | Mod::CantHave(_)
            | Mod::LoseAllAbilities
            | Mod::GrantOwn(_)
            | Mod::Grant { .. }
            | Mod::AbilitiesOf { .. } => Layer::Ability,
            Mod::SetBasePt(..) | Mod::SetBaseToughness(_) | Mod::SetBasePower(_) => Layer::PtSet,
            Mod::ModifyPt(..) => Layer::PtModify,
            Mod::SwitchPt => Layer::PtSwitch,
            _ => return None,
        })
    }
}

/// Modifications of one layer that commute with each other: each adds to a set of types, colors
/// or abilities, or adds to power and toughness. The others (setting, removing, losing, copying,
/// control, base power and toughness) apply in their written order (613.6; a card relies on it:
/// loses all abilities, then gains one, both in layer 6).
pub fn commutes(m: &Mod) -> bool {
    matches!(
        m,
        Mod::AddTypes(_)
            | Mod::AddSupertypes(_)
            | Mod::AddSubtypes(_)
            | Mod::AddSubtypeValue(_)
            | Mod::AddColors(_)
            | Mod::ModifyPt(..)
            | Mod::AddAbility(_)
            | Mod::Grant { .. }
            | Mod::GrantOwn(_)
            | Mod::AbilitiesOf { .. }
    )
}

// ---------------------------------------------------------------------------------------------
// The order of sorted lists.

/// The item with every binding the same (`Bind::NONE` kept): the first sort key.
fn erased<T: Walk + Clone>(x: &T) -> T {
    let mut y = x.clone();
    y.walk(&mut Erase);
    y
}

fn sort_list<T: Walk + Clone + Ord>(v: &mut [T]) {
    if v.len() > 1 {
        v.sort_by_cached_key(|x| (erased(x), x.clone()));
    }
}

fn before<T: Walk + Clone + Ord>(a: &T, b: &T) -> bool {
    (erased(b), b) < (erased(a), a)
}

fn flip(c: Cmp) -> Cmp {
    match c {
        Cmp::Lt => Cmp::Gt,
        Cmp::Le => Cmp::Ge,
        Cmp::Eq => Cmp::Eq,
        Cmp::Ge => Cmp::Le,
        Cmp::Gt => Cmp::Lt,
    }
}

fn norm_mods(v: &mut [Mod]) {
    // Stable: the written order is kept inside a layer.
    v.sort_by_key(|m| m.layer().map_or(LAYERS.len(), |l| l as usize));
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j < v.len() && commutes(&v[j]) && v[j].layer() == v[i].layer() {
            j += 1;
        }
        if j > i {
            sort_list(&mut v[i..j]);
            i = j;
        } else {
            i += 1;
        }
    }
}

/// What a pass does at the nodes it cares about; the walk visits everything else.
trait Pass {
    fn bind(&mut self, _b: &mut Bind) {}
    /// A token's, an emblem's definition: a card of its own (its abilities have their own
    /// environments). Not entered by default.
    fn card(&mut self, _c: &mut CardDef) {}
    /// After the program's parts.
    fn binds(&mut self, _kinds: &mut Vec<BindKind>) {}
    fn pred(&mut self, _p: &mut Pred) {}
    fn expr(&mut self, _e: &mut Expr) {}
    fn mods(&mut self, _v: &mut Vec<Mod>) {}
    fn modif(&mut self, _m: &mut Mod) {}
    fn target(&mut self, _t: &mut Target) {}
    fn cost_part(&mut self, _p: &mut CostPart) {}
    fn mana(&mut self, _m: &mut ManaSpec) {}
    /// After the ability's parts.
    fn ability(&mut self, _a: &mut Ability) {}
}

/// The keywords a card names (`Ability::Keyword`), wherever: its faces, halves and alternative
/// characteristics, abilities it grants, hidden ones, and the tokens and emblems it creates. Sorted,
/// each once. (For the card hash, `stable`: a keyword is identity in the IR, its meaning is the
/// prelude's definition.)
pub fn keywords_named(c: &CardDef) -> Vec<alloc::string::String> {
    struct Names(alloc::collections::BTreeSet<alloc::string::String>);
    fn faces(c: &mut CardDef, p: &mut Names) {
        for face in [&mut c.back, &mut c.adventure, &mut c.prototype, &mut c.prepare].into_iter().flatten() {
            faces(face, p);
        }
        if let Some((def, cost)) = &mut c.bestow {
            faces(def, p);
            cost.walk(p);
        }
        for h in &mut c.halves {
            faces(h, p);
        }
        c.abilities.walk(p);
    }
    impl Pass for Names {
        fn card(&mut self, c: &mut CardDef) {
            faces(c, self);
        }
        fn ability(&mut self, a: &mut Ability) {
            if let Ability::Keyword(k, _) = a {
                self.0.insert(k.clone());
            }
        }
    }
    let mut names = Names(alloc::collections::BTreeSet::new());
    faces(&mut c.clone(), &mut names);
    names.0.into_iter().collect()
}

/// A predicate given as a keyword's argument, with the expressions `value` answers for replaced by
/// their values: it is read later, among the keyword's own bindings ("hexproof from that color").
pub fn with_values(q: &Pred, value: &dyn Fn(&Expr) -> Option<Expr>) -> Pred {
    struct Fix<'a>(&'a dyn Fn(&Expr) -> Option<Expr>);
    impl Pass for Fix<'_> {
        fn expr(&mut self, e: &mut Expr) {
            if let Some(v) = (self.0)(e) {
                *e = v;
            }
        }
    }
    let mut q = q.clone();
    q.walk(&mut Fix(value));
    q
}

/// Whether a predicate has an expression `wanted` holds for, anywhere in it.
pub fn pred_reads(q: &Pred, wanted: &dyn Fn(&Expr) -> bool) -> bool {
    struct Find<'a>(&'a dyn Fn(&Expr) -> bool, bool);
    impl Pass for Find<'_> {
        fn expr(&mut self, e: &mut Expr) {
            self.1 |= (self.0)(e);
        }
    }
    let mut find = Find(wanted, false);
    q.clone().walk(&mut find);
    find.1
}

struct Erase;

impl Pass for Erase {
    fn bind(&mut self, b: &mut Bind) {
        if *b != Bind::NONE {
            *b = Bind(0);
        }
    }
}

struct Sort;

impl Pass for Sort {
    fn card(&mut self, c: &mut CardDef) {
        norm_card(c);
    }
    fn pred(&mut self, p: &mut Pred) {
        if let Pred::And(v) | Pred::Or(v) = p {
            sort_list(v);
        }
    }
    fn expr(&mut self, e: &mut Expr) {
        match e {
            Expr::And(v) | Expr::Or(v) => sort_list(v),
            Expr::Add(a, b) | Expr::Mul(a, b) if before(a, b) => core::mem::swap(a, b),
            Expr::Compare(op, a, b) if before(a, b) => {
                core::mem::swap(a, b);
                *op = flip(*op);
            }
            _ => {}
        }
    }
    fn mods(&mut self, v: &mut Vec<Mod>) {
        norm_mods(v);
    }
    fn modif(&mut self, m: &mut Mod) {
        match m {
            Mod::SetTypes(v) | Mod::RemoveTypes(v) | Mod::AddTypes(v) => v.sort(),
            Mod::RemoveSupertypes(v) | Mod::AddSupertypes(v) => v.sort(),
            Mod::SetSubtypes(v) | Mod::AddSubtypes(v) => v.sort(),
            Mod::SetColors(v) | Mod::AddColors(v) => v.sort(),
            _ => {}
        }
    }
    fn target(&mut self, t: &mut Target) {
        t.other_than.sort();
    }
    fn cost_part(&mut self, p: &mut CostPart) {
        if let CostPart::OneOf(v) = p {
            sort_list(v);
        }
    }
    fn mana(&mut self, m: &mut ManaSpec) {
        match m {
            ManaSpec::OneOf(v) => v.sort(),
            ManaSpec::Colors(v) => sort_list(v),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Renumbering.

/// The bindings in order of first use, and the size of the largest environment.
struct Collect {
    order: Vec<u16>,
    size: usize,
}

impl Pass for Collect {
    fn bind(&mut self, b: &mut Bind) {
        if *b != Bind::NONE && !self.order.contains(&b.0) {
            self.order.push(b.0);
        }
    }
    fn binds(&mut self, kinds: &mut Vec<BindKind>) {
        self.size = self.size.max(kinds.len());
    }
}

struct Apply {
    /// Old slot -> new slot.
    new: Vec<u16>,
    /// New slot -> old slot.
    old: Vec<u16>,
}

impl Pass for Apply {
    fn bind(&mut self, b: &mut Bind) {
        if *b != Bind::NONE {
            *b = Bind(self.new[b.0 as usize]);
        }
    }
    /// A program's slots in the new order. A nested program (delayed, reflexive, a replacement's)
    /// records the environment as it was where it was written, a prefix of the whole: its list
    /// holds its own slots, in the new order.
    fn binds(&mut self, kinds: &mut Vec<BindKind>) {
        let was = core::mem::take(kinds);
        kinds.extend(self.old.iter().filter_map(|&o| was.get(o as usize).copied()));
    }
}

fn renumber<T: Walk>(x: &mut T) {
    let mut c = Collect { order: Vec::new(), size: 0 };
    x.walk(&mut c);
    let size = c.order.iter().map(|&k| k as usize + 1).max().unwrap_or(0).max(c.size);
    let mut old = c.order;
    old.extend((0..size as u16).filter(|k| !old.contains(k)).collect::<Vec<_>>());
    let mut new = alloc::vec![0u16; size];
    for (n, &o) in old.iter().enumerate() {
        new[o as usize] = n as u16;
    }
    x.walk(&mut Apply { new, old });
}

// ---------------------------------------------------------------------------------------------
// The walk: every part of an ability, in written order (children before the node's own hook).

trait Walk {
    fn walk<P: Pass>(&mut self, p: &mut P);
}

impl<T: Walk> Walk for Vec<T> {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        for x in self {
            x.walk(p);
        }
    }
}

impl<T: Walk> Walk for Option<T> {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        if let Some(x) = self {
            x.walk(p);
        }
    }
}

impl<T: Walk> Walk for alloc::boxed::Box<T> {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        (**self).walk(p);
    }
}

impl<T: Walk + Clone> Walk for Arc<T> {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        Arc::make_mut(self).walk(p);
    }
}

impl Walk for Bind {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        p.bind(self);
    }
}

impl Walk for Ability {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Ability::Spell(prog) | Ability::OpeningHand(prog) => prog.walk(p),
            Ability::Activated { cost, opts, program } => {
                cost.walk(p);
                opts.cond.walk(p);
                program.walk(p);
            }
            Ability::Static { opts, rules } => {
                opts.cond.walk(p);
                opts.ignore.walk(p);
                rules.walk(p);
            }
            Ability::AdditionalCost(c) => c.walk(p),
            Ability::Hidden(a) => a.walk(p),
            Ability::Enchant(pred) => pred.walk(p),
            Ability::EnchantPlayer(e) => e.walk(p),
            Ability::Triggered { pattern, opts, program } => {
                pattern.walk(p);
                opts.cond.walk(p);
                opts.count.walk(p);
                opts.total.walk(p);
                opts.objects.walk(p);
                opts.players.walk(p);
                program.walk(p);
            }
            Ability::Keyword(_, args) => args.walk(p),
        }
        p.ability(self);
    }
}

impl Walk for Program {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        self.header.walk(p);
        self.body.walk(p);
        p.binds(&mut self.binds);
    }
}

impl Walk for Header {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        self.targets.walk(p);
        self.additional_cost.walk(p);
        self.extra_generic.walk(p);
        self.mode.walk(p);
        self.modes_any_if.walk(p);
        self.modes_all_if.walk(p);
        self.cond.walk(p);
        for c in self.mode_costs.iter_mut().flatten() {
            c.walk(p);
        }
    }
}

impl Walk for Target {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        self.bind.walk(p);
        self.from.walk(p);
        self.divide.walk(p);
        self.shares.walk(p);
        self.other_than.walk(p);
        if let Some((e, _)) = &mut self.count {
            e.walk(p);
        }
        self.whose.walk(p);
        if let Some((_, e)) = &mut self.total {
            e.walk(p);
        }
        self.among.walk(p);
        p.target(self);
    }
}

impl Walk for Among {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Among::Distinct(e) | Among::Same(e) => e.walk(p),
            Among::DifferentNames => {}
        }
    }
}

impl Walk for Cost {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        self.parts.walk(p);
    }
}

impl Walk for CostPart {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            CostPart::Sacrifice { bind, from, .. }
            | CostPart::Discard { bind, from, .. }
            | CostPart::ExileFrom { bind, from, .. }
            | CostPart::ReturnToHand { bind, from, .. }
            | CostPart::ExileX { bind, from }
            | CostPart::Blight { bind, from, .. }
            | CostPart::Materials { bind, from, .. }
            | CostPart::TapUntapped { bind, from, .. } => {
                bind.walk(p);
                from.walk(p);
            }
            CostPart::Behold { from, .. } => from.walk(p),
            CostPart::TapPower { bind, from, power } => {
                bind.walk(p);
                from.walk(p);
                power.walk(p);
            }
            CostPart::PayEnergy(e)
            | CostPart::PayLifeExpr(e)
            | CostPart::GenericMana(e)
            | CostPart::Mana(e)
            | CostPart::Waterbend(e)
            | CostPart::CollectEvidence(e)
            | CostPart::Given(e) => e.walk(p),
            CostPart::RemoveFrom { from, n, .. } => {
                from.walk(p);
                n.walk(p);
            }
            CostPart::OneOf(costs) => costs.walk(p),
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

impl Walk for EventPattern {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        self.object.walk(p);
        self.object_pred.walk(p);
        self.player.walk(p);
        self.players.walk(p);
        self.source.walk(p);
        self.source_pred.walk(p);
        self.amount.walk(p);
        self.phase.walk(p);
        self.state.walk(p);
        self.by.walk(p);
        self.when.walk(p);
    }
}

impl Walk for Count {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Count::Exactly(e) | Count::UpTo(e) => e.walk(p),
        }
    }
}

impl Walk for Duration {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Duration::DuringNextTurnOf(e) | Duration::ThroughNextUntapOf(e) | Duration::While(e) => e.walk(p),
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

impl Walk for Stmt {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Stmt::Let { bind, expr } => {
                bind.walk(p);
                expr.walk(p);
            }
            Stmt::As { bind, stmt } => {
                bind.walk(p);
                stmt.walk(p);
            }
            Stmt::Choose { bind, from, by, count, total, among, .. } => {
                bind.walk(p);
                from.walk(p);
                by.walk(p);
                count.walk(p);
                if let Some((_, e)) = total {
                    e.walk(p);
                }
                among.walk(p);
            }
            Stmt::May { by, body } => {
                by.walk(p);
                body.walk(p);
            }
            Stmt::If { cond, then, otherwise } => {
                cond.walk(p);
                then.walk(p);
                otherwise.walk(p);
            }
            Stmt::ForEach { bind, over, body } => {
                bind.walk(p);
                over.walk(p);
                body.walk(p);
            }
            Stmt::Yield(e) | Stmt::Remember(e) => e.walk(p),
            Stmt::DidOnce => {}
            Stmt::Together(body) => body.walk(p),
            Stmt::Pay { cost, by, .. } => {
                cost.walk(p);
                by.walk(p);
            }
            Stmt::ChooseValue { bind, by, of, .. } => {
                bind.walk(p);
                by.walk(p);
                of.walk(p);
            }
            Stmt::Delayed { pattern, program, .. } => {
                pattern.walk(p);
                program.walk(p);
            }
            Stmt::Reflexive { program } => program.walk(p),
            Stmt::ChooseNumber { bind, by, max, counters, .. } => {
                bind.walk(p);
                by.walk(p);
                max.walk(p);
                if let Some(c) = counters {
                    c.0.walk(p);
                    c.1.walk(p);
                }
            }
            Stmt::ChooseRandom { bind, from, count } => {
                bind.walk(p);
                from.walk(p);
                count.walk(p);
            }
            Stmt::CascadeActions { player, exiled } => {
                player.walk(p);
                exiled.walk(p);
            }
            Stmt::ChooseRandomPlayer { bind, from } => {
                bind.walk(p);
                from.walk(p);
            }
            Stmt::ChoosePlayer { bind, from, by } => {
                bind.walk(p);
                from.walk(p);
                by.walk(p);
            }
            Stmt::ChooseNewTargets { spell, by } => {
                spell.walk(p);
                by.walk(p);
            }
            Stmt::RecordVote { into, voter, choice, .. } => {
                into.walk(p);
                voter.walk(p);
                choice.walk(p);
            }
            Stmt::RevealVotes(into) => into.walk(p),
            Stmt::Effect { duration, rules } => {
                duration.walk(p);
                rules.walk(p);
            }
            Stmt::Verb(v) => v.walk(p),
        }
    }
}

impl Walk for Rule {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Rule::Affect { set, mods } => {
                set.walk(p);
                mods.walk(p);
                p.mods(mods);
            }
            Rule::CostChange { spells, generic } => {
                spells.walk(p);
                generic.walk(p);
            }
            Rule::CostAdd { spells, cost } => {
                spells.walk(p);
                cost.walk(p);
            }
            Rule::AsYouCascade { exiled, program } => {
                exiled.walk(p);
                program.walk(p);
            }
            Rule::AbilityCostChange { sources, generic, targeting, .. } => {
                sources.walk(p);
                generic.walk(p);
                if let Some(t) = targeting {
                    t.walk(p);
                }
            }
            Rule::Forbid(pattern) => pattern.walk(p),
            Rule::Replace { pattern, cond, optional, action, .. } => {
                pattern.walk(p);
                cond.walk(p);
                optional.walk(p);
                action.walk(p);
            }
            Rule::TriggerMod { pattern, sources, .. } => {
                pattern.walk(p);
                sources.walk(p);
            }
        }
    }
}

impl Walk for ReplaceAction {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            ReplaceAction::Modify(changes) => changes.walk(p),
            ReplaceAction::Instead(prog) | ReplaceAction::AsEnters(prog) => prog.walk(p),
            ReplaceAction::Prevent(e) => e.walk(p),
            ReplaceAction::PreventThen(e, prog, bind) => {
                e.walk(p);
                prog.walk(p);
                bind.walk(p);
            }
        }
    }
}

impl Walk for Change {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Change::Amount(e) | Change::DamageToPlayer(e) | Change::WithCounters(_, e) | Change::Attacks(e) => {
                e.walk(p)
            }
            Change::PlusTokens(e, def) => {
                p.card(def);
                e.walk(p);
            }
            Change::To(..) | Change::Tapped | Change::Attacking | Change::Prepared => {}
        }
    }
}

impl Walk for Mod {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Mod::CopyOf(e, mods) => {
                e.walk(p);
                mods.walk(p);
                p.mods(mods);
            }
            Mod::CopyEntersWith(_, e, pred) => {
                e.walk(p);
                pred.walk(p);
            }
            Mod::Grant { args, .. } => args.walk(p),
            Mod::Control(e)
            | Mod::AddSubtypeValue(e)
            | Mod::SetBaseToughness(e)
            | Mod::SetBasePower(e)
            | Mod::MaxHandSize(e, _)
            | Mod::BlockAdditional(e)
            | Mod::Toxic(e)
            | Mod::Goaded(e)
            | Mod::MustAttackOtherThan(e)
            | Mod::MustBlock(e) => e.walk(p),
            Mod::CdaPt(a, b) | Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) => {
                a.walk(p);
                b.walk(p);
            }
            Mod::AddAbility(a) => a.walk(p),
            Mod::SpellsHave(pred, a) => {
                pred.walk(p);
                a.walk(p);
            }
            Mod::CantAttackUnless { bind, cond } => {
                bind.walk(p);
                cond.walk(p);
            }
            Mod::AttackTax { player, cost, .. } => {
                player.walk(p);
                cost.walk(p);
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
            | Mod::CantSacrificeForCosts(pred) => pred.walk(p),
            Mod::MustAttack(e) => e.walk(p),
            Mod::AbilitiesOf { from, .. } => from.walk(p),
            Mod::CastFromTop(pred, additional, _) => {
                pred.walk(p);
                additional.walk(p);
            }
            Mod::MayCast { cost, additional, as_spell, .. } => {
                cost.walk(p);
                additional.walk(p);
                as_spell.walk(p);
            }
            Mod::MayCastNamed { cost, additional, .. } => {
                cost.walk(p);
                additional.walk(p);
            }
            Mod::OptionalCost { cost, .. } => cost.walk(p),
            Mod::AltCost { spells, cost, .. } | Mod::AltCostNamed { spells, cost, .. } => {
                spells.walk(p);
                cost.walk(p);
            }
            Mod::DamageCantBePrevented { source, .. } => source.walk(p),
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

impl Walk for ManaSpec {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            ManaSpec::Identity(e)
            | ManaSpec::TappedFor(e)
            | ManaSpec::CouldProduce { of: e, .. }
            | ManaSpec::ColorsOf(e) => e.walk(p),
            ManaSpec::Colors(v) => v.walk(p),
            ManaSpec::Exactly(_) | ManaSpec::OneOf(_) => {}
        }
        p.mana(self);
    }
}

impl Walk for Verb {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Verb::Move { objs, under, attacks, attached_to, with_counters, is, down_as, .. } => {
                objs.walk(p);
                is.walk(p);
                if let Some(d) = down_as {
                    p.card(d);
                }
                under.walk(p);
                attacks.walk(p);
                attached_to.walk(p);
                if let Some((_, e)) = with_counters {
                    e.walk(p);
                }
            }
            Verb::Destroy { objs, .. }
            | Verb::DoubleCounters { objs, .. }
            | Verb::PutFaceDown { objs, .. }
            | Verb::TurnFace { objs, .. }
            | Verb::ExileLinked { objs, .. } => objs.walk(p),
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
            | Verb::UnlockDoor(e, _) => e.walk(p),
            Verb::CraftReturn(card, materials) => {
                card.walk(p);
                materials.walk(p);
            }
            Verb::CreateTokens { def, count, under, attacks, pt, .. } => {
                p.card(def);
                count.walk(p);
                under.walk(p);
                attacks.walk(p);
                if let Some((a, b)) = pt {
                    a.walk(p);
                    b.walk(p);
                }
            }
            Verb::CreateTokensWithCounters { create, amount, .. } => {
                create.walk(p);
                amount.walk(p);
            }
            Verb::CreateEmblem { def, under } => {
                p.card(def);
                under.walk(p);
            }
            Verb::CreateTokenCopy { of, count, under, except, attacks, .. } => {
                of.walk(p);
                count.walk(p);
                under.walk(p);
                except.walk(p);
                p.mods(except);
                attacks.walk(p);
            }
            Verb::PutCounters { objs, n, by, .. } => {
                objs.walk(p);
                n.walk(p);
                by.walk(p);
            }
            Verb::MoveCounters { from, to, n, kind_index, .. } => {
                from.walk(p);
                to.walk(p);
                n.walk(p);
                kind_index.walk(p);
            }
            Verb::AddCounterOfEachKind(a, b) => {
                a.walk(p);
                b.walk(p);
            }
            Verb::PutCountersOf { of, onto } => {
                of.walk(p);
                onto.walk(p);
            }
            Verb::RollDie(a, b) | Verb::Pair(a, b) => {
                a.walk(p);
                b.walk(p);
            }
            Verb::LookAt { who, objs } => {
                who.walk(p);
                objs.walk(p);
            }
            Verb::PlayFree(e, pred) => {
                e.walk(p);
                pred.walk(p);
            }
            Verb::CastPaying(e, cost, pred) => {
                e.walk(p);
                cost.walk(p);
                pred.walk(p);
            }
            Verb::CopySpell { spell, by } => {
                spell.walk(p);
                by.walk(p);
            }
            Verb::Retarget { spell, to, .. } => {
                spell.walk(p);
                to.walk(p);
            }
            Verb::RemoveCounters { objs, n, .. } => {
                objs.walk(p);
                n.walk(p);
            }
            Verb::Draw { who, n } | Verb::GainLife { who, n } | Verb::LoseLife { who, n } => {
                who.walk(p);
                n.walk(p);
            }
            Verb::Damage { source, amount, to, .. } => {
                source.walk(p);
                amount.walk(p);
                to.walk(p);
            }
            Verb::Attach { what, to } | Verb::Encode { card: what, on: to } => {
                what.walk(p);
                to.walk(p);
            }
            Verb::AddMana { who, mana, times, only, rider, until: _, when_spent } => {
                who.walk(p);
                mana.walk(p);
                times.walk(p);
                only.walk(p);
                if let Some((pred, mods)) = rider {
                    pred.walk(p);
                    mods.walk(p);
                    p.mods(mods);
                }
                if let Some(w) = when_spent {
                    w.spells.walk(p);
                    w.spell.walk(p);
                    w.program.walk(p);
                }
            }
            Verb::BecomeSaddled(e, by) => {
                e.walk(p);
                by.walk(p);
            }
            Verb::Designate(e, _, v) => {
                e.walk(p);
                v.walk(p);
            }
            Verb::KeywordAction(e, _, by, with) => {
                e.walk(p);
                by.walk(p);
                with.walk(p);
            }
            Verb::EnterWithCounters(_, n) => n.walk(p),
            Verb::EndTurn | Verb::AddPhases(_) | Verb::EnterTapped | Verb::BecomeDayNight(_) => {}
        }
    }
}

impl Walk for Pred {
    fn walk<P: Pass>(&mut self, p: &mut P) {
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
            | Pred::Param(e) => e.walk(p),
            Pred::Targets(q) | Pred::TargetsOnly(q) | Pred::Not(q) | Pred::AsSpell(q) => q.walk(p),
            Pred::And(v) | Pred::Or(v) => v.walk(p),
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
            | Pred::ManaCostIs(_)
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
        }
        p.pred(self);
    }
}

impl Walk for Expr {
    fn walk<P: Pass>(&mut self, p: &mut P) {
        match self {
            Expr::PredLit(q) | Expr::StackAbilities(_, q) => q.walk(p),
            Expr::CostLit(c) => c.walk(p),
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
            | Expr::NewObject(e) => e.walk(p),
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
                a.walk(p);
                b.walk(p);
            }
            Expr::VotesFor { votes, choice, by } => {
                votes.walk(p);
                if let Some(c) = choice {
                    c.walk(p);
                }
                if let Some(b) = by {
                    b.walk(p);
                }
            }
            Expr::Var(b) => b.walk(p),
            Expr::Objects { owner, pred, .. } => {
                owner.walk(p);
                pred.walk(p);
            }
            Expr::PlayersAmongOr { players, objects } => {
                players.walk(p);
                objects.walk(p);
            }
            Expr::PlayersOrObjects { objects, .. } => objects.walk(p),
            Expr::Share { shares, target } => {
                shares.walk(p);
                target.walk(p);
            }
            Expr::And(v) | Expr::Or(v) | Expr::Union(v) => v.walk(p),
            Expr::ThisTurn(pat) | Expr::LastTurn(pat) | Expr::ThisGame(pat) => pat.walk(p),
            Expr::ThisTurnTotal(pat, e) => {
                pat.walk(p);
                e.walk(p);
            }
            Expr::LibraryUntil(e, pred) | Expr::Holds(e, pred) | Expr::Was(e, pred) => {
                e.walk(p);
                pred.walk(p);
            }
            Expr::ManaSpent(e, _, pred) => {
                e.walk(p);
                pred.walk(p);
            }
            Expr::SomePlayer { bind, over, cond: value }
            | Expr::MaxOver { bind, over, value }
            | Expr::SumOver { bind, over, value } => {
                bind.walk(p);
                over.walk(p);
                value.walk(p);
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
            | Expr::Mana(_)
            | Expr::During(_)
            | Expr::DefendingPlayer
            | Expr::DefendingPlayers
            | Expr::Chosen
            | Expr::Enchanted
            | Expr::EnchantedPlayer
            | Expr::Linked => {}
        }
        p.expr(self);
    }
}
