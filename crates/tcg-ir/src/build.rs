//! Small builders for writing cards in Rust until the DSL front-end exists (M4).

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::card::*;

/// Parse a mana cost such as `{1}{G}` or `{U}{U}`.
pub fn mana(s: &str) -> Result<ManaCost, String> {
    let mut cost = ManaCost::default();
    let mut rest = s.trim();
    while !rest.is_empty() {
        let inner_end = rest.find('}').ok_or_else(|| alloc::format!("unclosed symbol in {s:?}"))?;
        if !rest.starts_with('{') {
            return Err(alloc::format!("expected '{{' in {s:?}"));
        }
        let sym = &rest[1..inner_end];
        match sym {
            "W" => cost.pips[0] += 1,
            "U" => cost.pips[1] += 1,
            "B" => cost.pips[2] += 1,
            "R" => cost.pips[3] += 1,
            "G" => cost.pips[4] += 1,
            "C" => cost.pips[5] += 1,
            n => cost.generic += n.parse::<u32>().map_err(|_| alloc::format!("bad mana symbol {{{n}}}"))?,
        }
        rest = rest[inner_end + 1..].trim_start();
    }
    Ok(cost)
}

fn face(name: &str) -> FaceDef {
    FaceDef {
        name: name.to_string(),
        mana_cost: None,
        color_indicator: None,
        supertypes: TypeBits::EMPTY,
        types: TypeBits::EMPTY,
        subtypes: Vec::new(),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        abilities: Vec::new(),
    }
}

fn card(f: FaceDef) -> CardDef {
    CardDef { name: f.name.clone(), oracle_id: None, layout: Layout::Normal, faces: vec![f], meta: Meta::default() }
}

pub fn creature(name: &str, cost: &str, subtype: &str, p: i32, t: i32, keywords: &[Keyword]) -> CardDef {
    let mut f = face(name);
    f.mana_cost = Some(mana(cost).expect("valid cost"));
    f.types = TypeBits::of(CardType::Creature);
    f.subtypes = vec![Subtype::Other(subtype.to_string())];
    f.power = Some(PtValue::Fixed(p));
    f.toughness = Some(PtValue::Fixed(t));
    f.abilities = keywords.iter().map(|k| AbilityDef::Keyword(KeywordInstance { keyword: k.clone() })).collect();
    card(f)
}

fn spell(name: &str, cost: &str, ty: CardType, targets: Vec<TargetSpec>, body: Vec<Stmt>) -> CardDef {
    let mut f = face(name);
    f.mana_cost = Some(mana(cost).expect("valid cost"));
    f.types = TypeBits::of(ty);
    let mut e = Effect { modes: None, targets, body, info: EffectInfo::default() };
    e.info = crate::analysis::effect_info(&e, crate::fields::EventKindSet::EMPTY);
    f.abilities = vec![AbilityDef::Spell(e)];
    card(f)
}

pub fn instant(name: &str, cost: &str, targets: Vec<TargetSpec>, body: Vec<Stmt>) -> CardDef {
    spell(name, cost, CardType::Instant, targets, body)
}

pub fn sorcery(name: &str, cost: &str, targets: Vec<TargetSpec>, body: Vec<Stmt>) -> CardDef {
    spell(name, cost, CardType::Sorcery, targets, body)
}

pub fn basic_land(name: &str, subtype: Subtype) -> CardDef {
    let mut f = face(name);
    f.supertypes = TypeBits::EMPTY.with_super(Supertype::Basic);
    f.types = TypeBits::of(CardType::Land);
    f.subtypes = vec![subtype];
    card(f)
}

pub fn target(name: &str, selector: Selector) -> TargetSpec {
    TargetSpec { name: name.to_string(), selector }
}

/// Prelude selector `any` (115.4): a creature, player, planeswalker or battle.
pub fn any_target() -> Selector {
    Selector::Or(vec![
        Selector::Player,
        Selector::And(vec![
            Selector::Permanent,
            Selector::Or(vec![
                Selector::Type(CardType::Creature),
                Selector::Type(CardType::Planeswalker),
                Selector::Type(CardType::Battle),
            ]),
        ]),
    ])
}

pub fn creature_permanent() -> Selector {
    Selector::And(vec![Selector::Permanent, Selector::Type(CardType::Creature)])
}

pub fn act(a: Action) -> Stmt {
    Stmt::Act(a)
}
