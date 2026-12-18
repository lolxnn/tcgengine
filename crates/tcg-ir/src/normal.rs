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

use alloc::vec::Vec;

use crate::CardDef;
use crate::prog::*;
use crate::walk::{Pass, Walk};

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
