//! Lowering: S-expressions → IR, with prelude expansion, name resolution and type checking.
//! The grammar is documented in `docs/card-authoring.md`.

use std::collections::BTreeMap;

use tcg_ir::*;

use crate::Error;
use crate::sexpr::Node;

type R<T> = Result<T, Error>;

fn err<T>(n: &Node, msg: impl Into<String>) -> R<T> {
    Err(Error::new(n.span(), msg))
}

/// Named selectors from `(selector NAME SEL)` forms.
#[derive(Default, Debug, Clone)]
pub struct Env {
    selectors: BTreeMap<String, Node>,
}

impl Env {
    pub fn add_forms(&mut self, forms: &[Node], errors: &mut Vec<Error>) {
        for f in forms {
            if f.head() != Some("selector") {
                continue;
            }
            let items = f.items().unwrap_or_default();
            let (Some(name), Some(expr), 3) = (items.get(1).and_then(|n| n.sym()), items.get(2), items.len()) else {
                errors.push(Error::new(f.span(), "expected (selector NAME EXPR)"));
                continue;
            };
            if builtin(name).is_some() {
                errors.push(Error::new(f.span(), format!("`{name}` is a built-in selector")));
            } else if self.selectors.insert(name.to_string(), (*expr).clone()).is_some() {
                errors.push(Error::new(f.span(), format!("selector `{name}` is defined twice")));
            }
        }
    }

    pub fn selector(&self, n: &Node) -> R<Selector> {
        self.resolve(n, &mut Vec::new())
    }

    fn resolve(&self, n: &Node, stack: &mut Vec<String>) -> R<Selector> {
        if let Some(name) = n.sym() {
            if let Some(b) = builtin(name) {
                return Ok(b);
            }
            let Some(def) = self.selectors.get(name) else { return err(n, format!("unknown selector `{name}`")) };
            if stack.iter().any(|s| s == name) {
                return err(n, format!("selector `{name}` is defined in terms of itself"));
            }
            stack.push(name.to_string());
            let r = self.resolve(def, stack);
            stack.pop();
            return r;
        }
        let Some(items) = n.items() else { return err(n, "expected a selector") };
        let mut args = || items[1..].iter().map(|x| self.resolve(x, stack)).collect::<R<Vec<_>>>();
        match n.head() {
            Some("and") if items.len() >= 2 => Ok(Selector::And(args()?)),
            Some("or") if items.len() >= 2 => Ok(Selector::Or(args()?)),
            Some("not") if items.len() == 2 => Ok(Selector::Not(Box::new(self.resolve(items[1], stack)?))),
            Some("has") if items.len() == 2 => Ok(Selector::Keyword(keyword(items[1])?)),
            Some("you-control") if items.len() == 2 => {
                Ok(Selector::And(vec![self.resolve(items[1], stack)?, Selector::ControlledBy(PlayerRef::You)]))
            }
            _ => err(n, "expected a selector: NAME, (and S...), (or S...), (not S), (has KEYWORD) or (you-control S)"),
        }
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

fn supertype(w: &str) -> Option<Supertype> {
    Some(match w {
        "basic" => Supertype::Basic,
        "legendary" => Supertype::Legendary,
        "snow" => Supertype::Snow,
        "world" => Supertype::World,
        _ => return None,
    })
}

fn builtin(n: &str) -> Option<Selector> {
    if let Some(t) = card_type(n) {
        return Some(Selector::Type(t));
    }
    Some(match n {
        "anything" => Selector::Anything,
        "player" => Selector::Player,
        "permanent" => Selector::Permanent,
        "spell" => Selector::Spell,
        "you" => Selector::Is(PlayerRef::You),
        "tapped" => Selector::Tapped,
        "plains" => Selector::Subtype(Subtype::Plains),
        "island" => Selector::Subtype(Subtype::Island),
        "swamp" => Selector::Subtype(Subtype::Swamp),
        "mountain" => Selector::Subtype(Subtype::Mountain),
        "forest" => Selector::Subtype(Subtype::Forest),
        "white" => Selector::Color(Color::White),
        "blue" => Selector::Color(Color::Blue),
        "black" => Selector::Color(Color::Black),
        "red" => Selector::Color(Color::Red),
        "green" => Selector::Color(Color::Green),
        _ => return None,
    })
}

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

fn mana_syms(n: &Node) -> R<&[String]> {
    match n {
        Node::Mana(v, _) => Ok(v),
        _ => err(n, "expected mana symbols such as {1}{G}"),
    }
}

fn mana_cost(n: &Node, syms: &[String]) -> R<ManaCost> {
    let mut text = String::new();
    for s in syms {
        match s.as_str() {
            "T" => return err(n, "{T} is only allowed in activation costs"),
            "X" => return err(n, "X costs are not expressible yet (CR 107.3)"),
            _ => text.push_str(&format!("{{{s}}}")),
        }
    }
    build::mana(&text).map_err(|e| Error::new(n.span(), e))
}

fn int(n: &Node) -> R<i32> {
    match n {
        Node::Int(v, _) => i32::try_from(*v).map_err(|_| Error::new(n.span(), "number out of range")),
        _ => err(n, "expected a number"),
    }
}

fn nat(n: &Node) -> R<i32> {
    let v = int(n)?;
    if v < 0 { err(n, "expected a non-negative number") } else { Ok(v) }
}

fn sym<'a>(n: &'a Node, what: &str) -> R<&'a str> {
    n.sym().ok_or_else(|| Error::new(n.span(), format!("expected {what}")))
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

fn keyword(n: &Node) -> R<Keyword> {
    if let Some(items) = n.items() {
        return match (n.head(), items.len()) {
            (Some("ward"), 2) => Ok(Keyword::Ward(Cost {
                mana: Some(mana_cost(items[1], mana_syms(items[1])?)?),
                tap: false,
                sacrifice_self: false,
            })),
            (Some("protection"), 2) => {
                let from = match sym(items[1], "a color or `creatures`")? {
                    "white" => ProtectionFrom::Color(Color::White),
                    "blue" => ProtectionFrom::Color(Color::Blue),
                    "black" => ProtectionFrom::Color(Color::Black),
                    "red" => ProtectionFrom::Color(Color::Red),
                    "green" => ProtectionFrom::Color(Color::Green),
                    "creatures" => ProtectionFrom::Creatures,
                    _ => return err(items[1], "expected white, blue, black, red, green or creatures"),
                };
                Ok(Keyword::Protection(from))
            }
            _ => err(n, "expected a keyword, (ward COST) or (protection QUALITY)"),
        };
    }
    Ok(match sym(n, "a keyword")? {
        "flying" => Keyword::Flying,
        "reach" => Keyword::Reach,
        "haste" => Keyword::Haste,
        "vigilance" => Keyword::Vigilance,
        "defender" => Keyword::Defender,
        "trample" => Keyword::Trample,
        "deathtouch" => Keyword::Deathtouch,
        "lifelink" => Keyword::Lifelink,
        "menace" => Keyword::Menace,
        "indestructible" => Keyword::Indestructible,
        "first-strike" => Keyword::FirstStrike,
        "double-strike" => Keyword::DoubleStrike,
        "prowess" => Keyword::Prowess,
        "intimidate" => Keyword::Intimidate,
        "hexproof" => Keyword::Hexproof,
        "plainswalk" => Keyword::Landwalk(Subtype::Plains),
        "islandwalk" => Keyword::Landwalk(Subtype::Island),
        "swampwalk" => Keyword::Landwalk(Subtype::Swamp),
        "mountainwalk" => Keyword::Landwalk(Subtype::Mountain),
        "forestwalk" => Keyword::Landwalk(Subtype::Forest),
        other => return err(n, format!("unknown keyword `{other}`")),
    })
}

/// Target slots declared in an effect.
struct Targets {
    names: Vec<String>,
    sels: Vec<Selector>,
    /// Inside `(for-each SEL ...)`: the selector `it` ranges over.
    each: Option<Selector>,
}

impl Targets {
    /// An object reference: a declared target, or `it` inside a for-each.
    fn obj(&self, n: &Node) -> R<(Ref, Selector)> {
        if n.sym() == Some("this") {
            // The permanent the ability belongs to.
            return Ok((Ref::This, Selector::Permanent));
        }
        if n.sym() == Some("it") {
            return match &self.each {
                Some(s) => Ok((Ref::It, s.clone())),
                None => err(n, "`it` is only meaningful inside (for-each ...)"),
            };
        }
        let (i, s) = self.get(n)?;
        Ok((Ref::Target(i), s.clone()))
    }

    fn get(&self, n: &Node) -> R<(u16, &Selector)> {
        let name = sym(n, "a target name")?;
        match self.names.iter().position(|x| x == name) {
            Some(i) => Ok((i as u16, &self.sels[i])),
            None => err(n, format!("`{name}` is not a declared target")),
        }
    }
    fn player(&self, n: Option<&&Node>) -> R<PlayerRef> {
        let Some(n) = n else { return Ok(PlayerRef::You) };
        if n.sym() == Some("you") {
            return Ok(PlayerRef::You);
        }
        let (i, s) = self.get(n)?;
        if !implies(s, &Selector::Player) {
            return err(n, format!("`{}` is not a player target", n.sym().unwrap_or("?")));
        }
        Ok(PlayerRef::Target(i))
    }
}

fn arity(n: &Node, items: &[&Node], min: usize, max: usize, form: &str) -> R<()> {
    let k = items.len().saturating_sub(1);
    if k < min || k > max { err(n, format!("expected {form}")) } else { Ok(()) }
}

/// An effect body: `(target NAME SEL)` declarations, then actions.
fn effect(env: &Env, parts: &[&Node]) -> R<Effect> {
    let mut t = Targets { names: Vec::new(), sels: Vec::new(), each: None };
    let mut specs = Vec::new();
    let mut body = Vec::new();
    for &p in parts {
        if p.head() == Some("target") {
            let Some(items) = p.items() else { unreachable!() };
            arity(p, &items, 2, 2, "(target NAME SELECTOR)")?;
            if !body.is_empty() {
                return err(p, "targets must be declared before any action (601.2c)");
            }
            let name = sym(items[1], "a target name")?.to_string();
            if t.names.contains(&name) || name == "it" || name == "you" {
                return err(p, format!("target name `{name}` is already taken"));
            }
            let sel = env.selector(items[2])?;
            t.names.push(name.clone());
            t.sels.push(sel.clone());
            specs.push(TargetSpec { name, selector: sel });
            continue;
        }
        body.push(action(env, &mut t, p)?);
    }
    Ok(Effect { modes: None, targets: specs, body, info: EffectInfo::default() })
}

/// One action (or `for-each`).
fn action(env: &Env, t: &mut Targets, p: &Node) -> R<tcg_ir::Stmt> {
    let mut body = Vec::new();
    {
        let Some(items) = p.items() else { return err(p, "expected an action like (draw 1)") };
        let act = tcg_ir::Stmt::Act;
        match p.head() {
            Some("target") => return err(p, "targets must be declared before any action (601.2c)"),
            Some("for-each") => {
                if items.len() < 3 {
                    return err(p, "expected (for-each SELECTOR ACTION...)");
                }
                if t.each.is_some() {
                    return err(p, "for-each can't be nested");
                }
                let over = env.selector(items[1])?;
                if !implies(&over, &Selector::Permanent) {
                    return err(
                        items[1],
                        "for-each ranges over permanents: its selector must be limited to permanents",
                    );
                }
                t.each = Some(over.clone());
                let inner = items[2..].iter().map(|x| action(env, t, x)).collect::<R<Vec<_>>>();
                t.each = None;
                return Ok(tcg_ir::Stmt::ForEach { over, body: inner? });
            }
            Some("deal") => {
                arity(p, &items, 2, 2, "(deal AMOUNT TARGET)")?;
                let (r, s) = t.obj(items[2])?;
                if !damageable(&s) {
                    return err(
                        items[2],
                        "this target can't be dealt damage: its selector isn't limited to players and permanents (120.1)",
                    );
                }
                body.push(act(Action::DealDamage { amount: Quantity::Const(nat(items[1])?), to: r }));
            }
            Some("counter") => {
                arity(p, &items, 1, 1, "(counter TARGET)")?;
                let (i, s) = t.get(items[1])?;
                if !implies(s, &Selector::Spell) {
                    return err(items[1], "`counter` needs a target limited to spells (701.6)");
                }
                body.push(act(Action::Counter { what: Ref::Target(i) }));
            }
            Some("destroy") => {
                arity(p, &items, 1, 1, "(destroy TARGET)")?;
                let (r, s) = t.obj(items[1])?;
                if !implies(&s, &Selector::Permanent) {
                    return err(items[1], "`destroy` needs a target limited to permanents (701.8)");
                }
                body.push(act(Action::Destroy { what: r }));
            }
            Some(h @ ("draw" | "gain-life" | "lose-life")) => {
                arity(p, &items, 1, 2, &format!("({h} AMOUNT [PLAYER])"))?;
                let who = t.player(items.get(2))?;
                let n = Quantity::Const(nat(items[1])?);
                body.push(act(match h {
                    "draw" => Action::Draw { who, n },
                    "gain-life" => Action::GainLife { who, n },
                    _ => Action::LoseLife { who, n },
                }));
            }
            Some("add") => {
                arity(p, &items, 1, 1, "(add MANA)")?;
                body.push(act(Action::AddMana { mana: mana_cost(items[1], mana_syms(items[1])?)? }));
            }
            Some("pump-until-eot") => {
                arity(p, &items, 3, 3, "(pump-until-eot TARGET POWER TOUGHNESS)")?;
                let (r, s) = t.obj(items[1])?;
                if !implies(&s, &Selector::Permanent) {
                    return err(items[1], "`pump-until-eot` needs a target limited to permanents (611.2c)");
                }
                body.push(act(Action::PumpUntilEndOfTurn {
                    what: r,
                    power: int(items[2])?,
                    toughness: int(items[3])?,
                }));
            }
            Some(h @ ("tap" | "untap" | "bounce" | "exile" | "regenerate" | "cant-be-regenerated")) => {
                arity(p, &items, 1, 1, &format!("({h} TARGET)"))?;
                let (r, s) = t.obj(items[1])?;
                if !implies(&s, &Selector::Permanent) {
                    return err(items[1], format!("`{h}` needs a target limited to permanents"));
                }
                body.push(act(match h {
                    "tap" => Action::Tap { what: r },
                    "untap" => Action::Untap { what: r },
                    "bounce" => Action::ReturnToHand { what: r },
                    "exile" => Action::Exile { what: r },
                    "regenerate" => Action::Regenerate { what: r },
                    _ => Action::CantBeRegenerated { what: r },
                }));
            }
            Some("mill") => {
                arity(p, &items, 1, 2, "(mill AMOUNT [PLAYER])")?;
                body.push(act(Action::Mill { who: t.player(items.get(2))?, n: Quantity::Const(nat(items[1])?) }));
            }
            Some("create-tokens") => {
                arity(p, &items, 2, 2, "(create-tokens AMOUNT (token ...))")?;
                body.push(act(Action::CreateTokens { n: Quantity::Const(nat(items[1])?), token: token(items[2])? }));
            }
            Some("add-one-of") => {
                arity(p, &items, 1, 1, "(add-one-of MANA)  e.g. (add-one-of {B}{R})")?;
                let syms = mana_syms(items[1])?;
                let mut choices = Vec::new();
                for s in syms {
                    let ty = match s.as_str() {
                        "W" => ManaType::W,
                        "U" => ManaType::U,
                        "B" => ManaType::B,
                        "R" => ManaType::R,
                        "G" => ManaType::G,
                        "C" => ManaType::C,
                        _ => return err(items[1], "add-one-of takes mana type symbols like {B}{R}"),
                    };
                    if !choices.contains(&ty) {
                        choices.push(ty);
                    }
                }
                body.push(act(Action::AddManaOneOf { choices }));
            }
            Some("grant-until-eot") => {
                arity(p, &items, 2, 2, "(grant-until-eot TARGET KEYWORD)")?;
                let (r, s) = t.obj(items[1])?;
                if !implies(&s, &Selector::Permanent) {
                    return err(items[1], "`grant-until-eot` needs a target limited to permanents (611.2c)");
                }
                body.push(act(Action::GrantUntilEndOfTurn { what: r, keyword: keyword(items[2])? }));
            }
            Some(other) => return err(p, format!("unknown action `{other}`")),
            None => return err(p, "expected an action like (draw 1)"),
        }
    }
    Ok(body.pop().expect("one action"))
}

/// An activation cost: mana symbols (possibly with {T}), or `(cost PART...)` where a part is
/// mana symbols or `sacrifice-this`.
fn activation_cost(c: &Node) -> R<Cost> {
    let mut syms: Vec<String> = Vec::new();
    let mut sacrifice_self = false;
    match c {
        Node::Mana(v, _) => syms.extend(v.iter().cloned()),
        _ if c.head() == Some("cost") => {
            for &part in &c.items().unwrap_or_default()[1..] {
                match part {
                    Node::Mana(v, _) => syms.extend(v.iter().cloned()),
                    _ if part.sym() == Some("sacrifice-this") => sacrifice_self = true,
                    _ => return err(part, "expected mana symbols or sacrifice-this"),
                }
            }
        }
        _ => return err(c, "expected an activation cost: mana symbols like {2}{T}, or (cost {T} sacrifice-this)"),
    }
    let tap = syms.iter().any(|s| s == "T");
    let rest: Vec<String> = syms.iter().filter(|s| *s != "T").cloned().collect();
    let mana = if rest.is_empty() { None } else { Some(mana_cost(c, &rest)?) };
    Ok(Cost { mana, tap, sacrifice_self })
}

fn color(n: &Node) -> R<Color> {
    Ok(match sym(n, "a color")? {
        "white" => Color::White,
        "blue" => Color::Blue,
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        _ => return err(n, "expected white, blue, black, red or green"),
    })
}

/// `(token "NAME" (colors ...) (types ...) (subtypes ...) (pt P T) (keywords ...))` (111.4).
fn token(n: &Node) -> R<TokenDef> {
    let items = n.items().unwrap_or_default();
    let (Some("token"), Some(Node::Str(name, _))) = (n.head(), items.get(1)) else {
        return err(n, "expected (token \"NAME\" (colors ...) (types ...) (subtypes ...) (pt P T))");
    };
    let mut t = TokenDef {
        name: name.clone(),
        colors: ColorSet(0),
        types: TypeBits::EMPTY,
        subtypes: Vec::new(),
        power: 0,
        toughness: 0,
        keywords: Vec::new(),
    };
    let mut pt = false;
    for &p in &items[2..] {
        let parts = p.items().unwrap_or_default();
        match p.head() {
            Some("colors") => {
                for &c in &parts[1..] {
                    t.colors = t.colors.with(color(c)?);
                }
            }
            Some("types") => {
                for &w in &parts[1..] {
                    let word = sym(w, "a card type")?;
                    t.types = t.types.with(
                        card_type(word).ok_or_else(|| Error::new(w.span(), format!("unknown card type `{word}`")))?,
                    );
                }
            }
            Some("subtypes") => {
                for &w in &parts[1..] {
                    t.subtypes.push(subtype(sym(w, "a subtype")?));
                }
            }
            Some("pt") => {
                arity(p, &parts, 2, 2, "(pt POWER TOUGHNESS)")?;
                t.power = int(parts[1])?;
                t.toughness = int(parts[2])?;
                pt = true;
            }
            Some("keywords") => {
                for &k in &parts[1..] {
                    t.keywords.push(keyword(k)?);
                }
            }
            _ => return err(p, "expected (colors ...), (types ...), (subtypes ...), (pt P T) or (keywords ...)"),
        }
    }
    if t.types.has(CardType::Creature) != pt {
        return err(n, "a creature token needs (pt P T), and only creature tokens have one");
    }
    if t.types.0 == 0 {
        return err(n, "a token needs (types ...)");
    }
    Ok(t)
}

fn static_ability(env: &Env, n: &Node) -> R<StaticSpec> {
    match n.sym() {
        Some("cant-block") => return Ok(StaticSpec::Restriction(Restriction::CantBlock)),
        Some("cant-be-blocked") => return Ok(StaticSpec::Restriction(Restriction::CantBeBlocked)),
        Some("can-block-only-flying") => return Ok(StaticSpec::Restriction(Restriction::CanBlockOnlyFlying)),
        Some("enters-tapped") => return Ok(StaticSpec::EntersTapped),
        Some(other) => return err(n, format!("unknown static ability `{other}`")),
        None => {}
    }
    let Some(items) = n.items() else { return err(n, "expected (gets SEL P T) or (prevent-damage N SEL)") };
    match n.head() {
        Some("enters-tapped-unless") => {
            arity(n, &items, 1, 1, "(enters-tapped-unless SELECTOR)")?;
            Ok(StaticSpec::EntersTappedUnless(env.selector(items[1])?))
        }
        Some("gets") => {
            arity(n, &items, 3, 3, "(gets SELECTOR POWER TOUGHNESS)")?;
            Ok(StaticSpec::Continuous {
                affected: env.selector(items[1])?,
                modification: Modification::PtDelta { power: int(items[2])?, toughness: int(items[3])? },
                info: EffectInfo::default(),
            })
        }
        Some("prevent-damage") => {
            arity(n, &items, 2, 2, "(prevent-damage AMOUNT RECIPIENTS)")?;
            Ok(StaticSpec::Replacement {
                event: EventKind::DamageDealt,
                to: env.selector(items[2])?,
                replacement: Replacement::PreventDamage { n: nat(items[1])? as u32 },
                info: EffectInfo::default(),
            })
        }
        _ => err(n, "unknown static ability"),
    }
}

pub fn card(env: &Env, form: &Node) -> R<CardDef> {
    let items = form.items().unwrap_or_default();
    let Some(Node::Str(name, _)) = items.get(1) else { return err(form, "expected (card \"NAME\" ...)") };
    let mut oracle_id = None;
    let mut cost = None;
    let mut types = None;
    let mut supertypes = TypeBits::EMPTY;
    let mut subtypes = Vec::new();
    let mut pt = None;
    let mut abilities = Vec::new();
    for &it in &items[2..] {
        let Some(parts) = it.items() else { return err(it, "expected a card property like (cost {1}{G})") };
        let once = |seen: bool, what: &str| if seen { err(it, format!("duplicate `{what}`")) } else { Ok(()) };
        match it.head() {
            Some("oracle-id") => {
                once(oracle_id.is_some(), "oracle-id")?;
                arity(it, &parts, 1, 1, "(oracle-id \"UUID\")")?;
                match parts[1] {
                    Node::Str(s, _) if is_oracle_id(s) => oracle_id = Some(s.clone()),
                    _ => return err(parts[1], "expected a Scryfall Oracle ID: a lowercase UUID string"),
                }
            }
            Some("cost") => {
                once(cost.is_some(), "cost")?;
                arity(it, &parts, 1, 1, "(cost MANA)")?;
                cost = Some(mana_cost(parts[1], mana_syms(parts[1])?)?);
            }
            Some("types") => {
                once(types.is_some(), "types")?;
                let mut tb = TypeBits::EMPTY;
                for &w in &parts[1..] {
                    let word = sym(w, "a card type")?;
                    if let Some(s) = supertype(word) {
                        supertypes = supertypes.with_super(s);
                    } else {
                        let t = card_type(word)
                            .ok_or_else(|| Error::new(w.span(), format!("unknown card type `{word}`")))?;
                        tb = tb.with(t);
                    }
                }
                if tb.0 == 0 {
                    return err(it, "a card needs at least one card type");
                }
                types = Some(tb);
            }
            Some("subtypes") => {
                for &w in &parts[1..] {
                    subtypes.push(subtype(sym(w, "a subtype")?));
                }
            }
            Some("pt") => {
                once(pt.is_some(), "pt")?;
                arity(it, &parts, 2, 2, "(pt POWER TOUGHNESS)")?;
                pt = Some((int(parts[1])?, int(parts[2])?));
            }
            Some("keywords") => {
                for &k in &parts[1..] {
                    abilities.push(AbilityDef::Keyword(KeywordInstance { keyword: keyword(k)? }));
                }
            }
            Some("spell") => abilities.push(AbilityDef::Spell(effect(env, &parts[1..])?)),
            Some("triggered") => {
                let Some(when) = parts.get(1) else { return err(it, "expected (triggered (when EVENT) ACTION...)") };
                let ev = when.items().filter(|w| when.head() == Some("when") && w.len() == 2).and_then(|w| w[1].sym());
                let trigger = match ev {
                    Some("enters") => TriggerSpec::ThisEnters,
                    Some("dies") => TriggerSpec::ThisDies,
                    _ => return err(when, "expected (when enters) or (when dies)"),
                };
                abilities.push(AbilityDef::Triggered { trigger, condition: None, effect: effect(env, &parts[2..])? });
            }
            Some("activated") => {
                let Some(c) = parts.get(1) else { return err(it, "expected (activated COST ACTION...)") };
                let cost = activation_cost(c)?;
                let effect = effect(env, &parts[2..])?;
                // 605.1a: no target and could add mana → mana ability.
                let mana = effect.targets.is_empty()
                    && !effect.body.is_empty()
                    && effect
                        .body
                        .iter()
                        .all(|s| matches!(s, tcg_ir::Stmt::Act(Action::AddMana { .. } | Action::AddManaOneOf { .. })));
                abilities.push(AbilityDef::Activated { cost, effect, timing: Timing::Instant, mana });
            }
            Some("static") => {
                arity(it, &parts, 1, 1, "(static ABILITY)")?;
                abilities.push(AbilityDef::Static(static_ability(env, parts[1])?));
            }
            Some(other) => return err(it, format!("unknown card property `{other}`")),
            None => return err(it, "expected a card property like (cost {1}{G})"),
        }
    }
    let Some(types) = types else { return err(form, "card has no (types ...)") };
    let creature = types.has(CardType::Creature);
    match (creature, pt) {
        (true, None) => return err(form, "a creature needs (pt P T) (208.1)"),
        (false, Some(_)) => return err(form, "only creatures have (pt P T) (208.1)"),
        _ => {}
    }
    let spell_card = types.has(CardType::Instant) || types.has(CardType::Sorcery);
    if !spell_card && abilities.iter().any(|a| matches!(a, AbilityDef::Spell(_))) {
        return err(form, "only instants and sorceries have a (spell ...) ability (113.3a)");
    }
    let face = FaceDef {
        name: name.clone(),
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
    Ok(CardDef { name: name.clone(), oracle_id, layout: Layout::Normal, faces: vec![face], meta: Meta::default() })
}
