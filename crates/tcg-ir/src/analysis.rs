//! Read-set and listener analysis (§5.2, §10.5): a simple abstract interpretation over selectors
//! and quantities. Front-ends call [`finalize`] before handing a `CardSet` to the engine, and the
//! engine re-runs it to verify the attached `EffectInfo` (the IR is the contract).

use crate::card::*;
use crate::fields::{EventKind, EventKindSet, FieldSet};

pub fn selector_reads(s: &Selector) -> FieldSet {
    match s {
        Selector::Anything => FieldSet::EMPTY,
        Selector::Player => FieldSet::PLAYERS,
        Selector::Permanent => FieldSet::ZONES,
        Selector::Spell => FieldSet::ZONES | FieldSet::STACK,
        Selector::Type(_) => FieldSet::TYPES,
        Selector::ControlledBy(p) => FieldSet::CONTROL | player_reads(p),
        Selector::Is(p) => FieldSet::PLAYERS | player_reads(p),
        Selector::Color(_) => FieldSet::TYPES,
        Selector::Keyword(_) => FieldSet::ABILITIES,
        Selector::Tapped => FieldSet::TAPPED,
        Selector::Subtype(_) => FieldSet::TYPES,
        Selector::Not(x) => selector_reads(x),
        Selector::And(v) | Selector::Or(v) => v.iter().fold(FieldSet::EMPTY, |a, x| a | selector_reads(x)),
    }
}

fn player_reads(p: &PlayerRef) -> FieldSet {
    match p {
        PlayerRef::You | PlayerRef::Target(_) => FieldSet::EMPTY,
        PlayerRef::ControllerOf(_) => FieldSet::CONTROL,
        PlayerRef::OwnerOf(_) => FieldSet::EMPTY,
    }
}

fn quantity_reads(q: &Quantity) -> FieldSet {
    match q {
        Quantity::Const(_) | Quantity::X => FieldSet::EMPTY,
        Quantity::Count(s) => selector_reads(s) | FieldSet::ZONES,
    }
}

fn action_reads(a: &Action) -> FieldSet {
    match a {
        Action::DealDamage { amount, .. } => quantity_reads(amount),
        Action::Counter { .. } | Action::Destroy { .. } | Action::Native(_) => FieldSet::EMPTY,
        Action::Draw { who, n } | Action::GainLife { who, n } | Action::LoseLife { who, n } => {
            player_reads(who) | quantity_reads(n)
        }
        Action::AddMana { .. }
        | Action::AddManaOneOf { .. }
        | Action::PumpUntilEndOfTurn { .. }
        | Action::GrantUntilEndOfTurn { .. }
        | Action::Tap { .. }
        | Action::Untap { .. }
        | Action::ReturnToHand { .. }
        | Action::Exile { .. }
        | Action::Regenerate { .. }
        | Action::CantBeRegenerated { .. } => FieldSet::EMPTY,
        Action::Mill { who, n } => player_reads(who) | quantity_reads(n),
        Action::CreateTokens { n, .. } => quantity_reads(n),
    }
}

fn stmts_reads(body: &[Stmt]) -> FieldSet {
    let mut r = FieldSet::EMPTY;
    for s in body {
        r |= match s {
            Stmt::Act(a) => action_reads(a),
            Stmt::If { cond: Cond::Compare { a, b, .. }, then, otherwise } => {
                quantity_reads(a) | quantity_reads(b) | stmts_reads(then) | stmts_reads(otherwise)
            }
            Stmt::ForEach { over, body } => selector_reads(over) | FieldSet::ZONES | stmts_reads(body),
            Stmt::Choose { options } => options.iter().fold(FieldSet::EMPTY, |a, o| a | stmts_reads(o)),
        };
    }
    r
}

pub fn effect_info(e: &Effect, listens: EventKindSet) -> EffectInfo {
    let mut reads = stmts_reads(&e.body);
    for t in &e.targets {
        reads |= selector_reads(&t.selector);
    }
    if let Some(m) = &e.modes {
        for mode in &m.modes {
            reads |= stmts_reads(mode);
        }
    }
    EffectInfo { reads, listens }
}

fn trigger_listens(t: &TriggerSpec) -> EventKindSet {
    match t {
        TriggerSpec::ThisEnters | TriggerSpec::ThisDies => EventKindSet::EMPTY.with(EventKind::ZoneChanged),
        TriggerSpec::Whenever { event, .. } => EventKindSet::EMPTY.with(*event),
    }
}

/// Compute the `EffectInfo` an ability should carry.
pub fn ability_with_info(a: &AbilityDef) -> AbilityDef {
    let mut a = a.clone();
    match &mut a {
        AbilityDef::Keyword(_) => {}
        AbilityDef::Spell(e) | AbilityDef::Activated { effect: e, .. } => {
            e.info = effect_info(e, EventKindSet::EMPTY);
        }
        AbilityDef::Triggered { trigger, effect, .. } => {
            effect.info = effect_info(effect, trigger_listens(trigger));
        }
        AbilityDef::Static(StaticSpec::Continuous { affected, info, .. }) => {
            *info = EffectInfo { reads: selector_reads(affected) | FieldSet::ZONES, listens: EventKindSet::EMPTY };
        }
        AbilityDef::Static(StaticSpec::Replacement { event, to, info, .. }) => {
            *info = EffectInfo { reads: selector_reads(to), listens: EventKindSet::EMPTY.with(*event) };
        }
        AbilityDef::Static(StaticSpec::RuleMod(_))
        | AbilityDef::Static(StaticSpec::Restriction(_))
        | AbilityDef::Static(StaticSpec::EntersTapped) => {}
        AbilityDef::Static(StaticSpec::EntersTappedUnless(_)) => {}
    }
    a
}

/// Attach analysis results to every ability of every card.
pub fn finalize(set: &mut CardSet) {
    for card in &mut set.cards {
        for face in &mut card.faces {
            for a in &mut face.abilities {
                *a = ability_with_info(a);
            }
        }
    }
}

/// True if every ability already carries the info analysis would attach.
pub fn verify(set: &CardSet) -> Result<(), (CardId, usize)> {
    for (ci, card) in set.cards.iter().enumerate() {
        for face in &card.faces {
            for (ai, a) in face.abilities.iter().enumerate() {
                if &ability_with_info(a) != a {
                    return Err((CardId(ci as u32), ai));
                }
            }
        }
    }
    Ok(())
}
