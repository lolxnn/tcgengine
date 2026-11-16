//! `CardDb`: an immutable, verified, lowered card database (§10.6, §5.8, §11).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use tcg_ir::{
    AbilityDef, Action, Canon, CardId, CardSet, CardType, Hash128, Keyword, Layout, PlayerRef, PtValue, Quantity, Ref,
    Selector, Stmt, Supertype,
};

use crate::chars::{Chars, kw};

/// What the engine implements. Exported so front-ends can check ahead of time (§10.6).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Capabilities {
    /// Build the database even if some cards are unsupported; those cards become unplayable and
    /// game setup rejects decks containing them.
    pub allow_unsupported: bool,
    pub keywords: &'static [&'static str],
    pub actions: &'static [&'static str],
    pub card_types: &'static [&'static str],
}

pub fn capabilities() -> Capabilities {
    Capabilities {
        allow_unsupported: false,
        keywords: &["flying", "reach", "haste", "vigilance", "defender"],
        actions: &[
            "deal damage",
            "counter",
            "draw",
            "destroy",
            "gain life",
            "lose life",
            "gets +P/+T until end of turn",
        ],
        card_types: &["land", "creature", "instant", "sorcery", "enchantment (non-Aura)"],
    }
}

impl Capabilities {
    pub fn allowing_unsupported(mut self) -> Capabilities {
        self.allow_unsupported = true;
        self
    }
}

/// A feature a card uses that the engine does not implement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub feature: String,
    /// The Comprehensive Rules section that governs the feature.
    pub rule: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DbError {
    Unsupported {
        card: String,
        feature: String,
        rule: &'static str,
    },
    /// The read-set/listener info attached by the front-end does not match the engine's analysis.
    AnalysisMismatch {
        card: String,
        ability: u32,
    },
    Malformed {
        card: String,
        reason: String,
    },
    TooManyCards,
}

/// Who a player-directed op refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Who {
    You,
    Target(u16),
    ControllerOf(u16),
    OwnerOf(u16),
}

/// Flat bytecode for a spell's effect body (§5.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    DealDamage {
        amount: u32,
        to: u16,
    },
    Counter {
        what: u16,
    },
    Destroy {
        what: u16,
    },
    Draw {
        who: Who,
        n: u32,
    },
    GainLife {
        who: Who,
        n: u32,
    },
    LoseLife {
        who: Who,
        n: u32,
    },
    /// "gets +P/+T until end of turn" (611.2, layer 7c).
    Pump {
        what: u16,
        power: i32,
        toughness: i32,
    },
}

/// When a supported triggered ability triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum When {
    /// 603.6a: "When this enters"
    Enters,
    /// 603.6c / 700.4: "When this dies" (leaves-the-battlefield trigger; looks back in time, 603.10a)
    Dies,
}

#[derive(Clone, Debug)]
pub(crate) struct TriggerProg {
    pub when: When,
    pub prog: SpellProg,
}

/// A static prevention shield: prevent `n` of each damage event to matching recipients (615).
#[derive(Clone, Debug)]
pub(crate) struct Shield {
    pub to: Selector,
    pub n: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct SpellProg {
    pub targets: Vec<Selector>,
    pub ops: Vec<Op>,
}

#[derive(Clone, Debug)]
pub(crate) struct CardInfo {
    pub unsupported: Option<Unsupported>,
    pub base: Chars,
    pub spell: Option<SpellProg>,
    pub triggers: Vec<TriggerProg>,
    pub shields: Vec<Shield>,
}

#[derive(Default)]
struct Lowered {
    spell: Option<SpellProg>,
    triggers: Vec<TriggerProg>,
    shields: Vec<Shield>,
}

#[derive(Debug)]
pub struct CardDb {
    set: CardSet,
    hash: Hash128,
    info: Vec<CardInfo>,
}

impl CardDb {
    pub fn from_ir(set: CardSet, caps: &Capabilities) -> Result<CardDb, DbError> {
        if u32::try_from(set.cards.len()).is_err() {
            return Err(DbError::TooManyCards);
        }
        if let Err((card, ability)) = tcg_ir::analysis::verify(&set) {
            return Err(DbError::AnalysisMismatch {
                card: set.cards[card.0 as usize].name.clone(),
                ability: ability as u32,
            });
        }
        let mut seen = alloc::collections::BTreeMap::new();
        for card in &set.cards {
            if let Some(id) = &card.oracle_id {
                if !tcg_ir::is_oracle_id(id) {
                    return Err(DbError::Malformed {
                        card: card.name.clone(),
                        reason: format!("bad oracle id {id:?}"),
                    });
                }
                if seen.insert(id.clone(), ()).is_some() {
                    return Err(DbError::Malformed {
                        card: card.name.clone(),
                        reason: format!("duplicate oracle id {id}"),
                    });
                }
            }
        }
        let mut info = Vec::with_capacity(set.cards.len());
        for (i, card) in set.cards.iter().enumerate() {
            let ci = lower(&set, CardId(i as u32))
                .map_err(|reason| DbError::Malformed { card: card.name.clone(), reason })?;
            if let Some(u) = &ci.unsupported
                && !caps.allow_unsupported
            {
                return Err(DbError::Unsupported { card: card.name.clone(), feature: u.feature.clone(), rule: u.rule });
            }
            info.push(ci);
        }
        let hash = set.hash128();
        Ok(CardDb { set, hash, info })
    }

    pub fn hash(&self) -> Hash128 {
        self.hash
    }
    pub fn set(&self) -> &CardSet {
        &self.set
    }
    pub fn len(&self) -> u32 {
        self.info.len() as u32
    }
    pub fn is_empty(&self) -> bool {
        self.info.is_empty()
    }
    pub fn name(&self, c: CardId) -> &str {
        &self.set.cards[c.0 as usize].name
    }
    /// Find by name (invented/test cards). Real cards: use [`CardDb::find_oracle`].
    pub fn find(&self, name: &str) -> Option<CardId> {
        self.set.find(name)
    }
    pub fn find_oracle(&self, oracle_id: &str) -> Option<CardId> {
        self.set.find_oracle(oracle_id)
    }
    /// Why a card is unplayable, if it is.
    pub fn unsupported(&self, c: CardId) -> Option<&Unsupported> {
        self.info.get(c.0 as usize).and_then(|i| i.unsupported.as_ref())
    }
    pub(crate) fn info(&self, c: CardId) -> &CardInfo {
        &self.info[c.0 as usize]
    }
}

fn unsup<T>(feature: impl Into<String>, rule: &'static str) -> Result<T, Unsupported> {
    Err(Unsupported { feature: feature.into(), rule })
}

fn lower(set: &CardSet, id: CardId) -> Result<CardInfo, String> {
    let card = &set.cards[id.0 as usize];
    let face = card.faces.first().ok_or_else(|| String::from("card has no faces"))?;
    let base = base_chars(face);
    let (unsupported, l) = match check(card) {
        Ok(l) => (None, l),
        Err(u) => (Some(u), Lowered::default()),
    };
    Ok(CardInfo { unsupported, base, spell: l.spell, triggers: l.triggers, shields: l.shields })
}

#[allow(clippy::field_reassign_with_default)]
fn base_chars(face: &tcg_ir::FaceDef) -> Chars {
    let mut c = Chars::default();
    c.types = face.types;
    c.supertypes = face.supertypes;
    c.colors = match (face.color_indicator, &face.mana_cost) {
        (Some(ci), _) => ci,
        (None, Some(m)) => m.colors(),
        (None, None) => tcg_ir::ColorSet(0),
    };
    if let Some(PtValue::Fixed(p)) = face.power {
        c.power = p;
    }
    if let Some(PtValue::Fixed(t)) = face.toughness {
        c.toughness = t;
    }
    for st in &face.subtypes {
        if let Some(m) = st.basic_land_mana() {
            c.land_mana |= 1 << m as u8;
        }
    }
    for a in &face.abilities {
        if let AbilityDef::Keyword(k) = a {
            c.keywords |= match k.keyword {
                Keyword::Flying => kw::FLYING,
                Keyword::Reach => kw::REACH,
                Keyword::Haste => kw::HASTE,
                Keyword::Vigilance => kw::VIGILANCE,
                Keyword::Defender => kw::DEFENDER,
                _ => 0,
            };
        }
    }
    c
}

fn lower_effect(e: &tcg_ir::Effect) -> Result<SpellProg, Unsupported> {
    if e.modes.is_some() {
        return unsup("modal spells", "700.2");
    }
    if e.targets.len() > u16::MAX as usize {
        return unsup("too many targets", "115");
    }
    let mut ops = Vec::new();
    for s in &e.body {
        ops.push(lower_stmt(s, &e.targets)?);
    }
    Ok(SpellProg { targets: e.targets.iter().map(|t| t.selector.clone()).collect(), ops })
}

/// Capability gate (§10.6). Returns the lowered programs if the card is supported.
fn check(card: &tcg_ir::CardDef) -> Result<Lowered, Unsupported> {
    if card.layout != Layout::Normal || card.faces.len() != 1 {
        return unsup("multi-face layouts", "709-712");
    }
    let f = &card.faces[0];
    for (t, rule) in [
        (CardType::Artifact, "301"),
        (CardType::Planeswalker, "306"),
        (CardType::Battle, "310"),
        (CardType::Kindred, "308"),
    ] {
        if f.types.has(t) {
            return unsup(format!("card type {t:?}"), rule);
        }
    }
    if f.types.0 == 0 {
        return unsup("card with no card type", "300");
    }
    if f.subtypes.iter().any(|s| matches!(s, tcg_ir::Subtype::Other(n) if n == "aura")) {
        return unsup("Auras", "303.4");
    }
    for (s, rule) in [(Supertype::Legendary, "704.5j"), (Supertype::Snow, "205.4g"), (Supertype::World, "704.5k")] {
        if f.supertypes.has_super(s) {
            return unsup(format!("supertype {s:?}"), rule);
        }
    }
    if f.loyalty.is_some() {
        return unsup("loyalty", "306");
    }
    if f.defense.is_some() {
        return unsup("defense", "310");
    }
    let creature = f.types.has(CardType::Creature);
    match (&f.power, &f.toughness) {
        (Some(PtValue::Fixed(_)), Some(PtValue::Fixed(_))) if creature => {}
        (None, None) if !creature => {}
        (Some(PtValue::Cda(_)), _) | (_, Some(PtValue::Cda(_))) => {
            return unsup("characteristic-defining abilities", "604.3");
        }
        _ => return unsup("power/toughness inconsistent with card type", "208"),
    }
    let is_spell_card = f.types.has(CardType::Instant) || f.types.has(CardType::Sorcery);
    if is_spell_card && (f.types.has(CardType::Land) || creature) {
        return unsup("instant/sorcery with permanent types", "300.2");
    }
    if f.types.has(CardType::Land) && f.mana_cost.is_some() {
        return unsup("land with a mana cost", "305");
    }
    let mut out = Lowered::default();
    for a in &f.abilities {
        match a {
            AbilityDef::Keyword(k) => match k.keyword {
                Keyword::Flying | Keyword::Reach | Keyword::Haste | Keyword::Vigilance | Keyword::Defender => {}
                Keyword::Ward(_) => return unsup("keyword ward", "702.21"),
                ref other => {
                    return unsup(
                        format!("keyword {}", alloc::string::ToString::to_string(&format!("{other:?}")).to_lowercase()),
                        "702",
                    );
                }
            },
            AbilityDef::Spell(e) => {
                if !is_spell_card {
                    return unsup("spell ability on a permanent card", "113.3a");
                }
                if out.spell.is_some() {
                    return unsup("multiple spell abilities", "113.3a");
                }
                out.spell = Some(lower_effect(e)?);
            }
            AbilityDef::Activated { mana: true, .. } => return unsup("non-intrinsic mana abilities", "605"),
            AbilityDef::Activated { .. } => return unsup("activated abilities", "602"),
            AbilityDef::Triggered { trigger, condition, effect } => {
                if is_spell_card {
                    return unsup("triggered abilities on instants and sorceries", "603.6");
                }
                let when = match trigger {
                    tcg_ir::TriggerSpec::ThisEnters => When::Enters,
                    tcg_ir::TriggerSpec::ThisDies => When::Dies,
                    tcg_ir::TriggerSpec::Whenever { .. } => return unsup("event-based triggers", "603.2"),
                };
                if condition.is_some() {
                    return unsup("intervening-if conditions", "603.4");
                }
                if !effect.targets.is_empty() {
                    return unsup("targeted triggered abilities", "603.3d");
                }
                if out.triggers.len() >= u16::MAX as usize {
                    return unsup("too many triggered abilities", "603");
                }
                out.triggers.push(TriggerProg { when, prog: lower_effect(effect)? });
            }
            AbilityDef::Static(tcg_ir::StaticSpec::Continuous { .. }) => {
                return unsup("continuous effects", "611, 613");
            }
            AbilityDef::Static(tcg_ir::StaticSpec::Replacement {
                event: tcg_ir::EventKind::DamageDealt,
                to,
                replacement: tcg_ir::Replacement::PreventDamage { n },
                ..
            }) => {
                if is_spell_card {
                    return unsup("static abilities on instants and sorceries", "113.6");
                }
                out.shields.push(Shield { to: to.clone(), n: *n });
            }
            AbilityDef::Static(tcg_ir::StaticSpec::Replacement { .. }) => return unsup("replacement effects", "614"),
            AbilityDef::Static(tcg_ir::StaticSpec::RuleMod(_)) => return unsup("rule-modifying effects", "604"),
        }
    }
    if is_spell_card && out.spell.is_none() {
        out.spell = Some(SpellProg { targets: Vec::new(), ops: Vec::new() });
    }
    Ok(out)
}

fn konst(q: &Quantity) -> Result<u32, Unsupported> {
    match q {
        Quantity::Const(n) => Ok((*n).max(0) as u32),
        Quantity::Count(_) => unsup("counted quantities", "107.1"),
        Quantity::X => unsup("X costs", "107.3"),
    }
}

fn slot(r: &Ref, targets: &[tcg_ir::TargetSpec]) -> Result<u16, Unsupported> {
    match r {
        Ref::Target(i) if (*i as usize) < targets.len() => Ok(*i),
        Ref::Target(_) => unsup("reference to an undeclared target", "115.1"),
        Ref::This => unsup("self-referential actions", "201.5"),
    }
}

fn who(p: &PlayerRef, targets: &[tcg_ir::TargetSpec]) -> Result<Who, Unsupported> {
    Ok(match p {
        PlayerRef::You => Who::You,
        PlayerRef::Target(i) => {
            let i = slot(&Ref::Target(*i), targets)?;
            if !implies(&targets[i as usize].selector, &Selector::Player) {
                return unsup("player reference to a non-player target", "115.1");
            }
            Who::Target(i)
        }
        PlayerRef::ControllerOf(r) => Who::ControllerOf(slot(r, targets)?),
        PlayerRef::OwnerOf(r) => Who::OwnerOf(slot(r, targets)?),
    })
}

/// Conservative syntactic check that every match of `s` also matches `atom`.
fn implies(s: &Selector, atom: &Selector) -> bool {
    match s {
        x if x == atom => true,
        Selector::And(v) => v.iter().any(|x| implies(x, atom)),
        Selector::Or(v) => !v.is_empty() && v.iter().all(|x| implies(x, atom)),
        _ => false,
    }
}

/// True if every match of `s` is a player or a permanent (something damage can be dealt to).
fn damageable(s: &Selector) -> bool {
    match s {
        Selector::Player | Selector::Permanent => true,
        Selector::And(v) => v.iter().any(damageable),
        Selector::Or(v) => !v.is_empty() && v.iter().all(damageable),
        _ => false,
    }
}

fn lower_stmt(s: &Stmt, targets: &[tcg_ir::TargetSpec]) -> Result<Op, Unsupported> {
    let a = match s {
        Stmt::Act(a) => a,
        Stmt::If { .. } => return unsup("conditional effects", "608.2c"),
        Stmt::ForEach { .. } => return unsup("for-each effects", "608.2c"),
        Stmt::Choose { .. } => return unsup("choices during resolution", "608.2d"),
    };
    let sel = |r: &Ref| -> Result<(u16, &Selector), Unsupported> {
        let i = slot(r, targets)?;
        Ok((i, &targets[i as usize].selector))
    };
    Ok(match a {
        Action::DealDamage { amount, to } => {
            let (i, s) = sel(to)?;
            if !damageable(s) {
                return unsup("damage to a non-damageable reference", "120.1");
            }
            Op::DealDamage { amount: konst(amount)?, to: i }
        }
        Action::Counter { what } => {
            let (i, s) = sel(what)?;
            if !implies(s, &Selector::Spell) {
                return unsup("counter of a non-stack reference", "701.6");
            }
            Op::Counter { what: i }
        }
        Action::Destroy { what } => {
            let (i, s) = sel(what)?;
            if !implies(s, &Selector::Permanent) {
                return unsup("destroy of a non-permanent reference", "701.8");
            }
            Op::Destroy { what: i }
        }
        Action::Draw { who: w, n } => Op::Draw { who: who(w, targets)?, n: konst(n)? },
        Action::GainLife { who: w, n } => Op::GainLife { who: who(w, targets)?, n: konst(n)? },
        Action::LoseLife { who: w, n } => Op::LoseLife { who: who(w, targets)?, n: konst(n)? },
        Action::AddMana { .. } => return unsup("mana-producing spells", "106.3"),
        Action::PumpUntilEndOfTurn { what, power, toughness } => {
            let (i, s) = sel(what)?;
            if !implies(s, &Selector::Permanent) {
                return unsup("pump of a non-permanent reference", "611.2c");
            }
            Op::Pump { what: i, power: *power, toughness: *toughness }
        }
        Action::Native(_) => return unsup("native effects", "n/a (§10.7)"),
        _ => return unsup("unknown action", "n/a"),
    })
}
