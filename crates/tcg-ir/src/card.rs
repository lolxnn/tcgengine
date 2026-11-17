//! The minimal definition of a card (§10.1).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::fields::{EventKind, EventKindSet, FieldSet};
use crate::hash::{Canon, Sink};

pub type Name = String;

macro_rules! ser {
    ($($item:item)*) => { $(
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        $item
    )* };
}

// ---------------------------------------------------------------------------------------------
// Mana and color

ser! {
/// The six mana types (106.1). Index order is fixed: W U B R G C.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum ManaType { W = 0, U = 1, B = 2, R = 3, G = 4, C = 5 }
}

impl ManaType {
    pub const ALL: [ManaType; 6] = [ManaType::W, ManaType::U, ManaType::B, ManaType::R, ManaType::G, ManaType::C];
    pub fn from_index(i: usize) -> Option<ManaType> {
        Self::ALL.get(i).copied()
    }
    /// The color corresponding to this mana type, if any (colorless mana has none).
    pub fn color(self) -> Option<Color> {
        match self {
            ManaType::C => None,
            m => Some(Color::ALL[m as usize]),
        }
    }
}

ser! {
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Color { White = 0, Blue = 1, Black = 2, Red = 3, Green = 4 }

/// Bitset over `Color`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct ColorSet(pub u8);

/// A mana cost made of generic mana and mana-type pips (107.4). MVP: no hybrid/phyrexian/X.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ManaCost { pub generic: u32, pub pips: [u32; 6] }
}

impl Color {
    pub const ALL: [Color; 5] = [Color::White, Color::Blue, Color::Black, Color::Red, Color::Green];
}

impl ColorSet {
    pub fn with(self, c: Color) -> ColorSet {
        ColorSet(self.0 | 1 << c as u8)
    }
    pub fn contains(self, c: Color) -> bool {
        self.0 & (1 << c as u8) != 0
    }
}

impl ManaCost {
    /// Mana value (202.3).
    pub fn mana_value(&self) -> u32 {
        self.generic + self.pips.iter().sum::<u32>()
    }
    /// Colors implied by the cost (202.2).
    pub fn colors(&self) -> ColorSet {
        let mut c = ColorSet(0);
        for (i, &n) in self.pips.iter().enumerate() {
            if n > 0
                && let Some(col) = ManaType::ALL[i].color()
            {
                c = c.with(col);
            }
        }
        c
    }
}

// ---------------------------------------------------------------------------------------------
// Types

ser! {
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum CardType { Artifact, Battle, Creature, Enchantment, Instant, Kindred, Land, Planeswalker, Sorcery }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Supertype { Basic, Legendary, Snow, World }

/// A bitset of card types or supertypes, indexed by the enum discriminant.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct TypeBits(pub u16);

/// Subtypes. The basic land types are known to the engine (305.6); the rest are interned names.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Subtype { Plains, Island, Swamp, Mountain, Forest, Other(Name) }
}

impl CardType {
    pub const ALL: [CardType; 9] = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Instant,
        CardType::Kindred,
        CardType::Land,
        CardType::Planeswalker,
        CardType::Sorcery,
    ];
    /// 110.4: permanent types.
    pub fn is_permanent_type(self) -> bool {
        !matches!(self, CardType::Instant | CardType::Sorcery | CardType::Kindred)
    }
}

impl TypeBits {
    pub const EMPTY: TypeBits = TypeBits(0);
    pub fn of(t: CardType) -> TypeBits {
        TypeBits(1 << t as u8)
    }
    pub fn with(self, t: CardType) -> TypeBits {
        TypeBits(self.0 | 1 << t as u8)
    }
    pub fn has(self, t: CardType) -> bool {
        self.0 & (1 << t as u8) != 0
    }
    pub fn with_super(self, t: Supertype) -> TypeBits {
        TypeBits(self.0 | 1 << t as u8)
    }
    pub fn has_super(self, t: Supertype) -> bool {
        self.0 & (1 << t as u8) != 0
    }
    /// True if any of these card types is a permanent type.
    pub fn is_permanent(self) -> bool {
        CardType::ALL.iter().any(|&t| self.has(t) && t.is_permanent_type())
    }
}

impl Subtype {
    /// The mana type produced by a basic land type's intrinsic ability (305.6).
    pub fn basic_land_mana(&self) -> Option<ManaType> {
        Some(match self {
            Subtype::Plains => ManaType::W,
            Subtype::Island => ManaType::U,
            Subtype::Swamp => ManaType::B,
            Subtype::Mountain => ManaType::R,
            Subtype::Forest => ManaType::G,
            Subtype::Other(_) => return None,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Abilities and effects

ser! {
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Keyword {
    Flying, Reach, Haste, Vigilance, Defender,
    FirstStrike, DoubleStrike, Trample, Deathtouch, Lifelink, Menace, Indestructible,
    Ward(Cost),
    Prowess,
    Intimidate,
    Hexproof,
    /// Landwalk for a basic land type (702.14), e.g. islandwalk.
    Landwalk(Subtype),
    /// Protection from a quality (702.16).
    Protection(ProtectionFrom),
}

/// What a token is created as (111.3, 111.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TokenDef {
    pub name: Name,
    pub colors: ColorSet,
    pub types: TypeBits,
    pub subtypes: Vec<Subtype>,
    pub power: i32,
    pub toughness: i32,
    pub keywords: Vec<Keyword>,
}

/// Qualities protection can be from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ProtectionFrom { Color(Color), Creatures }

/// Combat restrictions printed as static abilities (509.1b, 509.1c).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Restriction {
    /// "can't block"
    CantBlock,
    /// "can't be blocked"
    CantBeBlocked,
    /// "can block only creatures with flying"
    CanBlockOnlyFlying,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct KeywordInstance { pub keyword: Keyword }

/// What a quantity evaluates to (§10.1). MVP: constants only.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Quantity {
    Const(i32),
    /// The number of objects matching a selector.
    Count(Box<Selector>),
    /// The value of X chosen on casting.
    X,
}

/// Reference to an object or player an action affects.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ref {
    Target(u16),
    This,
    /// The object currently being iterated by an enclosing `Stmt::ForEach`.
    It,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PlayerRef {
    /// The controller of the effect's source.
    You,
    /// A target slot that holds a player.
    Target(u16),
    ControllerOf(Ref),
    OwnerOf(Ref),
}

/// A predicate over objects and players.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Selector {
    /// Matches anything.
    Anything,
    Player,
    /// An object on the battlefield.
    Permanent,
    /// A spell on the stack.
    Spell,
    Type(CardType),
    ControlledBy(PlayerRef),
    /// Exactly the referenced player (e.g. "you").
    Is(PlayerRef),
    /// An object of this color (105.2).
    Color(Color),
    /// An object with this keyword ability ("creature with flying").
    Keyword(Keyword),
    /// A tapped permanent (701.26).
    Tapped,
    /// An object with this subtype (e.g. a land with the basic land type Swamp, 205.3i).
    Subtype(Subtype),
    Not(Box<Selector>),
    And(Vec<Selector>),
    Or(Vec<Selector>),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct TargetSpec { pub name: Name, pub selector: Selector }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum Action {
    DealDamage { amount: Quantity, to: Ref },
    Counter { what: Ref },
    Draw { who: PlayerRef, n: Quantity },
    Destroy { what: Ref },
    GainLife { who: PlayerRef, n: Quantity },
    LoseLife { who: PlayerRef, n: Quantity },
    AddMana { mana: ManaCost },
    PumpUntilEndOfTurn { what: Ref, power: i32, toughness: i32 },
    /// "gains KEYWORD until end of turn" (611.2, layer 6).
    GrantUntilEndOfTurn { what: Ref, keyword: Keyword },
    /// "Add one mana of any of these types" (a single choice on resolution).
    AddManaOneOf { choices: Vec<ManaType> },
    /// 701.26
    Tap { what: Ref },
    Untap { what: Ref },
    /// "Return … to its owner's hand"
    ReturnToHand { what: Ref },
    /// 701.13
    Exile { what: Ref },
    /// 701.17: the player mills `n` cards.
    Mill { who: PlayerRef, n: Quantity },
    /// 701.7 / 111: create `n` tokens under your control.
    CreateTokens { n: Quantity, token: TokenDef },
    /// 701.19a: regeneration shield until end of turn.
    Regenerate { what: Ref },
    /// "… can't be regenerated this turn" (701.19c).
    CantBeRegenerated { what: Ref },
    Native(u32),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Cond { Compare { a: Quantity, op: CmpOp, b: Quantity } }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CmpOp { Lt, Le, Eq, Ge, Gt }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Stmt {
    Act(Action),
    If { cond: Cond, then: Vec<Stmt>, otherwise: Vec<Stmt> },
    ForEach { over: Selector, body: Vec<Stmt> },
    Choose { options: Vec<Vec<Stmt>> },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ModeSpec { pub min: u32, pub max: u32, pub modes: Vec<Vec<Stmt>> }

/// Read set and listened-to event kinds, attached by the compiler (§10.1, §5.2, §5.5).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct EffectInfo { pub reads: FieldSet, pub listens: EventKindSet }

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Effect {
    pub modes: Option<ModeSpec>,
    pub targets: Vec<TargetSpec>,
    pub body: Vec<Stmt>,
    pub info: EffectInfo,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Cost {
    pub mana: Option<ManaCost>,
    pub tap: bool,
    /// "Sacrifice this …" as part of the cost (701.21).
    pub sacrifice_self: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Timing { Instant, Sorcery }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum TriggerSpec {
    /// "When this enters"
    ThisEnters,
    /// "When this dies"
    ThisDies,
    /// "Whenever <selector> event"
    Whenever { event: EventKind, subject: Selector },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Modification {
    PtDelta { power: i32, toughness: i32 },
    AddKeyword(Keyword),
    RemoveKeyword(Keyword),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Replacement {
    /// Prevent up to `n` of matching damage.
    PreventDamage { n: u32 },
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum StaticSpec {
    Continuous { affected: Selector, modification: Modification, info: EffectInfo },
    Replacement { event: EventKind, to: Selector, replacement: Replacement, info: EffectInfo },
    RuleMod(u32),
    Restriction(Restriction),
    /// "This permanent enters tapped" (614.1c).
    EntersTapped,
    /// "This permanent enters tapped unless you control a SELECTOR" (614.1c, 614.1d).
    EntersTappedUnless(Selector),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AbilityDef {
    Keyword(KeywordInstance),
    Spell(Effect),
    Activated { cost: Cost, effect: Effect, timing: Timing, mana: bool },
    Triggered { trigger: TriggerSpec, condition: Option<Cond>, effect: Effect },
    Static(StaticSpec),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum PtValue { Fixed(i32), Cda(Quantity) }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum Layout { Normal, Split, Mdfc, Transform, Adventure }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FaceDef {
    pub name: Name,
    /// `None` is different from `{0}` (202.1b).
    pub mana_cost: Option<ManaCost>,
    pub color_indicator: Option<ColorSet>,
    pub supertypes: TypeBits,
    pub types: TypeBits,
    pub subtypes: Vec<Subtype>,
    pub power: Option<PtValue>,
    pub toughness: Option<PtValue>,
    pub loyalty: Option<u32>,
    pub defense: Option<u32>,
    pub abilities: Vec<AbilityDef>,
}

/// Opaque host data; never read by the engine, but part of the hash.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Meta(pub Vec<u8>);

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CardDef {
    pub name: Name,
    /// Scryfall Oracle ID (lowercase UUID): the identity of a real card across all printings.
    /// `None` for invented cards. Cards are tracked by this, never by name.
    pub oracle_id: Option<String>,
    pub layout: Layout,
    pub faces: Vec<FaceDef>,
    pub meta: Meta,
}

/// Index of a card in its `CardSet`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CardId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Version { pub major: u16, pub minor: u16, pub patch: u16 }

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CardSet { pub ir_version: Version, pub cards: Vec<CardDef> }
}

pub const IR_VERSION: Version = Version { major: 0, minor: 1, patch: 0 };

impl CardSet {
    pub fn new(cards: Vec<CardDef>) -> CardSet {
        CardSet { ir_version: IR_VERSION, cards }
    }
    /// Find by name. For invented/test cards; real cards are looked up by Oracle ID.
    pub fn find(&self, name: &str) -> Option<CardId> {
        self.cards.iter().position(|c| c.name == name).map(|i| CardId(i as u32))
    }
    pub fn find_oracle(&self, oracle_id: &str) -> Option<CardId> {
        self.cards.iter().position(|c| c.oracle_id.as_deref() == Some(oracle_id)).map(|i| CardId(i as u32))
    }
}

// ---------------------------------------------------------------------------------------------
// Canonical encoding

impl Canon for ManaCost {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(self.generic);
        for p in self.pips {
            s.u32(p);
        }
    }
}
impl Canon for ColorSet {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(self.0)
    }
}
impl Canon for TypeBits {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u16(self.0)
    }
}
impl Canon for CardType {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(*self as u8)
    }
}
impl Canon for Subtype {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Subtype::Plains => s.u8(0),
            Subtype::Island => s.u8(1),
            Subtype::Swamp => s.u8(2),
            Subtype::Mountain => s.u8(3),
            Subtype::Forest => s.u8(4),
            Subtype::Other(n) => {
                s.u8(5);
                s.str(n)
            }
        }
    }
}
impl Canon for Keyword {
    fn canon<S: Sink>(&self, s: &mut S) {
        let tag = match self {
            Keyword::Flying => 0,
            Keyword::Reach => 1,
            Keyword::Haste => 2,
            Keyword::Vigilance => 3,
            Keyword::Defender => 4,
            Keyword::FirstStrike => 5,
            Keyword::DoubleStrike => 6,
            Keyword::Trample => 7,
            Keyword::Deathtouch => 8,
            Keyword::Lifelink => 9,
            Keyword::Menace => 10,
            Keyword::Indestructible => 11,
            Keyword::Ward(_) => 12,
            Keyword::Prowess => 13,
            Keyword::Intimidate => 14,
            Keyword::Hexproof => 15,
            Keyword::Landwalk(_) => 16,
            Keyword::Protection(_) => 17,
        };
        s.u8(tag);
        match self {
            Keyword::Ward(c) => c.canon(s),
            Keyword::Landwalk(t) => t.canon(s),
            Keyword::Protection(ProtectionFrom::Color(c)) => {
                s.u8(0);
                s.u8(*c as u8)
            }
            Keyword::Protection(ProtectionFrom::Creatures) => s.u8(1),
            _ => {}
        }
    }
}
impl Canon for KeywordInstance {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.keyword.canon(s)
    }
}
impl Canon for Quantity {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Quantity::Const(n) => {
                s.u8(0);
                s.i32(*n)
            }
            Quantity::Count(sel) => {
                s.u8(1);
                sel.canon(s)
            }
            Quantity::X => s.u8(2),
        }
    }
}
impl Canon for Ref {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Ref::Target(i) => {
                s.u8(0);
                s.u16(*i)
            }
            Ref::This => s.u8(1),
            Ref::It => s.u8(2),
        }
    }
}
impl Canon for PlayerRef {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            PlayerRef::You => s.u8(0),
            PlayerRef::Target(i) => {
                s.u8(1);
                s.u16(*i)
            }
            PlayerRef::ControllerOf(r) => {
                s.u8(2);
                r.canon(s)
            }
            PlayerRef::OwnerOf(r) => {
                s.u8(3);
                r.canon(s)
            }
        }
    }
}
impl Canon for Selector {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Selector::Anything => s.u8(0),
            Selector::Player => s.u8(1),
            Selector::Permanent => s.u8(2),
            Selector::Spell => s.u8(3),
            Selector::Type(t) => {
                s.u8(4);
                t.canon(s)
            }
            Selector::ControlledBy(p) => {
                s.u8(5);
                p.canon(s)
            }
            Selector::Not(x) => {
                s.u8(6);
                x.canon(s)
            }
            Selector::And(v) => {
                s.u8(7);
                v.canon(s)
            }
            Selector::Or(v) => {
                s.u8(8);
                v.canon(s)
            }
            Selector::Is(p) => {
                s.u8(9);
                p.canon(s)
            }
            Selector::Color(c) => {
                s.u8(10);
                s.u8(*c as u8)
            }
            Selector::Keyword(k) => {
                s.u8(11);
                k.canon(s)
            }
            Selector::Tapped => s.u8(12),
            Selector::Subtype(t) => {
                s.u8(13);
                t.canon(s)
            }
        }
    }
}
impl Canon for TargetSpec {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.str(&self.name);
        self.selector.canon(s)
    }
}
impl Canon for Action {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Action::DealDamage { amount, to } => {
                s.u8(0);
                amount.canon(s);
                to.canon(s)
            }
            Action::Counter { what } => {
                s.u8(1);
                what.canon(s)
            }
            Action::Draw { who, n } => {
                s.u8(2);
                who.canon(s);
                n.canon(s)
            }
            Action::Destroy { what } => {
                s.u8(3);
                what.canon(s)
            }
            Action::GainLife { who, n } => {
                s.u8(4);
                who.canon(s);
                n.canon(s)
            }
            Action::LoseLife { who, n } => {
                s.u8(5);
                who.canon(s);
                n.canon(s)
            }
            Action::AddMana { mana } => {
                s.u8(6);
                mana.canon(s)
            }
            Action::PumpUntilEndOfTurn { what, power, toughness } => {
                s.u8(7);
                what.canon(s);
                s.i32(*power);
                s.i32(*toughness)
            }
            Action::GrantUntilEndOfTurn { what, keyword } => {
                s.u8(9);
                what.canon(s);
                keyword.canon(s)
            }
            Action::AddManaOneOf { choices } => {
                s.u8(10);
                s.len(choices.len());
                for c in choices {
                    s.u8(*c as u8);
                }
            }
            Action::Tap { what } => {
                s.u8(11);
                what.canon(s)
            }
            Action::Untap { what } => {
                s.u8(12);
                what.canon(s)
            }
            Action::ReturnToHand { what } => {
                s.u8(13);
                what.canon(s)
            }
            Action::Exile { what } => {
                s.u8(14);
                what.canon(s)
            }
            Action::Mill { who, n } => {
                s.u8(15);
                who.canon(s);
                n.canon(s)
            }
            Action::CreateTokens { n, token } => {
                s.u8(16);
                n.canon(s);
                token.canon(s)
            }
            Action::Regenerate { what } => {
                s.u8(17);
                what.canon(s)
            }
            Action::CantBeRegenerated { what } => {
                s.u8(18);
                what.canon(s)
            }
            Action::Native(id) => {
                s.u8(8);
                s.u32(*id)
            }
        }
    }
}
impl Canon for CmpOp {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(*self as u8)
    }
}
impl Canon for Cond {
    fn canon<S: Sink>(&self, s: &mut S) {
        let Cond::Compare { a, op, b } = self;
        s.u8(0);
        a.canon(s);
        op.canon(s);
        b.canon(s)
    }
}
impl Canon for Stmt {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Stmt::Act(a) => {
                s.u8(0);
                a.canon(s)
            }
            Stmt::If { cond, then, otherwise } => {
                s.u8(1);
                cond.canon(s);
                then.canon(s);
                otherwise.canon(s)
            }
            Stmt::ForEach { over, body } => {
                s.u8(2);
                over.canon(s);
                body.canon(s)
            }
            Stmt::Choose { options } => {
                s.u8(3);
                options.canon(s)
            }
        }
    }
}
impl Canon for ModeSpec {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(self.min);
        s.u32(self.max);
        self.modes.canon(s)
    }
}
impl Canon for EffectInfo {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.reads.canon(s);
        self.listens.canon(s)
    }
}
impl Canon for Effect {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.modes.canon(s);
        self.targets.canon(s);
        self.body.canon(s);
        self.info.canon(s)
    }
}
impl Canon for Cost {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.mana.canon(s);
        s.bool(self.tap);
        s.bool(self.sacrifice_self)
    }
}
impl Canon for TriggerSpec {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            TriggerSpec::ThisEnters => s.u8(0),
            TriggerSpec::ThisDies => s.u8(1),
            TriggerSpec::Whenever { event, subject } => {
                s.u8(2);
                event.canon(s);
                subject.canon(s)
            }
        }
    }
}
impl Canon for Modification {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Modification::PtDelta { power, toughness } => {
                s.u8(0);
                s.i32(*power);
                s.i32(*toughness)
            }
            Modification::AddKeyword(k) => {
                s.u8(1);
                k.canon(s)
            }
            Modification::RemoveKeyword(k) => {
                s.u8(2);
                k.canon(s)
            }
        }
    }
}
impl Canon for StaticSpec {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            StaticSpec::Continuous { affected, modification, info } => {
                s.u8(0);
                affected.canon(s);
                modification.canon(s);
                info.canon(s)
            }
            StaticSpec::Replacement { event, to, replacement, info } => {
                s.u8(1);
                event.canon(s);
                to.canon(s);
                let Replacement::PreventDamage { n } = replacement;
                s.u8(0);
                s.u32(*n);
                info.canon(s)
            }
            StaticSpec::RuleMod(id) => {
                s.u8(2);
                s.u32(*id)
            }
            StaticSpec::Restriction(r) => {
                s.u8(3);
                s.u8(*r as u8)
            }
            StaticSpec::EntersTapped => s.u8(4),
            StaticSpec::EntersTappedUnless(sel) => {
                s.u8(5);
                sel.canon(s)
            }
        }
    }
}
impl Canon for AbilityDef {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            AbilityDef::Keyword(k) => {
                s.u8(0);
                k.canon(s)
            }
            AbilityDef::Spell(e) => {
                s.u8(1);
                e.canon(s)
            }
            AbilityDef::Activated { cost, effect, timing, mana } => {
                s.u8(2);
                cost.canon(s);
                effect.canon(s);
                s.u8(*timing as u8);
                s.bool(*mana)
            }
            AbilityDef::Triggered { trigger, condition, effect } => {
                s.u8(3);
                trigger.canon(s);
                condition.canon(s);
                effect.canon(s)
            }
            AbilityDef::Static(st) => {
                s.u8(4);
                st.canon(s)
            }
        }
    }
}
impl Canon for PtValue {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            PtValue::Fixed(n) => {
                s.u8(0);
                s.i32(*n)
            }
            PtValue::Cda(q) => {
                s.u8(1);
                q.canon(s)
            }
        }
    }
}
impl Canon for FaceDef {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.str(&self.name);
        self.mana_cost.canon(s);
        self.color_indicator.canon(s);
        self.supertypes.canon(s);
        self.types.canon(s);
        self.subtypes.canon(s);
        self.power.canon(s);
        self.toughness.canon(s);
        self.loyalty.canon(s);
        self.defense.canon(s);
        self.abilities.canon(s)
    }
}
impl Canon for CardDef {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.str(&self.name);
        self.oracle_id.canon(s);
        s.u8(self.layout as u8);
        self.faces.canon(s);
        s.len(self.meta.0.len());
        s.bytes(&self.meta.0)
    }
}
impl Canon for Version {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u16(self.major);
        s.u16(self.minor);
        s.u16(self.patch)
    }
}
impl Canon for CardSet {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.ir_version.canon(s);
        self.cards.canon(s)
    }
}

/// True if `s` is a lowercase hyphenated UUID, the form Scryfall uses for Oracle IDs.
pub fn is_oracle_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, &c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_digit() || (b'a'..=b'f').contains(&c),
        })
}

impl Canon for TokenDef {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.str(&self.name);
        self.colors.canon(s);
        self.types.canon(s);
        self.subtypes.canon(s);
        s.i32(self.power);
        s.i32(self.toughness);
        self.keywords.canon(s)
    }
}
