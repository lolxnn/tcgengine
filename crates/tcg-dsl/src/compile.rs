//! AST → IR: macro expansion (prelude selectors), name resolution, type checking, then
//! read-set/listener analysis (§10.4, §10.5).

use std::collections::BTreeMap;

use tcg_ir::*;

use crate::ast::{self, Item, Sel, Stmt, TopItem};
use crate::{Error, Span};

/// Named selectors available to cards (from prelude files).
#[derive(Default, Debug, Clone)]
pub struct Env {
    selectors: BTreeMap<String, Sel>,
}

impl Env {
    pub fn add_file(&mut self, f: &ast::File, errors: &mut Vec<Error>) {
        for item in &f.items {
            if let TopItem::Selector { name, expr, span, .. } = item {
                if builtin(name).is_some() {
                    errors.push(Error::new(*span, format!("`{name}` is a built-in selector")));
                } else if self.selectors.insert(name.clone(), expr.clone()).is_some() {
                    errors.push(Error::new(*span, format!("selector `{name}` is defined twice")));
                }
            }
        }
    }

    fn resolve(&self, s: &Sel, stack: &mut Vec<String>) -> Result<Selector, Error> {
        Ok(match s {
            Sel::Name(n, span) => {
                if let Some(b) = builtin(n) {
                    return Ok(b);
                }
                let Some(def) = self.selectors.get(n) else {
                    return Err(Error::new(*span, format!("unknown selector `{n}`")));
                };
                if stack.contains(n) {
                    return Err(Error::new(*span, format!("selector `{n}` is defined in terms of itself")));
                }
                stack.push(n.clone());
                let r = self.resolve(def, stack);
                stack.pop();
                r?
            }
            Sel::YouControl(x) => Selector::And(vec![self.resolve(x, stack)?, Selector::ControlledBy(PlayerRef::You)]),
            Sel::Not(x) => Selector::Not(Box::new(self.resolve(x, stack)?)),
            Sel::And(v) => Selector::And(v.iter().map(|x| self.resolve(x, stack)).collect::<Result<_, _>>()?),
            Sel::Or(v) => Selector::Or(v.iter().map(|x| self.resolve(x, stack)).collect::<Result<_, _>>()?),
        })
    }
}

fn card_type(w: &str) -> Option<CardType> {
    Some(match w {
        "artifact" => CardType::Artifact,
        "battle" => CardType::Battle,
        "creature" => CardType::Creature,
        "enchantment" => CardType::Enchantment,
        "instant" => CardType::Instant,
        "kindred" => CardType::Kindred,
        "land" => CardType::Land,
        "planeswalker" => CardType::Planeswalker,
        "sorcery" => CardType::Sorcery,
        _ => return None,
    })
}

fn builtin(n: &str) -> Option<Selector> {
    if let Some(t) = card_type(n) {
        return Some(Selector::Type(t));
    }
    // Plural type names mean permanents of that type ("creatures you control").
    if let Some(t) = n.strip_suffix('s').and_then(card_type) {
        return Some(Selector::And(vec![Selector::Permanent, Selector::Type(t)]));
    }
    Some(match n {
        "anything" => Selector::Anything,
        "player" => Selector::Player,
        "permanent" => Selector::Permanent,
        "spell" => Selector::Spell,
        "you" => Selector::Is(PlayerRef::You),
        _ => return None,
    })
}

/// Static "kind" of a selector, for type-checking references (§10.4).
fn implies(s: &Selector, atom: &Selector) -> bool {
    match s {
        x if x == atom => true,
        Selector::And(v) => v.iter().any(|x| implies(x, atom)),
        Selector::Or(v) => !v.is_empty() && v.iter().all(|x| implies(x, atom)),
        Selector::Is(_) => *atom == Selector::Player,
        _ => false,
    }
}

fn damageable(s: &Selector) -> bool {
    implies(s, &Selector::Player)
        || implies(s, &Selector::Permanent)
        || matches!(s, Selector::Or(v) if !v.is_empty() && v.iter().all(damageable))
}

fn mana_cost(syms: &[String], span: Span) -> Result<ManaCost, Error> {
    let mut text = String::new();
    for s in syms {
        if s == "T" {
            return Err(Error::new(span, "{T} is only allowed in activation costs"));
        }
        if s == "X" {
            return Err(Error::new(span, "X costs are not expressible in IR v0.1 (CR 107.3)"));
        }
        text.push_str(&format!("{{{s}}}"));
    }
    build::mana(&text).map_err(|e| Error::new(span, e))
}

fn subtype(w: &str) -> Subtype {
    match w {
        "plains" => Subtype::Plains,
        "island" => Subtype::Island,
        "swamp" => Subtype::Swamp,
        "mountain" => Subtype::Mountain,
        "forest" => Subtype::Forest,
        other => Subtype::Other(other.to_string()),
    }
}

fn keyword(k: &ast::Kw) -> Result<Keyword, Error> {
    let no_arg = |kw: Keyword| {
        if k.cost.is_empty() { Ok(kw) } else { Err(Error::new(k.span, format!("`{}` takes no cost", k.name))) }
    };
    match k.name.as_str() {
        "flying" => no_arg(Keyword::Flying),
        "reach" => no_arg(Keyword::Reach),
        "haste" => no_arg(Keyword::Haste),
        "vigilance" => no_arg(Keyword::Vigilance),
        "defender" => no_arg(Keyword::Defender),
        "trample" => no_arg(Keyword::Trample),
        "deathtouch" => no_arg(Keyword::Deathtouch),
        "lifelink" => no_arg(Keyword::Lifelink),
        "menace" => no_arg(Keyword::Menace),
        "indestructible" => no_arg(Keyword::Indestructible),
        "first_strike" => no_arg(Keyword::FirstStrike),
        "double_strike" => no_arg(Keyword::DoubleStrike),
        "prowess" => no_arg(Keyword::Prowess),
        "ward" => {
            if k.cost.is_empty() {
                return Err(Error::new(k.span, "`ward` needs a cost, e.g. `ward {2}`"));
            }
            Ok(Keyword::Ward(Cost { mana: Some(mana_cost(&k.cost, k.span)?), tap: false }))
        }
        other => Err(Error::new(k.span, format!("unknown keyword `{other}`"))),
    }
}

struct Targets {
    names: Vec<String>,
    sels: Vec<Selector>,
}

impl Targets {
    fn get(&self, name: &str, span: Span) -> Result<(u16, &Selector), Error> {
        match self.names.iter().position(|n| n == name) {
            Some(i) => Ok((i as u16, &self.sels[i])),
            None => Err(Error::new(span, format!("`{name}` is not a declared target"))),
        }
    }
    fn player(&self, who: &Option<String>, span: Span) -> Result<PlayerRef, Error> {
        match who.as_deref() {
            None | Some("you") => Ok(PlayerRef::You),
            Some(n) => {
                let (i, s) = self.get(n, span)?;
                if !implies(s, &Selector::Player) {
                    return Err(Error::new(span, format!("`{n}` is not a player target")));
                }
                Ok(PlayerRef::Target(i))
            }
        }
    }
}

fn amount(n: i64, span: Span) -> Result<Quantity, Error> {
    i32::try_from(n).map(Quantity::Const).map_err(|_| Error::new(span, "number out of range"))
}

fn effect(env: &Env, body: &[Stmt]) -> Result<Effect, Error> {
    let mut t = Targets { names: Vec::new(), sels: Vec::new() };
    let mut specs = Vec::new();
    let mut out = Vec::new();
    for s in body {
        match s {
            Stmt::Comment(_) => {}
            Stmt::Target { name, sel, span } => {
                if !out.is_empty() {
                    return Err(Error::new(*span, "targets must be declared before any action (601.2c)"));
                }
                if t.names.contains(name) {
                    return Err(Error::new(*span, format!("target `{name}` declared twice")));
                }
                let sel = env.resolve(sel, &mut Vec::new())?;
                t.names.push(name.clone());
                t.sels.push(sel.clone());
                specs.push(TargetSpec { name: name.clone(), selector: sel });
            }
            Stmt::Deal { n, to, span } => {
                let (i, s) = t.get(to, *span)?;
                if !damageable(s) {
                    return Err(Error::new(
                        *span,
                        format!("`{to}` can't be dealt damage: its selector isn't Damageable (120.1)"),
                    ));
                }
                out.push(Stmt_(Action::DealDamage { amount: amount(*n, *span)?, to: Ref::Target(i) }));
            }
            Stmt::Counter { what, span } => {
                let (i, s) = t.get(what, *span)?;
                if !implies(s, &Selector::Spell) {
                    return Err(Error::new(
                        *span,
                        format!("`counter` needs a StackObject, but `{what}` isn't limited to spells (701.6)"),
                    ));
                }
                out.push(Stmt_(Action::Counter { what: Ref::Target(i) }));
            }
            Stmt::Destroy { what, span } => {
                let (i, s) = t.get(what, *span)?;
                if !implies(s, &Selector::Permanent) {
                    return Err(Error::new(
                        *span,
                        format!("`destroy` needs a Permanent, but `{what}` isn't limited to permanents (701.8)"),
                    ));
                }
                out.push(Stmt_(Action::Destroy { what: Ref::Target(i) }));
            }
            Stmt::Draw { who, n, span } => {
                out.push(Stmt_(Action::Draw { who: t.player(who, *span)?, n: amount(*n, *span)? }))
            }
            Stmt::Gain { who, n, span } => {
                out.push(Stmt_(Action::GainLife { who: t.player(who, *span)?, n: amount(*n, *span)? }))
            }
            Stmt::Lose { who, n, span } => {
                out.push(Stmt_(Action::LoseLife { who: t.player(who, *span)?, n: amount(*n, *span)? }))
            }
            Stmt::Add { mana, span } => out.push(Stmt_(Action::AddMana { mana: mana_cost(mana, *span)? })),
            Stmt::Pump { what, power, toughness, span } => {
                let (i, s) = t.get(what, *span)?;
                if !implies(s, &Selector::Permanent) {
                    return Err(Error::new(
                        *span,
                        format!("`gets` needs a Permanent, but `{what}` isn't limited to permanents (611.2c)"),
                    ));
                }
                let conv = |v: i64| i32::try_from(v).map_err(|_| Error::new(*span, "out of range"));
                out.push(Stmt_(Action::PumpUntilEndOfTurn {
                    what: Ref::Target(i),
                    power: conv(*power)?,
                    toughness: conv(*toughness)?,
                }));
            }
        }
    }
    Ok(Effect { modes: None, targets: specs, body: out, info: EffectInfo::default() })
}

#[allow(non_snake_case)]
fn Stmt_(a: Action) -> tcg_ir::Stmt {
    tcg_ir::Stmt::Act(a)
}

pub fn card(env: &Env, c: &ast::Card) -> Result<CardDef, Error> {
    let mut cost = None;
    let mut ty: Option<(TypeBits, TypeBits, Vec<Subtype>)> = None;
    let mut pt = None;
    let mut abilities = Vec::new();
    for item in &c.items {
        match item {
            Item::Comment(_) => {}
            Item::Cost(s, span) => {
                if cost.is_some() {
                    return Err(Error::new(*span, "duplicate `cost`"));
                }
                cost = Some(mana_cost(s, *span)?);
            }
            Item::Type { supertypes, types, subtypes, span } => {
                if ty.is_some() {
                    return Err(Error::new(*span, "duplicate `type`"));
                }
                let mut sup = TypeBits::EMPTY;
                for s in supertypes {
                    sup = sup.with_super(match s.as_str() {
                        "basic" => Supertype::Basic,
                        "legendary" => Supertype::Legendary,
                        "snow" => Supertype::Snow,
                        _ => Supertype::World,
                    });
                }
                let mut tb = TypeBits::EMPTY;
                for t in types {
                    tb = tb.with(card_type(t).ok_or_else(|| Error::new(*span, format!("unknown card type `{t}`")))?);
                }
                ty = Some((sup, tb, subtypes.iter().map(|s| subtype(s)).collect()));
            }
            Item::Pt(p, t, span) => {
                if pt.is_some() {
                    return Err(Error::new(*span, "duplicate `pt`"));
                }
                let conv = |v: i64| i32::try_from(v).map_err(|_| Error::new(*span, "power/toughness out of range"));
                pt = Some((conv(*p)?, conv(*t)?));
            }
            Item::Keyword(k) => abilities.push(AbilityDef::Keyword(KeywordInstance { keyword: keyword(k)? })),
            Item::Spell(body, _) => abilities.push(AbilityDef::Spell(effect(env, body)?)),
            Item::Activated { cost, body, span } => {
                let tap = cost.iter().any(|s| s == "T");
                let rest: Vec<String> = cost.iter().filter(|s| *s != "T").cloned().collect();
                let mana_part = if rest.is_empty() { None } else { Some(mana_cost(&rest, *span)?) };
                let effect = effect(env, body)?;
                // 605.1a: an activated ability without a target that could add mana is a mana ability.
                let mana = effect.targets.is_empty()
                    && effect.body.iter().all(|s| matches!(s, tcg_ir::Stmt::Act(Action::AddMana { .. })));
                abilities.push(AbilityDef::Activated {
                    cost: Cost { mana: mana_part, tap },
                    effect,
                    timing: Timing::Instant,
                    mana,
                });
            }
            Item::Triggered { when, body, .. } => {
                let trigger = match when {
                    ast::Trigger::ThisDies => TriggerSpec::ThisDies,
                    ast::Trigger::ThisEnters => TriggerSpec::ThisEnters,
                };
                abilities.push(AbilityDef::Triggered { trigger, condition: None, effect: effect(env, body)? });
            }
            Item::StaticPump { affected, power, toughness, span } => {
                let conv = |v: i64| i32::try_from(v).map_err(|_| Error::new(*span, "out of range"));
                abilities.push(AbilityDef::Static(StaticSpec::Continuous {
                    affected: env.resolve(affected, &mut Vec::new())?,
                    modification: Modification::PtDelta { power: conv(*power)?, toughness: conv(*toughness)? },
                    info: EffectInfo::default(),
                }));
            }
            Item::StaticPrevent { to, n, span, .. } => {
                abilities.push(AbilityDef::Static(StaticSpec::Replacement {
                    event: EventKind::DamageDealt,
                    to: env.resolve(to, &mut Vec::new())?,
                    replacement: Replacement::PreventDamage {
                        n: u32::try_from(*n).map_err(|_| Error::new(*span, "out of range"))?,
                    },
                    info: EffectInfo::default(),
                }));
            }
        }
    }
    let Some((supertypes, types, subtypes)) = ty else {
        return Err(Error::new(c.span, "card has no `type` line"));
    };
    let creature = types.has(CardType::Creature);
    match (creature, pt) {
        (true, None) => return Err(Error::new(c.span, "a creature needs `pt` (208.1)")),
        (false, Some(_)) => return Err(Error::new(c.span, "only creatures have `pt` (208.1)")),
        _ => {}
    }
    let spell_card = types.has(CardType::Instant) || types.has(CardType::Sorcery);
    if !spell_card && abilities.iter().any(|a| matches!(a, AbilityDef::Spell(_))) {
        return Err(Error::new(c.span, "only instants and sorceries have a `spell` ability (113.3a)"));
    }
    let face = FaceDef {
        name: c.name.clone(),
        mana_cost: cost,
        color_indicator: None,
        supertypes,
        types,
        subtypes,
        power: pt.map(|p| PtValue::Fixed(p.0)),
        toughness: pt.map(|p| PtValue::Fixed(p.1)),
        loyalty: None,
        defense: None,
        abilities,
    };
    Ok(CardDef { name: c.name.clone(), layout: Layout::Normal, faces: vec![face], meta: Meta::default() })
}
