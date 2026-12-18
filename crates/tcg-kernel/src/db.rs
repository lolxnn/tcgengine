//! The card database and the capability gate (arch: engine.db.gate).

use alloc::string::String;
use alloc::vec::Vec;

use tcg_base::{Canon, Hash128, Sink, SipHasher128};
use tcg_ir::{CardDef, CardType, Visit};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct CardId(pub u32);

impl Canon for CardId {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(self.0);
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DbError {
    TooManyCards,
}

/// 608.2, 608.2i: what the game's cards look back at.
#[derive(Debug, Default)]
struct LooksBack {
    /// The kinds of events (`kinds_looked_back_at`).
    kinds: alloc::collections::BTreeSet<tcg_ir::EventKind>,
    /// A spell's resolution (`CardDb::resolution_recorded`).
    resolution: bool,
    /// An ability's resolution (`CardDb::ability_resolution_recorded`).
    ability_resolution: bool,
}

#[derive(Debug)]
pub struct CardDb {
    looks_back: LooksBack,
    /// By card: whether it has or gives daybound or nightbound (702.145).
    day_night: Vec<bool>,
    cards: Vec<CardDef>,
    supported: Vec<Result<(), String>>,
    /// Prelude keyword definitions (arch: language.prelude.keywords), by name.
    keywords: Vec<(String, Vec<tcg_ir::Ability>)>,
    hash: Hash128,
    /// Cards from index `generated` on are back faces, token and emblem definitions (712,
    /// 111.1, 114.1), not cards a deck can contain.
    generated: usize,
    /// 712: each card's back face, if it's double-faced.
    back: Vec<Option<CardId>>,
    /// 716.2: each adventurer card's Adventure, a definition of its own.
    adventure: Vec<Option<CardId>>,
    prototype: Vec<Option<CardId>>,
    bestow: Vec<Option<CardId>>,
    prepare: Vec<Option<CardId>>,
    /// 709.1: each split card's two halves, definitions of their own.
    halves: Vec<Option<(CardId, CardId)>>,
    /// 903.4: each card's color identity (W U B R G bits), fixed as the database is built.
    identity: Vec<u8>,
    /// 106.3: cards with a rule about where mana came from ("spend only mana produced by …").
    spend_rules: Vec<bool>,
    /// 613.1: cards with a static ability that changes the cards in a library (Maskwood Nexus).
    library_rules: Vec<bool>,
    /// For each card, each ability: a trigger on tapping or adding mana whose effect can make more
    /// mana available (`grows_mana`). Fixed as the database is built: read from the statements as
    /// text on every offer check, it was 4% of the bench (2026-11-29, profiled).
    mana_growth: Vec<Vec<bool>>,
    /// Keywords defined with activated abilities (702.29a cycling): each keyword's abilities
    /// as a generated definition of their own, so an activation addresses them like any card's
    /// (`ProgKey { card, ability }`).
    keyword_holders: Vec<(String, CardId)>,
    /// A definition with no characteristics: what a copy of a face-down permanent is created from
    /// (708.2; its values come with the copy).
    blank: CardId,
    /// 205.3m: the creature types of its creature and kindred cards, sorted.
    creature_types: Vec<String>,
    /// 113.6: cards with a triggered ability that functions in exile (madness): the only
    /// exiled cards the trigger listeners look at.
    exile_triggers: Vec<bool>,
    /// 603.11: cards that have, or give, an ability done as a card is drawn (miracle): the draws of
    /// a batch are applied one by one while one is around (121.2).
    draw_abilities: Vec<bool>,
}

impl CardDb {
    /// 106.3: whether the card has a rule about where mana came from.
    pub(crate) fn has_spend_rule(&self, card: CardId) -> bool {
        self.spend_rules.get(card.0 as usize).copied().unwrap_or(false)
    }

    /// 613.1: whether a static ability of the card changes cards in a library.
    pub(crate) fn has_library_rule(&self, card: CardId) -> bool {
        self.library_rules.get(card.0 as usize).copied().unwrap_or(false)
    }

    /// Whether the card's ability `i` is a trigger on tapping or adding mana whose effect can make
    /// more mana available (adds mana, untaps something, moves something: `grows_mana`).
    pub(crate) fn trigger_grows_mana(&self, card: CardId, i: u16) -> bool {
        self.mana_growth.get(card.0 as usize).and_then(|v| v.get(i as usize)).copied().unwrap_or(false)
    }

    /// 702.145: whether this card, or its back face, has or gives daybound or nightbound.
    pub(crate) fn day_night_card(&self, c: CardId) -> bool {
        let one = |c: CardId| self.day_night.get(c.0 as usize).copied().unwrap_or(false);
        one(c) || self.back_of(c).is_some_and(one)
    }

    /// 712: the back face of a double-faced card.
    pub fn back_of(&self, c: CardId) -> Option<CardId> {
        self.back.get(c.0 as usize).copied().flatten()
    }

    /// 903.3, 903.3a: whether a card can be a commander by itself: a legendary creature, Vehicle or
    /// Spacecraft with a power/toughness box, or a card that says so.
    pub fn can_be_commander(&self, c: CardId) -> bool {
        let d = self.def(c);
        // 722.2b: a station symbol's box is written as a static (Inspirit was refused).
        let pt_box = || {
            d.abilities.iter().any(|a| {
                matches!(a, tcg_ir::Ability::Static { rules, .. } if rules.iter().any(|r| {
                    matches!(r, tcg_ir::Rule::Affect { set: tcg_ir::Expr::This, mods }
                        if mods.iter().any(|m| matches!(m, tcg_ir::Mod::SetBasePt(..))))
                }))
            })
        };
        let is = |t: &str| d.subtypes.iter().any(|s| s == t);
        let kind = d.has_type(tcg_ir::CardType::Creature)
            || is("vehicle")
            || (is("spacecraft") && (d.power.is_some() || pt_box()));
        (d.supertypes.contains(&tcg_ir::Supertype::Legendary) && kind)
            || d.abilities.iter().any(|a| matches!(a, tcg_ir::Ability::Keyword(n, _) if n == "can-be-your-commander"))
    }

    /// 903.4: a card's color identity (W U B R G = bits 0..5).
    pub fn color_identity(&self, c: CardId) -> u8 {
        self.identity.get(c.0 as usize).copied().unwrap_or(0)
    }

    /// 709.1: the two halves of a split card.
    pub fn halves_of(&self, c: CardId) -> Option<(CardId, CardId)> {
        self.halves.get(c.0 as usize).copied().flatten()
    }

    /// 723.2: a preparation card's prepare spell.
    pub fn prepare_of(&self, c: CardId) -> Option<CardId> {
        self.prepare.get(c.0 as usize).copied().flatten()
    }

    /// 719.2: the alternative characteristics of a prototype card.
    pub fn prototype_of(&self, c: CardId) -> Option<CardId> {
        self.prototype.get(c.0 as usize).copied().flatten()
    }

    /// 702.103b: the characteristics of a bestow card while bestowed.
    pub fn bestow_of(&self, c: CardId) -> Option<CardId> {
        self.bestow.get(c.0 as usize).copied().flatten()
    }

    /// The bestow card whose bestowed characteristics `face` is.
    pub(crate) fn bestow_base(&self, face: CardId) -> Option<CardId> {
        if !self.def(face).subtypes.iter().any(|s| s == "aura") {
            return None;
        }
        self.bestow.iter().position(|b| *b == Some(face)).map(|i| CardId(i as u32))
    }

    /// 716.2: the Adventure of an adventurer card.
    pub fn adventure_of(&self, c: CardId) -> Option<CardId> {
        self.adventure.get(c.0 as usize).copied().flatten()
    }

    /// 201.4: the definitions whose names a player may choose as a card name: every card's (a split card's
    /// halves, never both at once, 201.4b), a double-faced card's back face (201.4d) and the alternative name
    /// of an adventurer or preparation card (201.4f). Not a token's.
    pub fn nameable(&self) -> impl Iterator<Item = CardId> + '_ {
        (0..self.len()).map(CardId).filter(|&c| self.def(c).oracle_id.is_some()).flat_map(|c| {
            let (front, right) = self.halves_of(c).map_or((c, None), |(l, r)| (l, Some(r)));
            let others = [right, self.back_of(c), self.adventure_of(c), self.prepare_of(c)];
            core::iter::once(front).chain(others.into_iter().flatten())
        })
    }

    /// A token or emblem definition registered from a program, not a card for decks.
    pub fn is_generated(&self, c: CardId) -> bool {
        c.0 as usize >= self.generated
    }

    pub fn new(cards: Vec<CardDef>) -> Result<CardDb, DbError> {
        CardDb::with_keywords(cards, Vec::new())
    }

    /// A database with the prelude's keyword definitions (`tcg_lang::Prelude::keywords`).
    pub fn with_keywords(
        mut cards: Vec<CardDef>,
        keywords: Vec<(String, Vec<tcg_ir::Ability>)>,
    ) -> Result<CardDb, DbError> {
        if u32::try_from(cards.len()).is_err() {
            return Err(DbError::TooManyCards);
        }
        for c in &mut cards {
            c.normalize();
            if let Some(b) = &mut c.back {
                b.normalize();
            }
            if let Some(a) = &mut c.adventure {
                a.normalize();
            }
            if let Some(p) = &mut c.prototype {
                p.normalize();
            }
            if let Some((b, _)) = &mut c.bestow {
                b.normalize();
            }
            if let Some(p) = &mut c.prepare {
                p.normalize();
            }
            for h in &mut c.halves {
                h.normalize();
            }
        }
        // 712: back faces become definitions of their own (their abilities refer to them).
        let printed = cards.len();
        let mut back = alloc::vec![None; printed];
        for i in 0..printed {
            if let Some(b) = cards[i].back.clone() {
                back[i] = Some(CardId(cards.len() as u32));
                cards.push(*b);
            }
        }
        // 716.2: an Adventure is a definition of its own too (its spell refers to it).
        let mut adventure = alloc::vec![None; printed];
        for i in 0..printed {
            if let Some(a) = cards[i].adventure.clone() {
                adventure[i] = Some(CardId(cards.len() as u32));
                cards.push(*a);
            }
        }
        // 702.103b: and a bestowed card's characteristics.
        let mut bestow = alloc::vec![None; printed];
        for i in 0..printed {
            if let Some((b, _)) = cards[i].bestow.clone() {
                bestow[i] = Some(CardId(cards.len() as u32));
                cards.push(*b);
            }
        }
        // 719.2: and a prototype's alternative characteristics.
        let mut prototype = alloc::vec![None; printed];
        for i in 0..printed {
            if let Some(p) = cards[i].prototype.clone() {
                prototype[i] = Some(CardId(cards.len() as u32));
                cards.push(*p);
            }
        }
        // 723.2: and a preparation card's prepare spell (the characteristics of its copies).
        let mut prepare = alloc::vec![None; printed];
        for i in 0..printed {
            if let Some(p) = cards[i].prepare.clone() {
                prepare[i] = Some(CardId(cards.len() as u32));
                cards.push(*p);
            }
        }
        // 709.1: so are a split card's halves.
        let mut halves = alloc::vec![None; printed];
        for i in 0..printed {
            if let [a, b] = cards[i].halves.as_slice() {
                let (a, b) = (a.clone(), b.clone());
                halves[i] = Some((CardId(cards.len() as u32), CardId(cards.len() as u32 + 1)));
                cards.push(a);
                cards.push(b);
            }
        }
        // 111.1: token definitions in programs become cards of their own: the cards' abilities
        // (hidden ones included) and the keywords' (living weapon's Germ).
        let mut tokens: Vec<CardDef> = Vec::new();
        let in_keywords = keywords.iter().flat_map(|(_, abilities)| abilities.iter());
        // Every program, also those inside static rules (a prevention's `:then`, a replacement's
        // `instead`), effects and granted abilities: a token made only there had no card and
        // nothing was created (Hostility; found by XMage).
        for a in cards.iter().flat_map(|c| c.abilities.iter()).chain(in_keywords) {
            let mut progs = Vec::new();
            nested_programs(a, &mut progs);
            for p in progs {
                token_defs(&p.body, &mut tokens);
            }
        }
        let generated = printed;
        let first_token = cards.len();
        for mut t in tokens {
            t.normalize();
            if !cards.contains(&t) {
                cards.push(t);
            }
        }
        // 111.10i, 701.27a: a double-faced token's back face is a definition of its own too (an
        // Incubator's Phyrexian Token): without it, transforming the token does nothing (701.27d).
        for i in first_token..cards.len() {
            if let Some(b) = cards[i].back.clone() {
                let mut b = *b;
                b.normalize();
                back.resize(i + 1, None);
                back[i] = Some(CardId(cards.len() as u32));
                cards.push(b);
            }
        }
        let mut keyword_holders = Vec::new();
        for (k, abilities) in &keywords {
            if abilities.iter().any(|a| matches!(a.unhidden(), tcg_ir::Ability::Activated { .. })) {
                keyword_holders.push((k.clone(), CardId(cards.len() as u32)));
                cards.push(CardDef {
                    name: alloc::format!("keyword {k}"),
                    oracle_id: None,
                    mana_cost: None,
                    supertypes: Vec::new(),
                    types: Vec::new(),
                    subtypes: Vec::new(),
                    power: None,
                    toughness: None,
                    colors: Vec::new(),
                    loyalty: None,
                    abilities: abilities.clone(),
                    back: None,
                    adventure: None,
                    prototype: None,
                    bestow: None,
                    prepare: None,
                    modal: false,
                    halves: Vec::new(),
                });
            }
        }
        let blank = CardId(cards.len() as u32);
        cards.push(CardDef {
            name: String::new(),
            oracle_id: None,
            mana_cost: None,
            supertypes: Vec::new(),
            types: Vec::new(),
            subtypes: Vec::new(),
            power: None,
            toughness: None,
            colors: Vec::new(),
            loyalty: None,
            abilities: Vec::new(),
            back: None,
            adventure: None,
            prototype: None,
            bestow: None,
            prepare: None,
            modal: false,
            halves: Vec::new(),
        });
        if u32::try_from(cards.len()).is_err() {
            return Err(DbError::TooManyCards);
        }
        let mut supported: Vec<Result<(), String>> = cards.iter().map(|c| gate(c, &keywords)).collect();
        // A double-faced card is supported when both faces are.
        for (i, b) in back.iter().enumerate() {
            if let Some(b) = b
                && let Err(e) = supported[b.0 as usize].clone()
                && supported[i].is_ok()
            {
                supported[i] = Err(alloc::format!("back face: {e}"));
            }
        }
        // A split card is supported when both halves are.
        for (i, h) in halves.iter().enumerate() {
            if let Some((a, b)) = h {
                for x in [a, b] {
                    if let Err(e) = supported[x.0 as usize].clone()
                        && supported[i].is_ok()
                    {
                        supported[i] = Err(alloc::format!("split half: {e}"));
                    }
                }
            }
        }
        // A preparation card is supported when its prepare spell is.
        for (i, a) in prepare.iter().enumerate() {
            if let Some(a) = a
                && let Err(e) = supported[a.0 as usize].clone()
                && supported[i].is_ok()
            {
                supported[i] = Err(alloc::format!("prepare spell: {e}"));
            }
        }
        // An adventurer card is supported when its Adventure is.
        for (i, a) in adventure.iter().enumerate() {
            if let Some(a) = a
                && let Err(e) = supported[a.0 as usize].clone()
                && supported[i].is_ok()
            {
                supported[i] = Err(alloc::format!("adventure: {e}"));
            }
        }
        let identity = cards.iter().map(color_identity).collect();
        back.resize(cards.len(), None);
        adventure.resize(cards.len(), None);
        prototype.resize(cards.len(), None);
        bestow.resize(cards.len(), None);
        prepare.resize(cards.len(), None);
        halves.resize(cards.len(), None);
        let mut h = SipHasher128::default();
        // The stable encoding (`derive(Canon)`, master plan step 4), never `Debug` text.
        cards.canon(&mut h);
        keywords.canon(&mut h);
        let spend_rules = cards
            .iter()
            .map(|c| {
                c.abilities.iter().any(|a| match a.unhidden() {
                    tcg_ir::Ability::Static { rules, .. } => rules.iter().any(|r| {
                        matches!(r, tcg_ir::Rule::Affect { mods, .. }
                            if mods.iter().any(|m| matches!(m, tcg_ir::Mod::SpendOnlyFrom(_))))
                    }),
                    _ => false,
                })
                // 107.4h: an {S} anywhere in its costs: which unit of a color pays it (from a snow
                // source or not) matters.
                || {
                    let mut says = Says::default();
                    tcg_ir::visit_card(c, &mut says);
                    says.snow
                }
            })
            .collect();
        let mana_growth = cards
            .iter()
            .map(|c| {
                c.abilities
                    .iter()
                    .map(|a| {
                        matches!(a.unhidden(), tcg_ir::Ability::Triggered { pattern, program, .. }
                            if matches!(pattern.kind, tcg_ir::EventKind::Tap | tcg_ir::EventKind::AddMana)
                                && grows_mana(&program.body))
                    })
                    .collect()
            })
            .collect();
        fn in_library(set: &tcg_ir::Expr) -> bool {
            match set {
                tcg_ir::Expr::Union(sets) => sets.iter().any(in_library),
                tcg_ir::Expr::Objects { zones, .. } => zones.contains(&tcg_ir::ZoneName::Library),
                _ => false,
            }
        }
        let library_rules = cards
            .iter()
            .map(|c| {
                c.abilities.iter().any(|a| match a.unhidden() {
                    tcg_ir::Ability::Static { rules, .. } => {
                        rules.iter().any(|r| matches!(r, tcg_ir::Rule::Affect { set, .. } if in_library(set)))
                    }
                    _ => false,
                })
            })
            .collect();
        // 205.3m: the creature types are the rules' list, not the subtypes found on creature cards
        // (an artifact creature's "Equipment" isn't one: reconfigure cards; census g3 found it
        // through "loses all creature types").
        let mut creature_types: Vec<String> = tcg_ir::CREATURE_TYPES.iter().map(|s| String::from(*s)).collect();
        let in_exile = |a: &tcg_ir::Ability| matches!(a.unhidden(), tcg_ir::Ability::Triggered { opts, .. } if opts.zone == Some(tcg_ir::ZoneName::Exile));
        let exile_triggers: Vec<bool> = cards
            .iter()
            .map(|c| {
                c.abilities.iter().any(|a| match a.unhidden() {
                    tcg_ir::Ability::Keyword(k, _) => {
                        keywords.iter().find(|(n, _)| n == k).is_some_and(|(_, abs)| abs.iter().any(in_exile))
                    }
                    other => in_exile(other),
                })
            })
            .collect();
        // What each card's abilities say, anywhere in them.
        let says_of = |abilities: &[tcg_ir::Ability]| {
            let mut says = Says::default();
            abilities.iter().for_each(|a| a.visit(&mut says));
            says
        };
        let says: Vec<Says> = cards.iter().map(|c| says_of(&c.abilities)).collect();
        // 603.11: written on it, granted by it, or in a keyword it names (miracle), anywhere in it.
        let drawn_keywords: Vec<&str> =
            keywords.iter().filter(|(_, abs)| says_of(abs).as_it_happens).map(|(n, _)| n.as_str()).collect();
        let draw_abilities: Vec<bool> =
            says.iter().map(|s| s.as_it_happens || drawn_keywords.iter().any(|k| s.keywords.contains(*k))).collect();
        creature_types.sort();
        creature_types.dedup();
        // 702.145: the cards that have, or give, daybound or nightbound (a game without one never
        // watches its permanents for day and night: `Game::day_night_game`).
        let day_night =
            says.iter().map(|s| s.keywords.contains("daybound") || s.keywords.contains("nightbound")).collect();
        // 608.2i: the kinds of events some card looks back at.
        let mut looks_back = LooksBack::default();
        for c in &cards {
            kinds_looked_back_at(&c.abilities, &mut looks_back);
        }
        for (_, abs) in &keywords {
            kinds_looked_back_at(abs, &mut looks_back);
        }
        Ok(CardDb {
            looks_back,
            day_night,
            creature_types,
            exile_triggers,
            draw_abilities,
            hash: h.finish(),
            cards,
            supported,
            keywords,
            generated,
            back,
            adventure,
            prototype,
            bestow,
            prepare,
            halves,
            identity,
            spend_rules,
            library_rules,
            mana_growth,
            keyword_holders,
            blank,
        })
    }

    /// 608.2i: the kinds of events some card looks back at (`kinds_looked_back_at`).
    pub(crate) fn looks_back(&self) -> &alloc::collections::BTreeSet<tcg_ir::EventKind> {
        &self.looks_back.kinds
    }

    /// 608.2: whether a spell's resolution is recorded (a `KeywordAction` "resolve" by its
    /// controller, on the spell): only when some card's pattern reads it, so other games' event
    /// counts (and state hashes) are unchanged.
    pub(crate) fn resolution_recorded(&self) -> bool {
        self.looks_back.resolution
    }

    /// 608.2: whether an ability's resolution is recorded (`cast::ABILITY_RESOLVED`): only when
    /// some card asks how many times its ability has resolved this turn.
    pub(crate) fn ability_resolution_recorded(&self) -> bool {
        self.looks_back.ability_resolution
    }

    /// 205.3m: the creature types of the database's creature cards, sorted (the domain of
    /// "choose a creature type").
    pub fn creature_types(&self) -> Vec<String> {
        self.creature_types.clone()
    }

    /// 205.3m: whether a subtype is a creature type (of this database's cards).
    pub fn is_creature_type(&self, s: &str) -> bool {
        self.creature_types.binary_search_by(|t| t.as_str().cmp(s)).is_ok()
    }

    /// The card a token definition was registered as.
    pub(crate) fn token_id(&self, def: &CardDef) -> Option<CardId> {
        let mut d = def.clone();
        d.normalize();
        self.cards.iter().position(|c| *c == d).map(|i| CardId(i as u32))
    }

    /// 702.29: whether a card definition holds a cycling keyword's ability (cycling,
    /// typecycling: the keywords whose names end in "cycling").
    pub(crate) fn is_cycling_holder(&self, card: CardId) -> bool {
        self.keyword_holders.iter().any(|(n, c)| *c == card && n.ends_with("cycling"))
    }

    /// Whether a definition holds a keyword's abilities (a keyword ability's cost may read the
    /// instance's arguments).
    pub(crate) fn is_keyword_holder(&self, card: CardId) -> bool {
        self.keyword_holders.iter().any(|(_, c)| *c == card)
    }

    /// Whether a definition is a keyword's holder of that kind (`ability-cost-reduction :kind`): the
    /// keyword itself, its variants named `KIND-…` (702.6c "Equip [quality]" as `equip-quality`), and for
    /// cycling every cycling keyword (702.29f: typecycling abilities are cycling abilities).
    pub(crate) fn holds_keyword_kind(&self, card: CardId, kind: &str) -> bool {
        if kind == "cycling" {
            return self.is_cycling_holder(card);
        }
        self.keyword_holders
            .iter()
            .any(|(n, c)| *c == card && (n == kind || n.strip_prefix(kind).is_some_and(|r| r.starts_with('-'))))
    }

    /// The definition with no characteristics.
    pub(crate) fn blank(&self) -> CardId {
        self.blank
    }

    /// The generated definition holding a keyword's abilities, if it has activated ones.
    pub(crate) fn keyword_holder(&self, name: &str) -> Option<CardId> {
        self.keyword_holders.iter().find(|(n, _)| n == name).map(|x| x.1)
    }

    /// 603.11: whether a card has, or gives, an ability done as a card is drawn (miracle, 702.94a).
    pub(crate) fn draw_abilities(&self, card: CardId) -> bool {
        self.draw_abilities.get(card.0 as usize).copied().unwrap_or(false)
    }

    /// 113.6: whether a card has a triggered ability that functions in exile.
    pub(crate) fn exile_triggers(&self, card: CardId) -> bool {
        self.exile_triggers.get(card.0 as usize).copied().unwrap_or(false)
    }

    /// A keyword's prelude definition; empty for intrinsic keywords (read by procedures).
    pub(crate) fn keyword(&self, name: &str) -> &[tcg_ir::Ability] {
        self.keywords.iter().find(|(n, _)| n == name).map_or(&[], |(_, a)| a.as_slice())
    }

    pub fn len(&self) -> u32 {
        self.cards.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn get(&self, id: CardId) -> Option<&CardDef> {
        self.cards.get(id.0 as usize)
    }

    pub(crate) fn def(&self, id: CardId) -> &CardDef {
        &self.cards[id.0 as usize]
    }

    pub fn find(&self, name: &str) -> Option<CardId> {
        self.cards.iter().position(|c| c.name == name).map(|i| CardId(i as u32))
    }

    /// `Err(why)` if the card uses rules this engine doesn't implement.
    pub fn support(&self, id: CardId) -> Option<&Result<(), String>> {
        self.supported.get(id.0 as usize)
    }

    pub fn hash(&self) -> Hash128 {
        self.hash
    }
}

/// Keywords kernel procedures read (arch: language.prelude.keywords) that are implemented.
pub(crate) const INTRINSIC: [&str; 10] = [
    "first-strike",
    "double-strike",
    "lifelink",
    "haste",
    "trample",
    "deathtouch",
    "vigilance",
    // 702.80, 702.90: read by the damage results (120.3b, 120.3d).
    "wither",
    "infect",
    // 702.8: read by the casting timing check (601.3).
    "flash",
];

/// K3: lands, creatures, artifacts, enchantments, instants and sorceries; spell, activated and
/// static abilities and keywords in the IR v2 K3 subset. A basic land's mana ability comes from its
/// subtype (305.6).
fn gate(c: &CardDef, keywords: &[(String, Vec<tcg_ir::Ability>)]) -> Result<(), String> {
    use tcg_ir::{Ability, Mod, Rule};
    for t in &c.types {
        // 308.1: a kindred card is cast and resolves as its other card type; its subtypes are
        // creature types (308.2), which the engine knows (205.3m). Battles aren't built.
        if matches!(t, CardType::Battle) {
            return Err(alloc::format!("card type {} (K5+)", t.name()));
        }
    }
    // 107.4e, 107.4f: Phyrexian symbols with hybrid ones would need life payment inside the
    // hybrid matching (no greedy order is exact); not offered.
    if let Some(m) = c.mana_cost
        && m.phyrexian != [0; 5]
        && (m.hybrid != [0; 10] || m.twobrid != [0; 5])
    {
        return Err("Phyrexian and hybrid symbols in one cost".into());
    }
    // 604.3: a characteristic-defining ability gives a */* creature its power and toughness.
    let cda = c.abilities.iter().any(|a| match a {
        tcg_ir::Ability::Static { rules, .. } => rules.iter().any(|r| match r {
            tcg_ir::Rule::Affect { mods, .. } => mods.iter().any(|m| matches!(m, tcg_ir::Mod::CdaPt(..))),
            _ => false,
        }),
        _ => false,
    });
    if c.has_type(CardType::Creature) && (c.power.is_none() || c.toughness.is_none()) && !cda {
        return Err("creature without printed power/toughness".into());
    }
    // 709.5: split permanents are Rooms (both halves Room enchantments); others aren't built.
    if !c.halves.is_empty() {
        let spell = |h: &CardDef| h.has_type(CardType::Instant) || h.has_type(CardType::Sorcery);
        let room = |h: &CardDef| h.subtypes.iter().any(|s| s == "room");
        if !(c.halves.iter().all(spell) || c.halves.iter().all(room)) {
            return Err("a split permanent other than a Room (709.5)".into());
        }
        return Ok(());
    }
    let spell_card = c.has_type(CardType::Instant) || c.has_type(CardType::Sorcery);
    let spells = c.abilities.iter().filter(|a| matches!(a, Ability::Spell(p) if p.header.via.is_none())).count();
    if spell_card && spells != 1 {
        return Err("an instant or sorcery needs exactly one spell ability".into());
    }
    if !spell_card && spells > 0 {
        return Err("a permanent card with a spell ability".into());
    }
    // 702.177a, 702.193a: "only once" is kept on the stack path; a mana ability doesn't use the stack
    // (605.3a), so an exhaust or power-up mana ability (Loot, the Pathfinder) would be activated again.
    for a in &c.abilities {
        if let Ability::Activated { opts, program, .. } = a.unhidden()
            && (opts.exhaust || opts.power_up)
            && crate::cast::is_mana_ability(program)
        {
            return Err("an exhaust or power-up mana ability (702.177a, 605.3a): its \"only once\" isn't kept".into());
        }
    }
    // Every trigger pattern it has must be one the kernel can match (triggers/mod.rs, triggerable):
    // its triggered abilities, the delayed triggers its effects create, and trigger modifiers.
    let pattern_ok = |p: &tcg_ir::EventPattern| -> Result<(), String> {
        if crate::triggers::triggerable(p.kind) {
            Ok(())
        } else {
            Err(alloc::format!("a trigger on {:?} events, which never trigger", p.kind))
        }
    };
    for a in &c.abilities {
        match a.unhidden() {
            Ability::Triggered { pattern, .. } => pattern_ok(pattern)?,
            Ability::Static { rules, .. } => {
                for r in rules {
                    if let Rule::TriggerMod { pattern: Some(pattern), .. } = r {
                        pattern_ok(pattern)?;
                    }
                }
            }
            _ => {}
        }
    }
    for p in programs(c) {
        let mut bad = Ok(());
        walk(&p.body, &mut |s| {
            if let tcg_ir::Stmt::Delayed { pattern, .. } = s
                && bad.is_ok()
            {
                bad = pattern_ok(pattern);
            }
        });
        bad?;
    }
    // A given cost is folded only by a payment during resolution (interp/exec.rs, start_pay), or
    // an activation (a keyword's cost parameter, fixed with the instance's arguments).
    let given = |c: &tcg_ir::Cost| c.parts.iter().any(|p| matches!(p, tcg_ir::CostPart::Given(_)));
    for a in c.abilities.iter().chain(
        c.abilities
            .iter()
            .filter_map(|a| match a {
                Ability::Keyword(k, _) => keywords.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_slice()),
                _ => None,
            })
            .flatten(),
    ) {
        match a.unhidden() {
            Ability::AdditionalCost(cost) if given(cost) => {
                return Err("a given cost outside a resolving payment".into());
            }
            _ => {}
        }
    }
    let known = |k: &str| INTRINSIC.contains(&k) || keywords.iter().any(|(n, _)| n == k);
    let rules_ok = |rules: &[Rule]| -> Result<(), String> {
        for r in rules {
            if let Rule::Affect { mods, .. } = r {
                for m in mods {
                    if let Mod::AddAbility(a) = m
                        && !matches!(a.as_ref(), Ability::Keyword(k, _) if known(k))
                    {
                        return Err("granting abilities other than keywords (K4)".into());
                    }
                    // 707.9b: only the exceptions the projection applies (chars/copy.rs, CopyOf).
                    if let Mod::CopyOf(_, except) = m
                        && except.iter().any(|x| {
                            !matches!(
                                x,
                                Mod::AddSubtypes(_)
                                    | Mod::AddTypes(_)
                                    | Mod::RemoveSupertypes(_)
                                    | Mod::GrantOwn(..)
                                    | Mod::AddAbility(_)
                                    | Mod::SetBasePt(tcg_ir::Expr::Int(_), tcg_ir::Expr::Int(_))
                            )
                        })
                    {
                        return Err("a copy exception other than added types, subtypes or abilities".into());
                    }
                }
            }
        }
        Ok(())
    };
    // Effects programs create (a granted keyword is checked like a static's) and the tokens
    // they create: a card is supported only if everything it can make is.
    for p in programs(c) {
        let mut rules = Vec::new();
        let mut tokens = Vec::new();
        walk(&p.body, &mut |s| {
            if let tcg_ir::Stmt::Effect { rules: r, .. } | tcg_ir::Stmt::Verb(tcg_ir::Verb::Move { is: r, .. }) = s {
                rules.extend(r.iter().cloned());
            }
        });
        token_defs(&p.body, &mut tokens);
        // 111.3: tokens whose power and toughness the creating effect gives (`:pt`).
        let mut sized: Vec<CardDef> = Vec::new();
        walk(&p.body, &mut |s| {
            if let tcg_ir::Stmt::Verb(v) = s
                && let tcg_ir::Verb::CreateTokens { def, pt: Some(_), .. } = unwrap_counters(v)
            {
                sized.push((**def).clone());
            }
        });
        rules_ok(&rules)?;
        for t in &tokens {
            let checked = if sized.contains(t) {
                let mut x = t.clone();
                x.power = x.power.or(Some(0));
                x.toughness = x.toughness.or(Some(0));
                x
            } else {
                t.clone()
            };
            gate(&checked, keywords).map_err(|e| alloc::format!("token {}: {e}", t.name))?;
        }
    }
    // 707.9b: a token copy's exceptions are applied with its copiable values; others would do nothing.
    for p in programs(c) {
        let mut bad = false;
        walk(&p.body, &mut |s| {
            if let tcg_ir::Stmt::Verb(tcg_ir::Verb::CreateTokenCopy { except, .. }) = s {
                bad |= !except.iter().all(crate::chars::copiable_exception);
            }
        });
        if bad {
            return Err("a token copy's exception that isn't a copiable value (707.9b)".into());
        }
    }
    // 610.3: "until this leaves the battlefield": an instant or sorcery is never there, so what its
    // spell exiles that way would never return.
    for a in &c.abilities {
        if let Ability::Spell(p) = a {
            let mut until = false;
            walk(&p.body, &mut |s| {
                until |= matches!(s, tcg_ir::Stmt::Verb(tcg_ir::Verb::ExileUntil(_)));
            });
            if until {
                return Err("`exile-until` in a spell, which never is on the battlefield (610.3)".into());
            }
            // 802.2a: "defending player" with no attacker means the player `this` attacks; a spell
            // never attacks, and with several defending players the value would be none.
            let mut says = Says::default();
            p.visit(&mut says);
            if says.defending_player {
                return Err("`(defending-player)` without an attacker in a spell, which never attacks (802.2a)".into());
            }
        }
    }
    // 702.96a, 118.9: a spell's text for a named alternative cost needs the card to have that cost.
    let labels: Vec<&str> = c
        .abilities
        .iter()
        .chain(
            c.abilities
                .iter()
                .filter_map(|a| match a {
                    Ability::Keyword(k, _) => keywords.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_slice()),
                    _ => None,
                })
                .flatten(),
        )
        .filter_map(|a| match a.unhidden() {
            Ability::Static { rules, .. } => Some(rules),
            _ => None,
        })
        .flatten()
        .filter_map(|r| match r {
            Rule::Affect { mods, .. } => Some(mods),
            _ => None,
        })
        .flatten()
        .filter_map(|m| match m {
            Mod::AltCostNamed { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    for a in &c.abilities {
        if let Ability::Spell(p) = a
            && let Some(via) = &p.header.via
            && !labels.contains(&via.as_str())
        {
            return Err(alloc::format!(
                "a spell text for the alternative cost {via}, which the card doesn't have (118.9)"
            ));
        }
    }
    // 601.2f, 113.6g: a permanent card's own cost change, or "can't be countered", functions on the
    // stack only when it says so (`:zone stack`); on the battlefield it never applies to the spell.
    let permanent = !c.has_type(CardType::Instant) && !c.has_type(CardType::Sorcery);
    let this = |e: &tcg_ir::Expr| matches!(e, tcg_ir::Expr::This);
    for a in &c.abilities {
        if let Ability::Static { opts, rules } = a.unhidden()
            && permanent
            && opts.zone.is_none()
            && !opts.anywhere
            && rules.iter().any(|r| match r {
                Rule::CostChange { spells: tcg_ir::Pred::Is(e), .. }
                | Rule::CostAdd { spells: tcg_ir::Pred::Is(e), .. } => this(e),
                Rule::Affect { set, mods } => this(set) && mods.iter().any(|m| matches!(m, Mod::CantBeCountered)),
                _ => false,
            })
        {
            return Err(
                "a permanent card's own cost change or \"can't be countered\" without `:zone stack` (601.2f, 113.6g)"
                    .into(),
            );
        }
    }
    for a in &c.abilities {
        match a.unhidden() {
            // 602.5d, 605.1b: an activation restriction a mana ability's activation doesn't check.
            Ability::Activated { program, opts, .. }
                if (opts.sorcery || opts.castable) && !opts.loyalty && crate::cast::is_mana_ability(program) =>
            {
                return Err("`:sorcery` or `:castable` on a mana ability, which isn't checked (602.5d, 605.1b)".into());
            }
            // 603.2h, 605.1b: a triggered mana ability resolves at once, without the trigger limits.
            Ability::Triggered { pattern, opts, program }
                if (opts.once_each_turn || opts.do_once)
                    && matches!(pattern.kind, tcg_ir::EventKind::Tap | tcg_ir::EventKind::AddMana)
                    && crate::cast::is_mana_ability(program) =>
            {
                return Err(
                    "\"only once each turn\" on a triggered mana ability, which isn't checked (603.2h, 605.1b)".into(),
                );
            }
            // `mana_abilities` reads the battlefield only: such an ability could never be activated.
            Ability::Activated { program, opts, .. }
                if opts.zone.is_some_and(|z| z != tcg_ir::ZoneName::Battlefield)
                    && !opts.loyalty
                    && crate::cast::is_mana_ability(program) =>
            {
                return Err("a mana ability outside the battlefield (605.1a)".into());
            }
            // 605.3a: a mana ability's cost, and a `static :ignore` cost, are paid without the casting
            // path's folding: an X or a choice of cost in them would never be announced (paying them
            // reached `unreachable!`, step 1d).
            Ability::Activated { cost, program, opts }
                if !opts.loyalty && crate::cast::is_mana_ability(program) && unfolded(cost) =>
            {
                return Err("an X or a choice of cost in a mana ability's cost (605.3a)".into());
            }
            Ability::Static { opts, .. } if opts.ignore.as_ref().is_some_and(unfolded) => {
                return Err("an X or a choice of cost in a cost to ignore a rule (116.2d)".into());
            }
            Ability::Activated { .. } => {}
            Ability::Keyword(k, _) if !known(k) => return Err(alloc::format!("keyword {k} (not implemented yet)")),
            Ability::Static { rules, .. } => rules_ok(rules)?,
            _ => {}
        }
    }
    Ok(())
}

/// Cost parts only the casting and activation path folds before paying: X in generic mana, "exile X
/// cards", and a choice between costs (601.2b, 601.2f).
fn unfolded(cost: &tcg_ir::Cost) -> bool {
    use tcg_ir::CostPart;
    cost.parts.iter().any(|p| matches!(p, CostPart::GenericMana(_) | CostPart::ExileX { .. } | CostPart::OneOf(_)))
}

/// Every statement in a program body, nested ones and delayed triggers' programs included.
fn walk(stmts: &[tcg_ir::Stmt], f: &mut dyn FnMut(&tcg_ir::Stmt)) {
    use tcg_ir::Stmt;
    for s in stmts {
        f(s);
        match s {
            Stmt::As { stmt, .. } => walk(core::slice::from_ref(stmt), f),
            Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => walk(body, f),
            Stmt::If { then, otherwise, .. } => {
                walk(then, f);
                walk(otherwise, f);
            }
            Stmt::Delayed { program, .. } | Stmt::Reflexive { program } => walk(&program.body, f),
            _ => {}
        }
    }
}

/// The bodies of a card's programs (spell, activated and triggered abilities).
fn programs(c: &CardDef) -> impl Iterator<Item = &tcg_ir::Program> {
    c.abilities.iter().filter_map(|a| match a.unhidden() {
        tcg_ir::Ability::Spell(p) | tcg_ir::Ability::OpeningHand(p) => Some(p),
        tcg_ir::Ability::Activated { program, .. } | tcg_ir::Ability::Triggered { program, .. } => Some(program),
        _ => None,
    })
}

/// Every program of an ability, recursively: its own, those of the rules it creates (static
/// rules; effects its program creates), and those of abilities it grants.
fn nested_programs<'a>(a: &'a tcg_ir::Ability, out: &mut Vec<&'a tcg_ir::Program>) {
    use tcg_ir::{Ability, Rule};
    fn rules<'a>(rs: &'a [tcg_ir::Rule], out: &mut Vec<&'a tcg_ir::Program>) {
        use tcg_ir::Rule;
        for r in rs {
            match r {
                Rule::Replace {
                    action:
                        tcg_ir::ReplaceAction::Instead(p)
                        | tcg_ir::ReplaceAction::PreventThen(_, p, _)
                        | tcg_ir::ReplaceAction::AsEnters(p),
                    ..
                } => program(p, out),
                Rule::Affect { mods, .. } => {
                    for m in mods {
                        if let tcg_ir::Mod::AddAbility(a) = m {
                            nested_programs(a, out);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    fn program<'a>(p: &'a tcg_ir::Program, out: &mut Vec<&'a tcg_ir::Program>) {
        out.push(p);
        let mut effects: Vec<&'a [tcg_ir::Rule]> = Vec::new();
        walk_ref(&p.body, &mut effects);
        for rs in effects {
            rules(rs, out);
        }
    }
    // The rules of the effects a program's statements create.
    fn walk_ref<'a>(stmts: &'a [tcg_ir::Stmt], out: &mut Vec<&'a [tcg_ir::Rule]>) {
        use tcg_ir::Stmt;
        for s in stmts {
            match s {
                Stmt::Effect { rules, .. } => out.push(rules),
                // 611.2e
                Stmt::Verb(tcg_ir::Verb::Move { is, .. }) => out.push(is),
                Stmt::As { stmt, .. } => walk_ref(core::slice::from_ref(stmt), out),
                Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => walk_ref(body, out),
                Stmt::If { then, otherwise, .. } => {
                    walk_ref(then, out);
                    walk_ref(otherwise, out);
                }
                Stmt::Delayed { program, .. } | Stmt::Reflexive { program } => walk_ref(&program.body, out),
                _ => {}
            }
        }
    }
    match a.unhidden() {
        Ability::Spell(p) | Ability::OpeningHand(p) => program(p, out),
        Ability::Activated { program: p, .. } | Ability::Triggered { program: p, .. } => program(p, out),
        Ability::Static { rules: rs, .. } => rules(rs, out),
        _ => {}
    }
    let _: Option<&Rule> = None;
}

/// The token verb inside a "with counters" one (122.6): the same token definition.
pub(crate) fn unwrap_counters(v: &tcg_ir::Verb) -> &tcg_ir::Verb {
    match v {
        tcg_ir::Verb::CreateTokensWithCounters { create, .. } => create,
        v => v,
    }
}

/// Token definitions in program statements (111.1), and the characteristics listed for a card put onto
/// the battlefield face down (708.2).
fn token_defs(stmts: &[tcg_ir::Stmt], out: &mut Vec<CardDef>) {
    walk(stmts, &mut |s| {
        if let tcg_ir::Stmt::Verb(v) = s
            && let tcg_ir::Verb::CreateTokens { def, .. }
            | tcg_ir::Verb::CreateEmblem { def, .. }
            | tcg_ir::Verb::Move { down_as: Some(def), .. } = unwrap_counters(v)
            && !out.contains(def)
        {
            out.push((**def).clone());
        }
    });
}

/// 903.4: a card's color identity: the colors of the mana symbols in its mana cost and rules text
/// (the mana costs anywhere in its definition: ability costs, keyword costs, mana it adds, 107.4e
/// hybrid and 107.4f Phyrexian symbols counting their colors), its color indicator, and its other
/// faces' (back face, Adventure, halves: 903.4d-e). Read from every mana cost in the definition
/// (`Says::symbols`).
/// - Not counted: tokens the card creates (their text is reminder text, 903.4c: a Treasure's "add
///   one mana of any color"), and "one mana of any color" (no mana symbol; a choice among all five
///   colors is that).
/// - Recorded bound: a choice among fewer colors counts its colors ("{R} or {G}").
pub(crate) fn color_identity(c: &CardDef) -> u8 {
    let mut says = Says::default();
    tcg_ir::visit_card(c, &mut says);
    let mut bits = says.symbols;
    // "If {R}{W} was spent to cast it" (Mythos of Vadrok, Court Hussar): the symbols are printed in its
    // text; `(mana-spent X COLOR)` is how they're written. ("Three white mana" has none, but such a
    // card is of that color already: adamant.)
    // (All five colors named is no symbol printed: "three mana of the same color", Clockwork Servant.)
    if says.spent.count_ones() < 5 {
        bits |= says.spent;
    }
    // 204: a color indicator (or stated colors) on the card or a face of it.
    let mut faces: Vec<&CardDef> = alloc::vec![c];
    faces.extend(c.back.as_deref());
    faces.extend(c.adventure.as_deref());
    faces.extend(c.halves.iter());
    for f in faces {
        for &k in &f.colors {
            if k < 5 {
                bits |= 1 << k;
            }
        }
    }
    bits
}

/// Whether a triggered ability's effect can make more mana available: it adds mana, untaps something
/// (a source then used again), or moves something (a land put onto the battlefield: a new source). A
/// token it creates with a mana ability (a Treasure) carries `AddMana` in its definition; one without
/// (Forbidden Orchard's Spirit, for an opponent) adds no source; a token copy (of a land?) may.
/// Read from the statements as written, anywhere in them (an `if`, a `may`); what it can't rule out
/// counts. (Run once per ability, as the database is built: `CardDb::trigger_grows_mana`.)
fn grows_mana(stmts: &[tcg_ir::Stmt]) -> bool {
    let mut says = Says::default();
    stmts.iter().for_each(|s| s.visit(&mut says));
    says.grows_mana
}

/// 608.2i: the kinds of events these abilities look back at (`this-turn`, `last-turn`, `:nth`).
fn kinds_looked_back_at(abilities: &[tcg_ir::Ability], out: &mut LooksBack) {
    let mut says = Says::default();
    abilities.iter().for_each(|a| a.visit(&mut says));
    out.kinds.extend(core::mem::take(&mut says.looked_back));
    // 608.2: a pattern on spells resolving (`:action resolve`): the resolution is then recorded
    // (`resolution_recorded`), as an event only games with such a card have.
    out.resolution |= says.resolving;
    out.ability_resolution |= says.times_resolved;
    // 732.2: once a card can make it day or night, the untap step looks back at the spells cast during
    // the previous turn.
    if says.day_night() {
        out.kinds.insert(tcg_ir::EventKind::Cast);
    }
}

/// What some IR says, anywhere in it: in the abilities it grants (hidden or not) and in the
/// definitions of the tokens and emblems it makes. Read from its typed parts (`tcg_ir::Visit`),
/// never from its `Debug` text; each use reads the facts it needs (arch: engine.db.model).
#[derive(Default)]
struct Says {
    /// The keywords it names (`Ability::Keyword`).
    keywords: alloc::collections::BTreeSet<String>,
    /// 603.11: a trigger that runs as its event happens (`TriggerOpts::as_it_happens`).
    as_it_happens: bool,
    /// 608.2i: the kinds of events it looks back at: a pattern this turn, last turn or this game,
    /// and the pattern of an `:nth` trigger (the Nth event of the turn).
    looked_back: alloc::collections::BTreeSet<tcg_ir::EventKind>,
    /// 608.2: a pattern on spells resolving (`:action resolve`).
    resolving: bool,
    /// `Expr::TimesResolvedThisTurn`.
    times_resolved: bool,
    /// 732: it reads or makes day and night (`IsDayNight`, `BecomeDayNight`).
    reads_day_night: bool,
    /// 802.2a: `Expr::DefendingPlayer`.
    defending_player: bool,
    /// What can make more mana available (`grows_mana`): it adds mana or triggers on mana added,
    /// untaps, moves something (triggers on a move, binds moved objects), or makes a token copy.
    grows_mana: bool,
    /// 107.4h: a mana cost with {S}, anywhere (in tokens too).
    snow: bool,
    /// 903.4: the colors of its mana symbols (costs, mana it adds, a choice among fewer than five
    /// colors), outside the tokens it creates (903.4c).
    symbols: u8,
    /// The colors `(mana-spent X COLOR)` names, outside the tokens it creates.
    spent: u8,
    /// How deep inside a `CreateTokens` definition the walk is.
    in_tokens: u32,
}

impl Says {
    /// 702.145, 732: it has or gives daybound or nightbound, or reads or makes day and night.
    fn day_night(&self) -> bool {
        self.reads_day_night || self.keywords.contains("daybound") || self.keywords.contains("nightbound")
    }
}

impl tcg_ir::Visitor for Says {
    fn card(&mut self, c: &CardDef) {
        tcg_ir::visit_card(c, self);
    }
    fn token(&mut self, c: &CardDef) {
        self.in_tokens += 1;
        tcg_ir::visit_card(c, self);
        self.in_tokens -= 1;
    }
    fn binds(&mut self, kinds: &[tcg_ir::BindKind]) {
        self.grows_mana |= kinds.contains(&tcg_ir::BindKind::Moved);
    }
    fn expr(&mut self, e: &tcg_ir::Expr) {
        use tcg_ir::Expr;
        match e {
            Expr::ThisTurn(p) | Expr::ThisTurnTotal(p, _) | Expr::LastTurn(p) | Expr::ThisGame(p) => {
                // The two patterns of a declared block, and of a control change, are one event.
                let kind = match p.kind {
                    tcg_ir::EventKind::BlockedBy => tcg_ir::EventKind::BlockerDeclared,
                    tcg_ir::EventKind::ControlLost => tcg_ir::EventKind::ControlChanged,
                    k => k,
                };
                self.looked_back.insert(kind);
            }
            Expr::TimesResolvedThisTurn => self.times_resolved = true,
            Expr::IsDayNight(_) => self.reads_day_night = true,
            Expr::DefendingPlayer => self.defending_player = true,
            Expr::ManaSpent(_, Some(c), _) if *c < 5 && self.in_tokens == 0 => self.spent |= 1 << c,
            _ => {}
        }
    }
    fn mana(&mut self, m: &tcg_ir::ManaSpec) {
        // A choice among fewer than five colors names its symbols ("{R} or {G}").
        if let tcg_ir::ManaSpec::OneOf(colors) = m
            && colors.len() < 5
            && self.in_tokens == 0
        {
            for &k in colors.iter().filter(|&&k| k < 5) {
                self.symbols |= 1 << k;
            }
        }
    }
    fn mana_cost(&mut self, m: &tcg_ir::ManaCost) {
        self.snow |= m.snow > 0;
        if self.in_tokens > 0 {
            return;
        }
        // 107.4e, 107.4f: a hybrid or Phyrexian symbol counts its colors.
        for k in 0..5 {
            if m.colored[k] > 0 || m.phyrexian[k] > 0 || m.twobrid[k] > 0 {
                self.symbols |= 1 << k;
            }
        }
        for (&n, &(a, b)) in m.hybrid.iter().zip(&tcg_ir::HYBRID_PAIRS) {
            if n > 0 {
                self.symbols |= (1 << a) | (1 << b);
            }
        }
    }
    fn verb(&mut self, v: &tcg_ir::Verb) {
        use tcg_ir::Verb;
        match v {
            Verb::AddMana { .. }
            | Verb::Untap(_)
            | Verb::Move { .. }
            | Verb::MoveCounters { .. }
            | Verb::CreateTokenCopy { .. } => self.grows_mana = true,
            Verb::BecomeDayNight(_) => self.reads_day_night = true,
            _ => {}
        }
    }
    fn pattern(&mut self, p: &tcg_ir::EventPattern) {
        self.grows_mana |= matches!(p.kind, tcg_ir::EventKind::AddMana | tcg_ir::EventKind::Move);
        self.resolving |= p.action.as_deref() == Some("resolve");
    }
    fn ability(&mut self, a: &tcg_ir::Ability) {
        match a {
            tcg_ir::Ability::Keyword(k, _) => {
                self.keywords.insert(k.clone());
            }
            tcg_ir::Ability::Triggered { pattern, opts, .. } => {
                self.as_it_happens |= opts.as_it_happens;
                if opts.nth.is_some() {
                    self.looked_back.insert(pattern.kind);
                }
            }
            _ => {}
        }
    }
}
