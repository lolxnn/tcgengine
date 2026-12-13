//! Characteristics and the projection (P5; v0.5 §5.4).
//!
//! Every object's characteristics come from [`Game::chars`], which reads the projection: the
//! copiable values (613.1) with every continuous effect applied by the layer loop of v0.5 §5.4.2:
//! - at each layer, the candidate effects are the latched ones (613.6), the static abilities
//!   instantiated from the *partial* projection's abilities, and the recorded effects (611.2);
//! - they are re-instantiated after every application, so an effect whose ability was removed
//!   (305.7 in layer 4, 613.8a) never applies;
//! - order: dependencies first (613.8a–c, decided by trial application), then timestamps (613.7);
//! - an effect that starts applying is latched with its affected set for later layers (613.6).
//!
//! Legality, cost and `Forbid` rules are instantiated from the final abilities (v0.5 §5.4.3).
//! The projection is recomputed at most once per batch of events (epoch, v0.5 §5.11, Q3: coarse
//! first); `checked` builds compare the cache with a fresh computation (P11).

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use tcg_ir::{Ability, CardType, ColorIndex, EventKind, ManaCost, Mod, Pred, Rule, Supertype, ZoneName};

use crate::db::CardId;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::Ctx;
use crate::state::{NO_INSTANCE, Zone};

/// Where an ability of an object comes from: a card's printed ability (by index, so copies
/// point at the copied card), or a keyword's identity (its behavior is the prelude's).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum AbilityRef {
    Card { card: CardId, index: u16 },
    Keyword(String),
}

/// One ability an object has (docs/architectures/granting-abilities.md): a definition, the values
/// of its parameters (captured referents included), and where it came from. Its identity
/// is (object, definition, provenance), never the arguments.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AbilityInst {
    pub def: AbilityRef,
    pub args: Vec<crate::value::Value>,
    pub provenance: Provenance,
}

/// Where an ability instance came from (metadata: layer order, durations, identity).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Provenance {
    /// Printed on the object's card (or copied with its copiable values).
    Printed,
    /// Granted by a continuous effect: its source and the effect's identity.
    Granted { source: ObjectId, key: (u8, u64, u32, u32) },
    /// Selected by a query grant ("has all activated abilities of …").
    Query { source: ObjectId, key: (u8, u64, u32, u32) },
}

impl AbilityInst {
    pub fn printed(def: AbilityRef) -> AbilityInst {
        AbilityInst { def, args: Vec::new(), provenance: Provenance::Printed }
    }
    /// A small stable number for this instance's identity (rule keys, 116.2d): a printed
    /// ability keeps its index; another instance mixes in its provenance. A printed keyword's
    /// index counts within the keyword's definition, so it mixes in the keyword's name: two
    /// keywords' rules are different rule objects (616.1e: modular and riot on one permanent each
    /// apply; 614.5 bars only the rule already applied). Runs on every characteristics pass: the
    /// printed-keyword case hashes bytes, without formatting (the bench: formatting cost 5%).
    pub(crate) fn ident(&self, index: u32) -> u32 {
        let fnv =
            |h: u64, bytes: &[u8]| bytes.iter().fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let h = match (self.provenance, &self.def) {
            (Provenance::Printed, AbilityRef::Keyword(k)) => {
                fnv(fnv(0xcbf2_9ce4_8422_2325, k.as_bytes()), &index.to_le_bytes())
            }
            (Provenance::Printed, _) => return index,
            (p, _) => fnv(0xcbf2_9ce4_8422_2325, alloc::format!("{p:?}{index}").as_bytes()),
        };
        (h as u32) | 0x8000_0000
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chars {
    /// The card whose copiable values these are (the copied card for a copy).
    pub card: CardId,
    pub name: String,
    pub mana_cost: Option<ManaCost>,
    /// Bits W U B R G.
    pub colors: u8,
    pub supertypes: Vec<Supertype>,
    pub types: Vec<CardType>,
    pub subtypes: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub mana_value: u32,
    pub controller: PlayerId,
    pub abilities: Vec<AbilityInst>,
    /// 305.6: the basic land types' mana abilities ("{T}: Add {G}") lent by an effect that grants
    /// the activated abilities of lands (`abilities-of`): bits W U B R G. A land's own come from
    /// its subtypes. (Lent ones were missing: Steward of the Harvest; found by XMage.) Bit 7: the
    /// object has lost all abilities (613.1f), those of its own basic land types with them.
    pub lent_mana: u8,
}

/// Whether the keyword ability `k` is the one named: 702.11e: a "hexproof from [quality]" ability is a
/// hexproof ability, to what looks for hexproof and to what takes it away.
fn is_keyword(k: &str, named: &str) -> bool {
    k == named || named == "hexproof" && k == "hexproof-from"
}

impl Chars {
    pub fn is(&self, t: CardType) -> bool {
        self.types.contains(&t)
    }
    /// 305.6: the basic land types' mana abilities it has, its own and those lent to it: bits W U
    /// B R G.
    pub fn intrinsic_mana(&self) -> u8 {
        let mut m = self.lent_mana & 0x1f;
        if self.lent_mana & LOST_OWN_MANA == 0 && self.is(CardType::Land) {
            for (i, t) in BASIC_LAND_TYPES.iter().enumerate() {
                if self.subtypes.iter().any(|s| s == t) {
                    m |= 1 << i;
                }
            }
        }
        m
    }
    pub fn has(&self, keyword: &str) -> bool {
        self.abilities.iter().any(|a| matches!(&a.def, AbilityRef::Keyword(k) if is_keyword(k, keyword)))
    }
}

/// In `Chars::lent_mana`: its own basic land types' mana abilities are lost.
const LOST_OWN_MANA: u8 = 0x80;

/// Who a legality rule applies to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Subject {
    Object(ObjectId),
    Player(PlayerId),
}

/// A legality modification with the context its predicate is evaluated in.
#[derive(Clone, Debug)]
pub(crate) struct Legal {
    pub subject: Subject,
    pub rule: Mod,
    pub ctx: Ctx,
    /// The bindings of the ability or effect (a keyword's arguments).
    pub env: Vec<crate::value::Value>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Projection {
    /// Shared: `chars()` hands out the `Arc`, not a copy (the copy was 13% of the bench's samples).
    pub chars: BTreeMap<ObjectId, Arc<Chars>>,
    pub legal: Vec<Legal>,
    /// 601.2f: (spells matching, extra generic mana, context).
    pub cost_increases: Vec<(Pred, tcg_ir::Expr, Ctx, Vec<crate::value::Value>)>,
    /// 601.2f: additional costs of spells matching ("cost an additional 3 life"): (spells,
    /// cost, context, bindings).
    pub cost_additions: Vec<(Pred, tcg_ir::Cost, Ctx, Vec<crate::value::Value>)>,
    /// 702.85b: the actions taken "as you cascade": (program, the exiled cards' binding, context
    /// (whose `you` cascades), bindings).
    pub as_you_cascade: Vec<(alloc::sync::Arc<tcg_ir::Program>, tcg_ir::Bind, Ctx, Vec<crate::value::Value>)>,
    /// 602.2b: activated abilities' cost changes.
    pub ability_cost_changes: Vec<AbilityCostRule>,
    /// 101.2: players who can't lose / can't win.
    pub cant_lose: Vec<PlayerId>,
    pub cant_win: Vec<PlayerId>,
    /// `Forbid` and replacement rules (v0.5 §5.3.2 step 1), in canonical key order.
    pub events: Vec<EventRule>,
}

/// 602.2b, 601.2f: a change to activated abilities' costs (`Rule::AbilityCostChange`), with the
/// context and bindings of the effect that makes it.
#[derive(Clone, Debug)]
pub(crate) struct AbilityCostRule {
    pub sources: Pred,
    pub generic: tcg_ir::Expr,
    pub min_one: bool,
    /// Only that keyword's abilities (702.6a "equip abilities").
    pub kind: Option<alloc::string::String>,
    /// Only an activation with a target matching it.
    pub targeting: Option<Pred>,
    pub ctx: Ctx,
    pub env: Vec<crate::value::Value>,
}

/// The activated ability whose cost is being determined, when known: the definition holding it
/// (`ProgKey::card`: a keyword's generated holder for a keyword ability) and, once it's on the stack,
/// the object with its chosen targets (601.2c before 601.2f); `ability` is its index among the
/// definition's abilities (to know a power-up or exhaust ability).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Activation {
    pub card: CardId,
    pub ability: Option<u16>,
    pub object: Option<ObjectId>,
}

/// Stable identity of a rule object (v0.5 §5.5.2): (0 static | 1 recorded effect, source object or
/// effect id, ability, rule).
pub(crate) type RuleKey = (u8, u64, u32, u32);

/// A `Forbid` or `Replace` rule object, instantiated.
#[derive(Clone, Debug)]
pub(crate) struct EventRule {
    pub key: RuleKey,
    pub ctx: Ctx,
    /// The bindings it starts from: a recorded effect's (611.2d), else empty.
    pub env: Vec<crate::value::Value>,
    pub rule: Rule,
}

impl EventRule {
    /// The recorded effect this rule belongs to.
    pub fn effect(&self) -> Option<u32> {
        (self.key.0 == 1).then_some(self.key.1 as u32)
    }
}

// Layers and sublayers in order (613.1–613.4), and the layer of a modification: in `tcg-ir`
// (`Mod::layer`), which the IR's normal form shares (master plan step 3).
use tcg_ir::{LAYERS, Layer};

fn layer_of(m: &Mod) -> Option<Layer> {
    m.layer()
}

/// 707.9b: an exception a copy effect applies (`apply_exceptions`): types, colors, abilities, base
/// power and toughness, and "no mana cost".
pub(crate) fn copiable_exception(m: &Mod) -> bool {
    *m == Mod::NoManaCost || matches!(layer_of(m), Some(Layer::Type | Layer::Color | Layer::Ability | Layer::PtSet))
}

/// What an instantiation pass is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pass {
    /// Whether any static ability functions at all (no sets evaluated).
    Exists,
    /// Rules with a modification in this layer.
    Layer(Layer),
    /// Rules read after the layers: legality, costs, `Forbid` (v0.5 §5.4.3).
    Final,
}

/// One continuous effect: from a static ability (re-instantiated) or a recorded effect.
#[derive(Clone, Debug)]
struct Inst {
    /// Stable identity (v0.5 §5.5.2): source, ability, rule.
    key: (u8, u64, u32, u32),
    timestamp: u64,
    ctx: Ctx,
    /// Bindings a recorded effect was created with (611.2d); empty for statics.
    env: Vec<crate::value::Value>,
    set: Vec<Subject>,
    mods: Vec<Mod>,
    /// The card whose static ability this is (a copy's statics are the copied card's, 707.2):
    /// what its grants of "its own" abilities index into. None for a keyword's or a recorded
    /// effect.
    card: Option<CardId>,
}

/// 205.3i: land types (setting one replaces the land types, 205.1a).
const BASIC_LAND_TYPES: [&str; 5] = ["plains", "island", "swamp", "mountain", "forest"];

fn colors_of(cost: Option<ManaCost>) -> u8 {
    // 202.2: the colors of its mana symbols (a Phyrexian symbol is of its color, a hybrid
    // symbol of both, 105.2).
    cost.map_or(0, |c| c.color_bits())
}

/// Does the modification add subtypes (205.3d)?
fn gains_subtypes(m: &Mod) -> bool {
    matches!(m, Mod::SetSubtypes(_) | Mod::AddSubtypes(_) | Mod::AddSubtypeValue(_) | Mod::AllCreatureTypes)
}

/// 205.3d: only subtypes that correspond to one of the object's types.
fn own_subtypes(c: &mut Chars) {
    let types = &c.types;
    c.subtypes.retain(|s| {
        let set = crate::subtypes::set_of(s);
        types.iter().any(|&t| set.correlated(t))
    });
}

/// Does an amount read a power or toughness (what layer 7 changes)? Decided on its debug form, as
/// it is written, without building the text.
fn reads_pt(e: &tcg_ir::Expr) -> bool {
    use core::fmt::Write;
    struct Find(bool);
    impl Write for Find {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            if s.contains("Power") || s.contains("Toughness") {
                self.0 = true;
                return Err(core::fmt::Error);
            }
            Ok(())
        }
    }
    if matches!(e, tcg_ir::Expr::Int(_)) {
        return false;
    }
    let mut f = Find(false);
    let _ = write!(f, "{e:?}");
    f.0
}

type Partial = BTreeMap<ObjectId, Arc<Chars>>;

/// Objects' characteristics, shared (a projection's, or the objects of an event as it happened).
pub(crate) type CharsMap = BTreeMap<ObjectId, Arc<Chars>>;

/// 122.1b: the keywords a counter can give.
const KEYWORD_COUNTERS: [&str; 15] = [
    "flying",
    "first-strike",
    "double-strike",
    "deathtouch",
    "decayed",
    "exalted",
    "haste",
    "hexproof",
    "indestructible",
    "lifelink",
    "menace",
    "reach",
    "shadow",
    "trample",
    "vigilance",
];

/// A hypothetical overlay (614.12): this object on the battlefield under this controller.
type Hyp = Option<(ObjectId, PlayerId)>;

impl Game {
    /// The definition whose characteristics an object has: 712.6c-d the face that's up (the
    /// front everywhere but a transformed permanent); 716.3b, 716.4 an adventurer card's
    /// Adventure while it is a spell cast as one, its normal characteristics anywhere else.
    pub(crate) fn face_card(&self, id: ObjectId) -> CardId {
        self.state.object(id).map_or(CardId(0), |o| self.face_of(o, self.state.stack_data(id)))
    }

    /// `face_card`, or for a permanent that is a copy the card it copies (707.2): where its enchant ability is.
    pub(crate) fn copied_card(&self, id: ObjectId) -> CardId {
        self.chars(id).map_or_else(|| self.face_card(id), |c| c.card)
    }

    /// `face_card`, of an object in hand (a spell as it last existed on the stack, 608.2h).
    pub(crate) fn face_of(&self, o: &crate::state::Object, data: Option<&crate::state::StackData>) -> CardId {
        if o.transformed
            && let Some(b) = self.db.back_of(o.card)
        {
            return b;
        }
        // 719.3b, 719.4: a prototyped spell or permanent has the prototype's characteristics.
        if o.prototyped
            && matches!(o.zone, Zone::Stack | Zone::Battlefield)
            && let Some(p) = self.db.prototype_of(o.card)
        {
            return p;
        }
        // 702.103b: a bestowed Aura spell or permanent.
        if o.bestowed
            && matches!(o.zone, Zone::Stack | Zone::Battlefield)
            && let Some(b) = self.db.bestow_of(o.card)
        {
            return b;
        }
        if o.zone == Zone::Stack
            && data.is_some_and(|d| d.adventure)
            && let Some(a) = self.db.adventure_of(o.card)
        {
            return a;
        }
        // 709.3b: a split spell has only the characteristics of the half being cast.
        if o.zone == Zone::Stack
            && let Some(h) = data.map(|d| d.half).filter(|h| *h != 0)
            && let Some((l, r)) = self.db.halves_of(o.card)
        {
            return if h == 1 { l } else { r };
        }
        o.card
    }

    /// 709.5: a Room permanent's characteristics: the name, mana cost and rules text of its
    /// unlocked halves only (709.5a: the shared types always); `bits` are its unlocked
    /// designations (709.5c). `None` for a card that isn't a Room.
    pub(crate) fn room_chars(&self, room: CardId, bits: u8, controller: PlayerId) -> Option<Chars> {
        let (l, r) = self.db.halves_of(room)?;
        if !self.db.def(l).subtypes.iter().any(|t| t == "room") {
            return None;
        }
        let open: Vec<CardId> =
            [(0, l), (1, r)].into_iter().filter(|(h, _)| bits & (1 << h) != 0).map(|(_, c)| c).collect();
        let d = self.db.def(room);
        let mana_cost =
            open.iter().filter_map(|&c| self.db.def(c).mana_cost).fold(None, |acc: Option<tcg_ir::ManaCost>, m| {
                let mut a = acc.unwrap_or_default();
                a.add(&m);
                Some(a)
            });
        let name = open.iter().map(|&c| self.db.def(c).name.clone()).collect::<Vec<_>>().join(" // ");
        let abilities = open
            .iter()
            .flat_map(|&c| {
                self.db.def(c).abilities.iter().enumerate().filter_map(move |(i, a)| match a {
                    Ability::Keyword(k, args) => Some(AbilityInst {
                        def: AbilityRef::Keyword(k.clone()),
                        args: args.iter().map(crate::interp::constant).collect(),
                        provenance: Provenance::Printed,
                    }),
                    Ability::Hidden(_) => None,
                    _ => Some(AbilityInst::printed(AbilityRef::Card { card: c, index: i as u16 })),
                })
            })
            .collect();
        Some(Chars {
            card: room,
            name,
            mana_cost,
            colors: colors_of(mana_cost),
            supertypes: d.supertypes.clone(),
            types: d.types.clone(),
            subtypes: d.subtypes.clone(),
            power: None,
            toughness: None,
            mana_value: mana_cost.map_or(0, |c| c.mana_value()),
            controller,
            abilities,
            lent_mana: 0,
        })
    }

    /// 708.2a: a face-down object's characteristics: with `two`, a 2/2 creature with no text, name,
    /// subtypes or mana cost (702.168a, 701.58a: disguised or cloaked, with ward {2}); else none.
    fn face_down_chars(
        &self,
        card: crate::db::CardId,
        controller: PlayerId,
        down_as: crate::state::FaceDown,
        two: bool,
    ) -> Chars {
        // 708.2: the characteristics the effect that put it there lists.
        if two && let crate::state::FaceDown::Put(Some(listed)) = down_as {
            return Chars { card, ..self.card_chars(listed, controller, true) };
        }
        Chars {
            card,
            name: String::new(),
            mana_cost: None,
            colors: 0,
            supertypes: Vec::new(),
            types: if two { alloc::vec![tcg_ir::CardType::Creature] } else { Vec::new() },
            subtypes: Vec::new(),
            power: two.then_some(2),
            toughness: two.then_some(2),
            mana_value: 0,
            controller,
            abilities: if two && down_as.ward() {
                alloc::vec![AbilityInst {
                    def: AbilityRef::Keyword("ward".into()),
                    args: alloc::vec![crate::value::Value::Cost(alloc::sync::Arc::new(tcg_ir::Cost {
                        mana: Some(ManaCost { generic: 2, ..Default::default() }),
                        parts: Vec::new(),
                    }))],
                    provenance: Provenance::Printed,
                }]
            } else {
                Vec::new()
            },
            lent_mana: 0,
        }
    }

    /// The copiable values of an object (613.1): its card's printed characteristics.
    pub(crate) fn base_chars(&self, id: ObjectId) -> Option<Chars> {
        let o = self.state.object(id)?;
        // 406.3a, 708.2: a face-down card has no characteristics; 708.2a: a face-down spell or
        // permanent is a 2/2 creature with no text, no name, no subtypes and no mana cost (its
        // copiable values: other effects apply on top).
        if o.face_down {
            // 701.40a, 701.58a: a card manifested or cloaked is a 2/2 face-down creature card as soon
            // as it is turned face down, before it is put onto the battlefield (Grafdigger's Cage's
            // ruling: a creature card in a library that can't enter); 708.3: so is one an effect puts there.
            let two = matches!(o.zone, Zone::Stack | Zone::Battlefield) || o.down_as.entering();
            return Some(self.face_down_chars(o.card, o.controller, o.down_as, two));
        }
        let card = self.face_card(id);
        // 709.5: a Room on the battlefield has the name, mana cost and rules text of its unlocked
        // halves only (709.5a: the shared types always).
        if o.zone == Zone::Battlefield
            && let Some(c) = self.room_chars(o.card, self.state.unlocked(id), o.controller)
        {
            return Some(c);
        }
        // An ability on the stack has no abilities of its own.
        let mut c = self.card_chars(card, o.controller, o.instance != NO_INSTANCE);
        // 111.3: a token's P/T set by the effect that created it.
        if let Some((p, t)) = o.base_pt {
            (c.power, c.toughness) = (Some(p), Some(t));
        }
        // 712.6d: a nonmodal card back face up has its front face's mana value; a modal back face, an
        // Adventure (716.3b) and a split half (709.3b) have their own.
        if o.transformed && !self.db.def(o.card).modal {
            c.mana_value = self.db.def(o.card).mana_cost.map_or(0, |m| m.mana_value());
        }
        // 202.3e: on the stack, each {X} counts as the number chosen for it (it was left out: Blaze
        // with X=3 had mana value 1; found by XMage).
        if o.zone == Zone::Stack
            && let Some(x) = c.mana_cost.map(|m| m.x).filter(|x| *x > 0)
        {
            c.mana_value += x * self.state.stack_data(id).map_or(0, |sd| sd.x);
        }
        Some(c)
    }

    /// 111.1, 614.1a: whether the tokens an event would create ("if one or more artifact tokens would be
    /// created") match `q`: their definition, or a token copy's copiable values, judged as an object under
    /// `controller` that doesn't exist yet. A bound: a token copy's exceptions (707.9: "except it's an
    /// artifact") aren't applied here.
    pub(crate) fn token_def_matches(
        &self,
        ctx: crate::interp::Ctx,
        env: &[crate::value::Value],
        card: CardId,
        controller: PlayerId,
        copy: Option<&crate::event::CopyOrigin>,
        q: &tcg_ir::Pred,
    ) -> bool {
        const TOKEN: ObjectId = ObjectId(tcg_base::Id { slot: u32::MAX - 1, generation: u32::MAX });
        let chars = Arc::new(match copy.and_then(|c| c.values.as_deref()) {
            Some(v) => Chars { controller, ..v.clone() },
            None => self.card_chars(card, controller, true),
        });
        self.matches_in(&|id| if id == TOKEN { Some(chars.clone()) } else { self.chars(id) }, ctx, env, TOKEN, q)
    }

    /// The characteristics printed on a definition (a face's, for a card with several).
    fn card_chars(&self, card: CardId, controller: PlayerId, with_abilities: bool) -> Chars {
        let d = self.db.def(card);
        let abilities = if with_abilities {
            d.abilities
                .iter()
                .enumerate()
                .filter_map(|(i, a)| match a {
                    // A printed keyword's arguments are constants (`flashback {2}{U}`).
                    Ability::Keyword(k, args) => Some(AbilityInst {
                        def: AbilityRef::Keyword(k.clone()),
                        args: args.iter().map(crate::interp::constant).collect(),
                        provenance: Provenance::Printed,
                    }),
                    // A hidden ability is only granted by an effect of the card (`GrantOwn`).
                    Ability::Hidden(_) => None,
                    _ => Some(AbilityInst::printed(AbilityRef::Card { card, index: i as u16 })),
                })
                .collect()
        } else {
            Vec::new()
        };
        Chars {
            card,
            name: d.name.clone(),
            mana_cost: d.mana_cost,
            // 202.2e, 111.3: stated colors, else the mana cost's.
            colors: if d.colors.is_empty() {
                colors_of(d.mana_cost)
            } else {
                // A stated color "colorless" (index 5) has no bit: the object is colorless.
                d.colors.iter().filter(|&&c| c < 5).fold(0, |m, c| m | 1 << c)
            },
            supertypes: d.supertypes.clone(),
            types: d.types.clone(),
            // 702.73a: changeling is a characteristic-defining ability (every creature type),
            // applied first in layer 4 (613.3): part of the base here, so a later "loses all
            // abilities" doesn't take the types away, and a copy has it through the keyword.
            subtypes: if d.abilities.iter().any(|a| matches!(a, Ability::Keyword(k, _) if k == "changeling")) {
                let mut s = d.subtypes.clone();
                s.extend(tcg_ir::CREATURE_TYPES.iter().map(|t| String::from(*t)));
                s.sort();
                s.dedup();
                s
            } else {
                d.subtypes.clone()
            },
            power: d.power,
            toughness: d.toughness,
            mana_value: d.mana_cost.map_or(0, |c| c.mana_value()),
            controller,
            abilities,
            lent_mana: 0,
        }
    }

    /// An object's characteristics (P5): projected, or copiable values for objects outside the
    /// projected zones (libraries, while no rule ranges over them).
    /// 106.3: what produces mana, as it is now (the spell, or the ability's source): its
    /// characteristics, or its card's if it has left (a Treasure sacrificed for its own mana).
    pub(crate) fn mana_source(&self, id: ObjectId) -> Option<crate::state::ManaSource> {
        // On the battlefield now, or gone with last known information (it left the battlefield,
        // like a Treasure sacrificed for its own mana): a permanent.
        let permanent = match self.state.object(id) {
            Some(o) => o.zone == crate::state::Zone::Battlefield,
            None => self.state.lki(id).is_some(),
        };
        if let Some(c) = self.chars(id) {
            return Some(crate::state::ManaSource {
                object: id,
                permanent,
                types: c.types.clone(),
                supertypes: c.supertypes.clone(),
                subtypes: c.subtypes.clone(),
            });
        }
        let card = self.state.object(id).map(|o| o.card).or_else(|| self.state.lki(id).map(|l| l.card))?;
        let d = self.db.def(card);
        Some(crate::state::ManaSource {
            object: id,
            permanent,
            types: d.types.clone(),
            supertypes: d.supertypes.clone(),
            subtypes: d.subtypes.clone(),
        })
    }

    /// The object's characteristics now, shared with the projection that computed them (cloning the
    /// `Arc` is a reference count; a caller that changes them takes its own copy).
    pub fn chars(&self, id: ObjectId) -> Option<Arc<Chars>> {
        crate::stats::CHARS.bump();
        // 702.26b, 608.2h: a phased-out permanent is treated as though it doesn't exist: it is
        // read as it last existed, before it phased out (a phased-out source's power and the
        // infect its Equipment gave it; XMage's PhasingLastKnownInformationTest).
        if self.state.phased().contains(&id)
            && let Some(l) = self.state.lki(id)
        {
            return Some(l.chars.clone());
        }
        let c = self.with_projection(|p| p.chars.get(&id).cloned()).or_else(|| self.base_chars(id).map(Arc::new));
        if self.casting_probe.get() == Some(id) {
            // 708.4, 702.37c: cast face down, it is judged as the face-down spell it would be (a
            // 2/2 creature with no name or color: "face-down creature spells cost {1} less").
            if let Some(down) = self.probe_down.get() {
                let o = self.state.object(id)?;
                let you = self.probe_face.get().map_or(o.controller, |f| f.1);
                return Some(Arc::new(self.face_down_chars(o.card, you, down, true)));
            }
            if let Some((face, you)) = self.probe_face.get() {
                return self.chars_as_cast(id, c, face, you);
            }
        }
        c
    }

    /// 601.3e: the characteristics `id`, whose own are `c`, would have as a spell `you` cast as `face`.
    /// (Recorded bound: an Adventure, a back face or a half is read as printed: continuous effects
    /// on the card where it is aren't applied to it.)
    pub(crate) fn chars_as_cast(
        &self,
        id: ObjectId,
        c: Option<Arc<Chars>>,
        face: crate::cast::CastFace,
        you: PlayerId,
    ) -> Option<Arc<Chars>> {
        use crate::cast::CastFace;
        let mut c = Arc::unwrap_or_clone(c?);
        let o = self.state.object(id)?;
        // 112.2: its controller is the player who casts it ("spells you cast but don't own").
        c.controller = you;
        let other = match face {
            // A face-down card outside the battlefield (foretold) is judged as its card.
            CastFace::Front => (o.face_down
                && !matches!(o.zone, crate::state::Zone::Battlefield | crate::state::Zone::Stack))
            .then_some(o.card),
            // 719.3b: a prototyped spell has the prototype's mana cost, power and toughness, and its
            // colors ("red spells cost {1} less" for Blitz Automaton cast prototyped; found by XMage).
            CastFace::Prototype => {
                if let Some(p) = self.db.prototype_of(o.card) {
                    let d = self.db.def(p);
                    c.mana_cost = d.mana_cost;
                    c.mana_value = d.mana_cost.map_or(0, |m| m.mana_value());
                    c.colors = colors_of(d.mana_cost);
                    (c.power, c.toughness) = (d.power, d.toughness);
                }
                None
            }
            // 702.103d: the bestowed Aura spell.
            CastFace::Bestow => {
                if let Some(b) = self.db.bestow_of(o.card) {
                    let d = self.db.def(b);
                    (c.types, c.subtypes) = (d.types.clone(), d.subtypes.clone());
                    (c.power, c.toughness) = (None, None);
                }
                None
            }
            // 716.3a, 712.8c, 709.3a (already so once it is on the stack, or turned over).
            CastFace::Adventure => self.db.adventure_of(o.card),
            CastFace::Back => self.db.back_of(o.card),
            CastFace::Half(h) => self.db.halves_of(o.card).map(|(l, r)| if h == 0 { l } else { r }),
        };
        let mut c = match other {
            Some(card) if c.card != card || o.face_down => {
                let mut k = self.card_chars(card, c.controller, true);
                k.lent_mana = c.lent_mana;
                k
            }
            _ => c,
        };
        // 202.3b: cast transformed, a nonmodal back face has its front face's mana value (disturb).
        if face == CastFace::Back && !self.db.def(o.card).modal {
            c.mana_value = self.db.def(o.card).mana_cost.map_or(0, |m| m.mana_value());
        }
        // 601.2f, 702.51a: "[PRED] spells you cast have [keyword]", for the spell it would be.
        for (k, args, source) in self.spells_have(id, you) {
            c.abilities.push(AbilityInst {
                def: AbilityRef::Keyword(k),
                args,
                provenance: Provenance::Granted { source, key: (3, 0, 0, 0) },
            });
        }
        Some(Arc::new(c))
    }

    /// 601.2f, 702.51a: the keywords "[PRED] spells you cast have [keyword]" gives `card` as a spell `you` would
    /// cast, each with its arguments (`it` the card) and the rule's source. (Its predicate reads the card without
    /// them: judging it again inside is answered with none.)
    pub(crate) fn spells_have(
        &self,
        card: ObjectId,
        you: PlayerId,
    ) -> Vec<(alloc::string::String, Vec<crate::value::Value>, ObjectId)> {
        if self.spells_have_guard.replace(true) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (m, ctx, env) in self.legal_mods_env(Subject::Player(you)) {
            if let Mod::SpellsHave(pred, a) = m
                && let Ability::Keyword(k, es) = *a
                && self.matches(ctx, &env, card, &pred)
            {
                let at = Ctx { it: Some(card), ..ctx };
                out.push((k, es.iter().map(|e| self.eval(at, &env, e)).collect(), ctx.this));
            }
        }
        self.spells_have_guard.set(false);
        out
    }

    /// Creatures on the battlefield, in battlefield order.
    pub(crate) fn creatures(&self) -> Vec<(ObjectId, Arc<Chars>)> {
        self.state
            .battlefield()
            .iter()
            .filter_map(|&id| self.chars(id).filter(|c| c.is(CardType::Creature)).map(|c| (id, c)))
            .collect()
    }

    pub(crate) fn with_projection<R>(&self, f: impl FnOnce(&Projection) -> R) -> R {
        let epoch = self.state.log().len();
        {
            let cache = self.projection.borrow();
            if let Some((e, p)) = cache.as_ref()
                && *e == epoch
            {
                return f(p);
            }
        }
        f(&self.projection_now())
    }

    /// The projection, shared: it stays as it is while events are applied (what a trigger looks
    /// back at, 603.10).
    pub(crate) fn projection_now(&self) -> alloc::sync::Arc<Projection> {
        let epoch = self.state.log().len();
        if let Some((e, p)) = self.projection.borrow().as_ref()
            && *e == epoch
        {
            return p.clone();
        }
        if self.projecting.get() {
            return alloc::sync::Arc::default();
        }
        self.projecting.set(true);
        let p = alloc::sync::Arc::new(self.project());
        self.projecting.set(false);
        *self.projection.borrow_mut() = Some((epoch, p.clone()));
        p
    }

    /// The abilities of a static or keyword ability reference.
    /// The static abilities behind an ability reference, borrowed (no program is cloned).
    fn statics_of<'a>(&'a self, a: &AbilityRef) -> Vec<(u32, &'a tcg_ir::StaticOpts, &'a [Rule])> {
        let one = |i: u32, ab: &'a Ability| match ab {
            Ability::Static { opts, rules } => Some((i, opts, rules.as_slice())),
            _ => None,
        };
        match a {
            AbilityRef::Card { card, index } => {
                one(u32::from(*index), self.db.def(*card).abilities[*index as usize].unhidden()).into_iter().collect()
            }
            AbilityRef::Keyword(k) => {
                self.db.keyword(k).iter().enumerate().filter_map(|(i, ab)| one(1000 + i as u32, ab)).collect()
            }
        }
    }

    /// Instantiate the static abilities of every object, from the partial projection.
    /// `applied`: the effects applied so far, whose grants' timestamps 613.7a reads.
    fn instantiate(&self, partial: &Partial, which: Pass, hyp: Hyp, applied: &[Inst]) -> Vec<(Inst, Rule)> {
        let mut out = Vec::new();
        for (&id, c) in partial {
            let Some(o) = self.state.object(id) else { continue };
            // 614.12: the entering object as it would exist on the battlefield.
            let o_zone = if hyp.is_some_and(|(h, _)| h == id) { Zone::Battlefield } else { o.zone };
            let spell = c.is(CardType::Instant) || c.is(CardType::Sorcery);
            for inst in &c.abilities {
                let args = &inst.args;
                for (ai, opts, rules) in self.statics_of(&inst.def) {
                    let ai = inst.ident(ai);
                    // 604.3: a characteristic-defining ability functions in every zone.
                    let cda = rules.iter().any(|r| {
                        matches!(r, Rule::Affect { mods, .. } if !mods.is_empty() && mods.iter().all(|m| matches!(m, Mod::CdaPt(..))))
                    });
                    let zone = match opts.zone {
                        Some(z) => crate::interp::zone_of(z),
                        // 113.6b: an ability that functions everywhere.
                        None if opts.anywhere => o_zone,
                        None if cda => o_zone,
                        // 114.4: an emblem's abilities function in the command zone; another
                        // object's there only if they say so (113.6: eminence, `:zone command`).
                        None if o_zone == Zone::Command && o.emblem => Zone::Command,
                        None if spell => Zone::Stack,
                        None => Zone::Battlefield,
                    };
                    if o_zone != zone {
                        continue;
                    }
                    let ctx = Ctx { this: id, you: c.controller, it: None };
                    // 611.3: a static ability whose condition is false generates no effect.
                    if let Some(cond) = &opts.cond
                        && !self
                            .eval_in(
                                &|o| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new)),
                                ctx,
                                args,
                                cond,
                            )
                            .truthy()
                    {
                        continue;
                    }
                    for (ri, r) in rules.iter().enumerate() {
                        // Only evaluate what this pass needs.
                        let wanted = match (which, r) {
                            (Pass::Exists, _) => true,
                            (Pass::Layer(l), Rule::Affect { mods, .. }) => mods.iter().any(|m| layer_of(m) == Some(l)),
                            (Pass::Layer(_), _) => false,
                            (Pass::Final, Rule::Affect { mods, .. }) => mods.iter().any(|m| layer_of(m).is_none()),
                            (Pass::Final, _) => true,
                        };
                        if !wanted {
                            continue;
                        }
                        if which == Pass::Exists {
                            out.push((
                                Inst {
                                    key: (0, 0, 0, 0),
                                    timestamp: 0,
                                    ctx,
                                    env: Vec::new(),
                                    set: Vec::new(),
                                    mods: Vec::new(),
                                    card: None,
                                },
                                r.clone(),
                            ));
                            return out;
                        }
                        let mut set = match r {
                            Rule::Affect { set, .. } => self.subjects_env(partial, ctx, args, set),
                            _ => Vec::new(),
                        };
                        // 116.2d: players who paid to ignore this ability's effect.
                        if opts.ignore.is_some() {
                            set.retain(|s| !matches!(s, Subject::Player(p) if self.state.ignores(*p, id, ai)));
                        }
                        let mods = match r {
                            Rule::Affect { mods, .. } => mods.clone(),
                            _ => Vec::new(),
                        };
                        // An ability it got by copying isn't the one its own card has at that index
                        // (707.9e's example: each copy effect's replacement applies in turn).
                        let ki = match &inst.def {
                            AbilityRef::Card { card, .. }
                                if *card != o.card && inst.provenance == Provenance::Printed =>
                            {
                                0x4000_0000 | (card.0 << 10) | (ai & 0x3ff)
                            }
                            _ => ai,
                        };
                        let key = (0u8, (u64::from(id.0.slot) << 32) | u64::from(id.0.generation), ki, ri as u32);
                        // 613.7a: its object's timestamp, or that of the effect that granted the
                        // ability, whichever is later.
                        let timestamp = match inst.provenance {
                            Provenance::Printed => o.timestamp,
                            Provenance::Granted { key, .. } | Provenance::Query { key, .. } => applied
                                .iter()
                                .find(|l| l.key == key)
                                .map_or(o.timestamp, |l| l.timestamp.max(o.timestamp)),
                        };
                        let card = match &inst.def {
                            AbilityRef::Card { card, .. } => Some(*card),
                            AbilityRef::Keyword(_) => None,
                        };
                        out.push((Inst { key, timestamp, ctx, env: args.clone(), set, mods, card }, r.clone()));
                    }
                }
            }
        }
        out
    }

    fn subjects_env(
        &self,
        partial: &Partial,
        ctx: Ctx,
        env: &[crate::value::Value],
        set: &tcg_ir::Expr,
    ) -> Vec<Subject> {
        let v =
            self.eval_in(&|id| partial.get(&id).cloned().or_else(|| self.base_chars(id).map(Arc::new)), ctx, env, set);
        let mut out: Vec<Subject> = v.objects().into_iter().map(Subject::Object).collect();
        out.extend(v.players().into_iter().map(Subject::Player));
        out
    }

    /// Recorded effects (611.2) as instances, with their fixed sets (611.2c).
    fn recorded(&self, hyp: Hyp) -> Vec<(Inst, Rule)> {
        let mut out = Vec::new();
        for e in self.state.effects() {
            // 611.2e, 614.12a: what begins as an object enters isn't true of the card in the zone it
            // leaves, only of the permanent (and of it as it would exist on the battlefield). A permanent
            // spell that enters as a copy is read as the copy while it does (the mana spent on it).
            if let Some(o) = e.follows
                && hyp.is_none_or(|(h, _)| h != o)
                && self.state.object(o).is_some_and(|x| !matches!(x.zone, Zone::Battlefield | Zone::Stack))
            {
                continue;
            }
            // A delayed-start effect isn't active before its turn begins.
            if matches!(e.duration, tcg_ir::Duration::DuringNextTurnOf(_)) && !e.started {
                continue;
            }
            for (ri, r) in e.rules.iter().enumerate() {
                let set: Vec<Subject> = e
                    .sets
                    .get(ri)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(Subject::Object)
                    .chain(e.players.get(ri).cloned().unwrap_or_default().into_iter().map(Subject::Player))
                    .collect();
                let mods = match r {
                    Rule::Affect { mods, .. } => mods.clone(),
                    _ => Vec::new(),
                };
                out.push((
                    Inst {
                        key: (1, u64::from(e.id), 0, ri as u32),
                        timestamp: e.timestamp,
                        ctx: e.ctx,
                        env: e.env.clone(),
                        set,
                        mods,
                        card: None,
                    },
                    r.clone(),
                ));
            }
        }
        out
    }

    /// 614.12 (v0.5 §5.4.5): the projection with `object` on the battlefield under `controller`.
    /// Never cached, never applied.
    pub(crate) fn project_hypothetical(&self, object: ObjectId, controller: PlayerId) -> Projection {
        self.hypothetical.set(Some(object));
        let p = self.project_with(Some((object, controller)));
        self.hypothetical.set(None);
        p
    }

    fn project(&self) -> Projection {
        self.project_with(None)
    }

    fn project_with(&self, hyp: Hyp) -> Projection {
        // (Not as of turn history being read, 800.4i.)
        let departed = self.departed.replace(false);
        let p = self.project_now(hyp);
        self.departed.set(departed);
        p
    }

    fn project_now(&self, hyp: Hyp) -> Projection {
        crate::stats::PROJECT.bump();
        // Projected zones: everything, libraries only while a permanent's static ability may change
        // cards in one (Maskwood Nexus; found by a conversion agent with XMage's test of it). A
        // permanent that copies such a card counts too.
        let copies = self.state.effects().iter().any(|e| {
            e.rules
                .iter()
                .any(|r| matches!(r, Rule::Affect { mods, .. } if mods.iter().any(|m| matches!(m, Mod::CopyOf(..)))))
        });
        let libraries = self.state.battlefield().iter().any(|&o| {
            self.state.object(o).is_some_and(|x| self.db.has_library_rule(x.card))
                || copies && self.copy_source(o).is_some_and(|s| self.db.has_library_rule(s.card))
        });
        let mut partial: Partial = BTreeMap::new();
        let mut ids: Vec<ObjectId> = Vec::new();
        ids.extend(self.state.battlefield());
        ids.extend(self.state.stack());
        ids.extend(self.state.exile());
        ids.extend(self.state.command());
        for p in 0..self.state.players() {
            let pl = self.state.player(PlayerId(p));
            ids.extend(&pl.hand);
            ids.extend(&pl.graveyard);
            // 113.6b: cards in a library with an ability that functions everywhere
            // (Blightsteel Colossus's "from anywhere").
            ids.extend(pl.library.iter().filter(|&&o| {
                libraries
                    || self.state.object(o).is_some_and(|x| {
                        self.db
                            .def(x.card)
                            .abilities
                            .iter()
                            .any(|a| matches!(a.unhidden(), Ability::Static { opts, .. } if opts.anywhere))
                    })
            }));
        }
        ids.extend(hyp.map(|(h, _)| h));
        for id in ids {
            if let Some(mut c) = self.base_chars(id) {
                if let Some((h, controller)) = hyp
                    && h == id
                {
                    c.controller = controller;
                    // 708.2: projected as it will be on the battlefield: a face-down object
                    // there is a 2/2 creature (in a library it has no characteristics at all), or
                    // has what the effect putting it there lists (`base_chars` gave it already).
                    if self.state.object(id).is_some_and(|o| o.face_down && !o.down_as.entering()) {
                        c.types = alloc::vec![tcg_ir::CardType::Creature];
                        c.power = Some(2);
                        c.toughness = Some(2);
                    }
                }
                partial.insert(id, Arc::new(c));
            }
        }
        let recorded = self.recorded(hyp);
        // Fast path: no static ability functions anywhere and no recorded effect.
        if recorded.is_empty()
            && !self.counters_give_statics(&partial)
            && self.instantiate(&partial, Pass::Exists, hyp, &[]).is_empty()
        {
            let mut partial = partial;
            self.apply_keyword_counters(&mut partial);
            self.apply_counters(&mut partial);
            let mut events = self.counter_rules(&partial);
            events.sort_by_key(|r| r.key);
            return Projection { chars: partial, events, ..Projection::default() };
        }
        let mut latched: Vec<Inst> = Vec::new();
        for layer in LAYERS {
            if layer == Layer::Ability {
                self.apply_keyword_counters(&mut partial);
            }
            // 613.4c: counters that modify power and toughness apply in layer 7c too: first, as
            // they depend on nothing, and an effect that reads a power they change depends on them
            // (613.8a); among independent modifications the order doesn't matter.
            if layer == Layer::PtModify {
                self.apply_counters(&mut partial);
            }
            // The effects whose existence, set and values can't change while the layers apply
            // (613.6: already applying; 611.2c-d: from a resolved spell or ability) are taken once
            // per layer; only the static abilities' effects are re-instantiated at each pick. (Taking
            // them all at each pick made a turn with hundreds of "until end of turn" effects crawl:
            // census r1, a random game activating Hyalopterous Lemure 373 times.)
            let mut fixed: Vec<Inst> = Vec::new();
            for l in &latched {
                if l.mods.iter().any(|m| layer_of(m) == Some(layer)) {
                    fixed.push(l.clone());
                }
            }
            for (inst, _) in &recorded {
                if inst.mods.iter().any(|m| layer_of(m) == Some(layer)) && !fixed.iter().any(|c| c.key == inst.key) {
                    fixed.push(inst.clone());
                }
            }
            let fixed_keys: alloc::collections::BTreeSet<_> = fixed.iter().map(|c| c.key).collect();
            let mut applied: alloc::collections::BTreeSet<(u8, u64, u32, u32)> = alloc::collections::BTreeSet::new();
            loop {
                let started: alloc::collections::BTreeSet<_> = latched.iter().map(|l| l.key).collect();
                let statics: Vec<Inst> = self
                    .instantiate(&partial, Pass::Layer(layer), hyp, &latched)
                    .into_iter()
                    .map(|(i, _)| i)
                    .filter(|i| {
                        !applied.contains(&i.key)
                            && !fixed_keys.contains(&i.key)
                            && i.mods.iter().any(|m| layer_of(m) == Some(layer))
                    })
                    .collect();
                let mut cands: Vec<&Inst> =
                    fixed.iter().filter(|c| !applied.contains(&c.key)).chain(statics.iter()).collect();
                if cands.is_empty() {
                    break;
                }
                cands.sort_by_key(|c| (c.timestamp, c.key));
                // 613.8: an effect waits for the effects it depends on; in a loop, timestamps.
                let pick = cands
                    .iter()
                    .position(|c| {
                        // 613.6: an effect that already started applying keeps applying to the same
                        // set; its existence and set can't depend on anything.
                        let fixed = started.contains(&c.key) || c.key.0 == 1;
                        // ... but in layer 7 what it does can, if its amounts aren't fixed.
                        if fixed && !Self::pt_reader(layer, c) {
                            return true;
                        }
                        !cands.iter().any(|d| d.key != c.key && self.depends(&partial, layer, c, d, hyp, fixed))
                    })
                    .unwrap_or(0);
                let inst = cands[pick].clone();
                self.apply_layer(&mut partial, layer, &inst);
                applied.insert(inst.key);
                if let Some(l) = latched.iter_mut().find(|l| l.key == inst.key) {
                    *l = inst;
                } else {
                    latched.push(inst);
                }
            }
            // 113.11: what an object can't have goes once every layer-6 effect has applied, a later one that
            // adds it included.
            if layer == Layer::Ability {
                for l in latched.iter().filter(|l| applied.contains(&l.key)) {
                    for m in &l.mods {
                        let Mod::CantHave(k) = m else { continue };
                        for s in &l.set {
                            if let Subject::Object(id) = s
                                && let Some(c) = partial.get_mut(id).map(Arc::make_mut)
                            {
                                c.abilities.retain(|a| !matches!(&a.def, AbilityRef::Keyword(x) if is_keyword(x, k)));
                            }
                        }
                    }
                }
            }
            // 205.3d: once the types are settled (an effect adding a subtype waits for one giving
            // the type, 613.8a), a subtype gained that corresponds to none of them goes.
            if layer == Layer::Type {
                for l in latched.iter().filter(|l| applied.contains(&l.key) && l.mods.iter().any(gains_subtypes)) {
                    for s in &l.set {
                        if let Subject::Object(id) = s
                            && let Some(c) = partial.get_mut(id).map(Arc::make_mut)
                        {
                            own_subtypes(c);
                        }
                    }
                }
            }
        }
        // Rules from the final abilities (v0.5 §5.4.3).
        let mut proj = Projection { chars: partial.clone(), ..Projection::default() };
        for (mut inst, rule) in self.instantiate(&partial, Pass::Final, hyp, &[]).into_iter().chain(recorded) {
            // 611.2c: only an effect changing characteristics or control fixes its set; a rule
            // effect ("creatures without flying can't block this turn") applies to whatever
            // matches as the game goes on.
            // The parts of one that does both are independent.
            if inst.key.0 == 1
                && let Rule::Affect { set, mods } = &rule
                && mods.iter().any(|m| layer_of(m).is_none())
                && (matches!(set, tcg_ir::Expr::Objects { .. }) || mods.iter().all(|m| layer_of(m).is_none()))
            {
                inst.set = self.subjects_env(&partial, inst.ctx, &inst.env, set);
            }
            match rule {
                Rule::Affect { mods, .. } => {
                    for m in mods.into_iter().filter(|m| layer_of(m).is_none()) {
                        for &s in &inst.set {
                            // 611.3a: `it` in the modification is the object it applies to.
                            let it = match s {
                                Subject::Object(o) => Some(o),
                                Subject::Player(_) => inst.ctx.it,
                            };
                            proj.legal.push(Legal {
                                subject: s,
                                rule: m.clone(),
                                ctx: Ctx { it, ..inst.ctx },
                                env: inst.env.clone(),
                            });
                        }
                    }
                }
                Rule::CostChange { spells, generic } => {
                    proj.cost_increases.push((spells, generic, inst.ctx, inst.env.clone()))
                }
                Rule::CostAdd { spells, cost } => proj.cost_additions.push((spells, cost, inst.ctx, inst.env.clone())),
                Rule::AsYouCascade { exiled, program } => {
                    proj.as_you_cascade.push((program, exiled, inst.ctx, inst.env.clone()))
                }
                Rule::AbilityCostChange { sources, generic, min_one, kind, targeting } => {
                    proj.ability_cost_changes.push(AbilityCostRule {
                        sources,
                        generic,
                        min_one,
                        kind,
                        targeting,
                        ctx: inst.ctx,
                        env: inst.env.clone(),
                    })
                }
                Rule::Forbid(ref pat) => {
                    let who = || match &pat.players {
                        Some(e) => self.eval_in(&|id| partial.get(&id).cloned(), inst.ctx, &inst.env, e).players(),
                        None => self.state.turn_order_from(PlayerId(0)),
                    };
                    match pat.kind {
                        EventKind::LoseGame => proj.cant_lose.extend(who()),
                        EventKind::WinGame => proj.cant_win.extend(who()),
                        _ => {}
                    }
                    proj.events.push(EventRule { key: inst.key, ctx: inst.ctx, env: inst.env, rule });
                }
                Rule::Replace { .. } | Rule::TriggerMod { .. } => {
                    proj.events.push(EventRule { key: inst.key, ctx: inst.ctx, env: inst.env, rule })
                }
            }
        }
        proj.events.extend(self.counter_rules(&partial));
        proj.events.sort_by_key(|r| r.key);
        proj
    }

    /// 122.1c, 122.1h: the effects shield and finality counters create: one of each kind for a permanent,
    /// however many counters. They are the rules', not abilities: a permanent that has lost all abilities
    /// is still protected.
    fn counter_rules(&self, partial: &Partial) -> Vec<EventRule> {
        use alloc::{boxed::Box, sync::Arc, vec};
        use tcg_ir::{Bind, BindKind, Change, EventPattern, Expr, Header, PatCause, Place, Program, ReplaceAction};
        // The keys' ability part: past any index a card's abilities have (`AbilityInst::ident`).
        const COUNTER_RULE: u32 = 0x2000_0000;
        let mut out = Vec::new();
        for &id in self.state.battlefield() {
            let Some(o) = self.state.object(id) else { continue };
            if o.counters.is_empty() {
                continue;
            }
            let has = |kind: &str| o.counters.iter().any(|(k, n)| k == kind && *n > 0);
            let this = || Some(Pred::Is(Box::new(Expr::This)));
            let controller = partial.get(&id).map_or(o.controller, |c| c.controller);
            let mut push = |n: u32, pattern: EventPattern, action: ReplaceAction, binds: u16| {
                out.push(EventRule {
                    key: (0, (u64::from(id.0.slot) << 32) | u64::from(id.0.generation), COUNTER_RULE + n, 0),
                    ctx: Ctx { this: id, you: controller, it: None },
                    env: Vec::new(),
                    rule: Rule::Replace { pattern, cond: None, optional: None, action, binds },
                });
            };
            if has("shield") {
                let remove = |binds: Vec<BindKind>| {
                    let objs = Expr::This;
                    let verb = tcg_ir::Verb::RemoveCounters { objs, kind: "shield".into(), n: Expr::Int(1) };
                    Arc::new(Program { header: Header::default(), body: vec![tcg_ir::Stmt::Verb(verb)], binds })
                };
                let destroyed = EventPattern {
                    object_pred: this(),
                    cause: Some(PatCause::DestroyByEffect),
                    from: Some(ZoneName::Battlefield),
                    ..EventPattern::new(EventKind::Move)
                };
                push(0, destroyed, ReplaceAction::Instead(remove(Vec::new())), 0);
                let damaged = EventPattern { object_pred: this(), ..EventPattern::new(EventKind::Damage) };
                let then = remove(vec![BindKind::Result]);
                push(1, damaged, ReplaceAction::PreventThen(None, then, Bind(0)), 1);
            }
            if has("finality") {
                let dies = EventPattern {
                    object_pred: this(),
                    from: Some(ZoneName::Battlefield),
                    to: Some(ZoneName::Graveyard),
                    ..EventPattern::new(EventKind::Move)
                };
                push(2, dies, ReplaceAction::Modify(vec![Change::To(ZoneName::Exile, Place::Top)]), 0);
            }
        }
        out
    }

    /// 613.8a: does `a` depend on `b` (same layer, applying `b` changes `a`'s existence or what it
    /// applies to)? Decided by applying `b` to a copy of the partial projection.
    fn depends(&self, partial: &Partial, layer: Layer, a: &Inst, b: &Inst, hyp: Hyp, fixed: bool) -> bool {
        let reader = Self::pt_reader(layer, a);
        let mut trial = partial.clone();
        self.apply_layer(&mut trial, layer, b);
        // "… or what it does to any of the things it applies to": in layer 7, its amounts.
        if reader && self.pt_amounts(partial, layer, a) != self.pt_amounts(&trial, layer, a) {
            return true;
        }
        if fixed {
            return false; // its existence and affected set are fixed
        }
        let after = self.instantiate(&trial, Pass::Layer(layer), hyp, &[]);
        match after.iter().find(|(i, _)| i.key == a.key) {
            None => true,
            Some((i, _)) if i.set != a.set => true,
            // "… or what it does to any of the things it applies to": in layer 6, the abilities
            // `a` adds (a grant by query reads abilities other effects grant).
            Some(_) if layer == Layer::Ability => {
                let added = |base: &Partial| -> Vec<(AbilityRef, Vec<crate::value::Value>)> {
                    let mut with = base.clone();
                    self.apply_layer(&mut with, layer, a);
                    let mut out = Vec::new();
                    for s in &a.set {
                        let Subject::Object(id) = s else { continue };
                        let (Some(x), Some(y)) = (base.get(id), with.get(id)) else { continue };
                        // Counted, not by presence: an ability the object already has is still
                        // added again when instances add up (702.83b exalted: Turn to Frog on a
                        // Sublime Archangel looked like it changed what the other Archangel's
                        // grant does, so the grant waited for it and survived; found by XMage).
                        let mut have: Vec<&AbilityInst> = x.abilities.iter().collect();
                        for inst in &y.abilities {
                            match have.iter().position(|z| z.def == inst.def && z.args == inst.args) {
                                Some(i) => {
                                    have.remove(i);
                                }
                                None => out.push((inst.def.clone(), inst.args.clone())),
                            }
                        }
                    }
                    out
                };
                added(partial) != added(&trial)
            }
            // … in layer 2, who it gives control to ("you control enchanted creature" on an Aura
            // whose own control changes).
            Some((i, _)) if layer == Layer::Control && i.ctx.you != a.ctx.you => {
                let given = |base: &Partial, inst: &Inst| -> Vec<Option<PlayerId>> {
                    let mut with = base.clone();
                    self.apply_layer(&mut with, layer, inst);
                    let of = |s: &Subject| match s {
                        Subject::Object(id) => with.get(id).map(|c| c.controller),
                        _ => None,
                    };
                    a.set.iter().map(of).collect()
                };
                given(partial, a) != given(&trial, i)
            }
            Some(_) => false,
        }
    }

    /// Does the effect's part in this sublayer of layer 7 read powers or toughnesses?
    fn pt_reader(layer: Layer, inst: &Inst) -> bool {
        layer >= Layer::PtCda
            && inst.mods.iter().filter(|m| layer_of(m) == Some(layer)).any(|m| match m {
                Mod::CdaPt(a, b) | Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) => reads_pt(a) || reads_pt(b),
                Mod::SetBaseToughness(t) | Mod::SetBasePower(t) => reads_pt(t),
                _ => false,
            })
    }

    /// The amounts of an effect in a sublayer of layer 7, for each object it applies to.
    fn pt_amounts(&self, partial: &Partial, layer: Layer, inst: &Inst) -> Vec<(i64, i64)> {
        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
        let mut out = Vec::new();
        for s in &inst.set {
            let Subject::Object(id) = s else { continue };
            let ctx = Ctx { it: Some(*id), ..inst.ctx };
            let num = |e: &tcg_ir::Expr| self.eval_in(&view, ctx, &inst.env, e).int();
            for m in inst.mods.iter().filter(|m| layer_of(m) == Some(layer)) {
                match m {
                    Mod::CdaPt(a, b) | Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) => out.push((num(a), num(b))),
                    Mod::SetBaseToughness(t) => out.push((0, num(t))),
                    Mod::SetBasePower(t) => out.push((num(t), 0)),
                    _ => {}
                }
            }
        }
        out
    }

    /// 122.1b: whether some keyword counter gives a keyword with a static ability ("can't block", of
    /// decayed): that ability's effect applies like any other's.
    fn counters_give_statics(&self, partial: &Partial) -> bool {
        partial.keys().filter_map(|&id| self.state.object(id)).flat_map(|o| &o.counters).any(|(k, n)| {
            *n > 0
                && KEYWORD_COUNTERS.contains(&k.as_str())
                && self.db.keyword(k).iter().any(|a| matches!(a, Ability::Static { .. }))
        })
    }

    /// 122.1b, 613.1f: keyword counters give their keywords (layer 6). Applied as layer 6 begins:
    /// counters' timestamps aren't kept, so an earlier "loses all abilities" effect removes them
    /// too (a recorded bound).
    fn apply_keyword_counters(&self, partial: &mut Partial) {
        for (id, c) in partial.iter_mut().map(|(i, c)| (i, Arc::make_mut(c))) {
            let Some(o) = self.state.object(*id) else { continue };
            for (k, n) in &o.counters {
                if *n == 0 || !KEYWORD_COUNTERS.contains(&k.as_str()) {
                    continue;
                }
                // Each counter of a keyword made of triggered abilities is an instance that
                // triggers (exalted, 702.83; Emissary of Soulfire's ruling); of another, one is
                // enough.
                let triggers = self.db.keyword(k).iter().any(|a| matches!(a, Ability::Triggered { .. }));
                let has =
                    c.abilities.iter().any(|x| matches!(&x.def, AbilityRef::Keyword(y) if y == k) && x.args.is_empty());
                for i in 0..if triggers { *n } else { u32::from(!has) } {
                    c.abilities.push(AbilityInst {
                        def: AbilityRef::Keyword(k.clone()),
                        args: Vec::new(),
                        provenance: Provenance::Granted { source: *id, key: (3, 0, 0, i) },
                    });
                }
            }
        }
    }

    /// 122.1a, 613.4c: every +X/+Y and -X/-Y counter (+1/+0, -0/-1, +2/+2, …) adds X and Y, in
    /// layer 7c.
    fn apply_counters(&self, partial: &mut Partial) {
        for (id, c) in partial.iter_mut().map(|(i, c)| (i, Arc::make_mut(c))) {
            let Some(o) = self.state.object(*id) else { continue };
            let (mut dp, mut dt) = (0, 0);
            for (kind, n) in &o.counters {
                if let Some((x, y)) = pt_counter(kind) {
                    dp += x * *n as i32;
                    dt += y * *n as i32;
                }
            }
            if dp != 0 {
                c.power = c.power.map(|p| p + dp);
            }
            if dt != 0 {
                c.toughness = c.toughness.map(|t| t + dt);
            }
        }
    }

    fn apply_layer(&self, partial: &mut Partial, layer: Layer, inst: &Inst) {
        for &s in &inst.set {
            let Subject::Object(id) = s else { continue };
            // 613.2b: face down, it has the characteristics 708.2 gives it, whatever it is a copy of.
            if layer == Layer::Copy
                && self
                    .state
                    .object(id)
                    .is_some_and(|o| o.face_down && matches!(o.zone, Zone::Stack | Zone::Battlefield))
            {
                continue;
            }
            for (mi, m) in inst.mods.iter().enumerate().filter(|(_, m)| layer_of(m) == Some(layer)) {
                let ctx = Ctx { it: Some(id), ..inst.ctx };
                // Read what the modification needs before changing anything (no copy of the
                // partial projection).
                let (copy, ctrl, pt_a, pt_b) = {
                    let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
                    let num = |e: &tcg_ir::Expr| self.eval_in(&view, ctx, &inst.env, e).int() as i32;
                    match m {
                        // 707.2b: a recorded copy effect uses the values it got as it began.
                        Mod::CopyOf(e, _) => (
                            self.recorded_copy(inst).or_else(|| {
                                self.eval_in(&view, ctx, &inst.env, e)
                                    .objects()
                                    .first()
                                    .and_then(|&o| view(o))
                                    .map(Arc::unwrap_or_clone)
                            }),
                            None,
                            0,
                            0,
                        ),
                        // 800.4a-b: an effect giving control to a player who left the game has
                        // ended; an object never changes to their control.
                        Mod::Control(e) => {
                            let to = self.eval_in(&view, ctx, &inst.env, e).players().first().copied();
                            (None, to.filter(|p| self.state.player(*p).lost.is_none()), 0, 0)
                        }
                        Mod::SetBasePt(a, b) | Mod::ModifyPt(a, b) | Mod::CdaPt(a, b) => (None, None, num(a), num(b)),
                        Mod::SetBaseToughness(t) => (None, None, 0, num(t)),
                        Mod::SetBasePower(t) => (None, None, num(t), 0),
                        // 614.12a: no type chosen (a copy that never entered): no type.
                        Mod::AddSubtypeValue(e) => match self.eval_in(&view, ctx, &inst.env, e) {
                            crate::value::Value::Int(n) => (None, None, n as i32, 0),
                            _ => (None, None, -1, 0),
                        },
                        _ => (None, None, 0, 0),
                    }
                };
                // Grant by query (613.1f): the instances the selected objects have now, of the
                // kinds asked for, with their arguments (a re-granted ability keeps its
                // referents; its provenance becomes this effect).
                let lend: Vec<AbilityInst> = match m {
                    Mod::AbilitiesOf { from, kind } => {
                        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
                        let db = &self.db;
                        let wanted = |a: &AbilityInst| match (&a.def, kind) {
                            (_, tcg_ir::AbilityKind::All) => true,
                            // 702.1: a keyword stands for its abilities (crew and equip for an
                            // activated one, annihilator for a triggered one).
                            (AbilityRef::Keyword(k), tcg_ir::AbilityKind::Activated) => {
                                db.keyword(k).iter().any(|x| matches!(x.unhidden(), Ability::Activated { .. }))
                            }
                            (AbilityRef::Keyword(k), tcg_ir::AbilityKind::Triggered) => {
                                db.keyword(k).iter().any(|x| matches!(x.unhidden(), Ability::Triggered { .. }))
                            }
                            (AbilityRef::Keyword(_), tcg_ir::AbilityKind::Static) => true,
                            (AbilityRef::Card { card, index }, k) => {
                                matches!(
                                    (db.def(*card).abilities.get(*index as usize).map(|x| x.unhidden()), k),
                                    (Some(tcg_ir::Ability::Activated { .. }), tcg_ir::AbilityKind::Activated)
                                        | (Some(tcg_ir::Ability::Triggered { .. }), tcg_ir::AbilityKind::Triggered)
                                        | (Some(tcg_ir::Ability::Static { .. }), tcg_ir::AbilityKind::Static)
                                )
                            }
                        };
                        self.eval_in(&view, ctx, &inst.env, from)
                            .objects()
                            .into_iter()
                            .filter(|&o| o != id)
                            // Only cards the engine supports lend abilities (the capability gate).
                            .filter(|&o| {
                                self.state.object(o).is_some_and(|x| self.db.support(x.card).is_some_and(|r| r.is_ok()))
                            })
                            .filter_map(view)
                            .flat_map(|c| c.abilities.clone())
                            .filter(wanted)
                            .collect()
                    }
                    _ => Vec::new(),
                };
                // 305.6: the basic land types' mana abilities of the lands lent from (activated
                // abilities, or all).
                let lend_mana: u8 = match m {
                    Mod::AbilitiesOf { from, kind: tcg_ir::AbilityKind::Activated | tcg_ir::AbilityKind::All } => {
                        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
                        self.eval_in(&view, ctx, &inst.env, from)
                            .objects()
                            .into_iter()
                            .filter(|&o| o != id)
                            .filter_map(view)
                            .fold(0u8, |m, c| m | c.intrinsic_mana())
                    }
                    _ => 0,
                };
                // The card of the effect's source, for `GrantOwn` and inline grants: as it last
                // existed when it has left its zone (608.2h: a resolved spell's effect grants
                // after the spell is in the graveyard; the grant was dropped: Arm with Aether,
                // found by XMage).
                // A recorded effect keeps the card of the ability that made it: a copy's is the copied
                // card (707.2; Echoing Deeps as Urza's Saga, found by XMage), and past the turn (Cosima's
                // "it gains …" on the exiled card; found by XMage).
                let own_card = || {
                    inst.card
                        .or_else(|| {
                            (inst.key.0 == 1)
                                .then(|| self.state.effects().iter().find(|e| u64::from(e.id) == inst.key.1))
                                .flatten()
                                .and_then(|e| e.source_card)
                        })
                        .or_else(|| self.state.object(inst.ctx.this).map(|o| o.card))
                        .or_else(|| self.state.lki(inst.ctx.this).map(|l| l.card))
                };
                // A grant's arguments: evaluated for this object (`it`), from the effect's
                // bindings; a resolving effect's were fixed when it began (611.2c).
                let grant_args: Vec<crate::value::Value> = match m {
                    Mod::AddAbility(a) if matches!(a.as_ref(), Ability::Keyword(..)) => {
                        let Ability::Keyword(_, es) = a.as_ref() else { unreachable!() };
                        self.grant_values(inst, id, mi as u32, es, partial)
                    }
                    Mod::Grant { args, .. } => self.grant_values(inst, id, mi as u32, args, partial),
                    _ => Vec::new(),
                };
                let Some(c) = partial.get_mut(&id).map(Arc::make_mut) else { continue };
                match m {
                    // 707.2: the copiable values; controller and status aren't copied.
                    Mod::CopyOf(_, except) => {
                        if let Some(src) = copy {
                            let controller = c.controller;
                            *c = Chars { controller, ..self.unbestowed(src) };
                            // 709.5b: both halves of a Room are copiable values; which half's
                            // text the copy has is its own unlocked designations' (709.5d: none,
                            // unless a half was cast).
                            if self.state.object(id).is_some_and(|o| o.zone == Zone::Battlefield)
                                && let Some(r) = self.room_chars(c.card, self.state.unlocked(id), controller)
                            {
                                *c = r;
                            }
                            // 707.9b: exceptions are part of the copiable values.
                            if !except.is_empty() {
                                self.apply_exceptions(partial, inst, id, except);
                            }
                        }
                    }
                    Mod::GrantOwn(i) => {
                        // A hidden keyword is granted as that keyword (backup's "deathtouch"; a
                        // card ability wouldn't be read as one).
                        let keyword = own_card().and_then(|card| match self.db.def(card).abilities.get(*i as usize) {
                            Some(a) => match a.unhidden() {
                                Ability::Keyword(k, es) => Some((k.clone(), es.clone())),
                                _ => None,
                            },
                            None => None,
                        });
                        if let Some((k, es)) = keyword {
                            let args = es.iter().map(|e| self.eval(inst.ctx, &inst.env, e)).collect();
                            c.abilities.push(AbilityInst {
                                def: AbilityRef::Keyword(k),
                                args,
                                provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                            });
                        } else if let Some(card) = own_card() {
                            c.abilities.push(AbilityInst {
                                def: AbilityRef::Card { card, index: *i },
                                args: Vec::new(),
                                provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                            });
                        }
                    }
                    Mod::AbilitiesOf { .. } => {
                        c.lent_mana |= lend_mana;
                        for a in &lend {
                            // The same definition with the same arguments only once.
                            if !c.abilities.iter().any(|x| x.def == a.def && x.args == a.args) {
                                c.abilities.push(AbilityInst {
                                    def: a.def.clone(),
                                    args: a.args.clone(),
                                    provenance: Provenance::Query { source: inst.ctx.this, key: inst.key },
                                });
                            }
                        }
                    }
                    Mod::Control(_) => {
                        if let Some(p) = ctrl {
                            c.controller = p;
                        }
                    }
                    Mod::SetTypes(ts) => {
                        let keep: Vec<CardType> = c
                            .types
                            .iter()
                            .copied()
                            .filter(|t| matches!(t, CardType::Instant | CardType::Sorcery))
                            .collect();
                        let before = core::mem::replace(&mut c.types, keep);
                        c.types.extend(ts.iter().copied());
                        c.types.sort();
                        c.types.dedup();
                        // 205.1a: a removed card type takes its correlated subtypes with it,
                        // unless they're also subtypes of a card type the object still has.
                        let types = &c.types;
                        c.subtypes.retain(|s| {
                            let set = crate::subtypes::set_of(s);
                            let had = before.iter().any(|&t| set.correlated(t));
                            !had || types.iter().any(|&t| set.correlated(t))
                        });
                    }
                    // 205.1a: "isn't a creature": the type goes, with the subtypes only it had.
                    Mod::RemoveTypes(ts) => {
                        let before = c.types.clone();
                        c.types.retain(|t| !ts.contains(t));
                        let types = &c.types;
                        c.subtypes.retain(|s| {
                            let set = crate::subtypes::set_of(s);
                            let had = before.iter().any(|&t| set.correlated(t));
                            !had || types.iter().any(|&t| set.correlated(t))
                        });
                    }
                    Mod::AddTypes(ts) => {
                        c.types.extend(ts.iter().copied());
                        c.types.sort();
                        c.types.dedup();
                    }
                    Mod::RemoveSupertypes(v) => c.supertypes.retain(|s| !v.contains(s)),
                    Mod::AddSupertypes(v) => {
                        c.supertypes.extend(v.iter().copied());
                        c.supertypes.sort();
                        c.supertypes.dedup();
                    }
                    Mod::AllCreatureTypes => {
                        c.subtypes.extend(tcg_ir::CREATURE_TYPES.iter().map(|t| String::from(*t)));
                        c.subtypes.sort();
                        c.subtypes.dedup();
                    }
                    Mod::NoCreatureTypes => c.subtypes.retain(|s| !self.db.is_creature_type(s)),
                    // 205.1a: the new subtypes replace the existing ones of the same set only
                    // (creature types, land types, artifact types, …): a Spirit Equipment creature
                    // made a Zombie stays an Equipment.
                    Mod::SetSubtypes(new) => {
                        use crate::subtypes::{SubtypeSet, set_of};
                        let sets: Vec<SubtypeSet> = new.iter().map(|s| set_of(s)).collect();
                        c.subtypes.retain(|s| !sets.contains(&set_of(s)));
                        // 305.7: setting a basic land type removes the abilities from its rules text.
                        if c.is(CardType::Land) && new.iter().any(|s| BASIC_LAND_TYPES.contains(&s.as_str())) {
                            c.abilities.clear();
                        }
                        c.subtypes.extend(new.iter().cloned());
                        c.subtypes.sort();
                        c.subtypes.dedup();
                    }
                    Mod::AddSubtypeValue(_) => {
                        if let Ok(i) = usize::try_from(pt_a)
                            && let Some(t) = self.db.creature_types().get(i).cloned()
                            && !c.subtypes.contains(&t)
                        {
                            c.subtypes.push(t);
                            c.subtypes.sort();
                        }
                    }
                    Mod::AddSubtypes(new) => {
                        c.subtypes.extend(new.iter().cloned());
                        c.subtypes.sort();
                        c.subtypes.dedup();
                    }
                    // 105.2c: "colorless" (index 5) has no bit.
                    Mod::SetColors(cs) => {
                        c.colors = cs.iter().filter(|&&x| x < 5).fold(0u8, |m, &x: &ColorIndex| m | 1 << x)
                    }
                    Mod::AddColors(cs) => c.colors |= cs.iter().filter(|&&x| x < 5).fold(0u8, |m, &x| m | 1 << x),
                    Mod::AddAbility(a) => {
                        // 702.9c and similar: an identical instance is redundant (a keyword
                        // without arguments only once); one with other arguments is another.
                        if let Ability::Keyword(k, _) = a.as_ref() {
                            let args = grant_args.clone();
                            // A keyword made of triggered abilities isn't redundant: each instance
                            // triggers separately (702.85c cascade, 702.86b annihilator, 702.45b
                            // bushido, 702.83b exalted; found by a conversion agent: Zhulodok's
                            // "cascade, cascade" was one cascade).
                            // (The definition is looked up only for a duplicate: rare, and the
                            // lookup is a scan.)
                            let dup = c
                                .abilities
                                .iter()
                                .any(|x| matches!(&x.def, AbilityRef::Keyword(y) if y == k) && x.args == args);
                            if !dup
                                || self.db.keyword(k).iter().any(|x| match x.unhidden() {
                                    Ability::Triggered { .. } => true,
                                    // 702.164b: toxic values add up.
                                    Ability::Static { rules, .. } => rules.iter().any(|r| {
                                        matches!(r, Rule::Affect { mods, .. }
                                            if mods.iter().any(|m| matches!(m, Mod::Toxic(_))))
                                            // 702.44d (sunburst), 702.43b: each one enters it with counters.
                                            || matches!(r, Rule::Replace {
                                                action: tcg_ir::ReplaceAction::Modify(cs), ..
                                            } if cs.iter().any(|c| matches!(c, tcg_ir::Change::WithCounters(..))))
                                            // 702.136b riot, 702.82 devour, unleash: an "as it enters" choice is
                                            // made for each instance (Rhythm of the Wild's ruling: two riots give
                                            // two counters, a counter and haste, or haste twice).
                                            || matches!(r, Rule::Replace {
                                                action: tcg_ir::ReplaceAction::AsEnters(_), ..
                                            })
                                    }),
                                    _ => false,
                                })
                            {
                                c.abilities.push(AbilityInst {
                                    def: AbilityRef::Keyword(k.clone()),
                                    args,
                                    provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                                });
                            }
                        }
                    }
                    Mod::Grant { index, .. } => {
                        if let Some(card) = own_card() {
                            c.abilities.push(AbilityInst {
                                def: AbilityRef::Card { card, index: *index },
                                args: grant_args.clone(),
                                provenance: Provenance::Granted { source: inst.ctx.this, key: inst.key },
                            });
                        }
                    }
                    Mod::LoseAbility(k) | Mod::CantHave(k) => {
                        c.abilities.retain(|a| !matches!(&a.def, AbilityRef::Keyword(x) if is_keyword(x, k)))
                    }
                    Mod::LoseAllAbilities => {
                        c.abilities.clear();
                        // 305.6: its basic land types' mana abilities (from layer 4) and lent ones.
                        c.lent_mana = LOST_OWN_MANA;
                    }
                    Mod::SetBasePt(..) | Mod::CdaPt(..) => (c.power, c.toughness) = (Some(pt_a), Some(pt_b)),
                    Mod::ModifyPt(..) => {
                        c.power = c.power.map(|p| p + pt_a);
                        c.toughness = c.toughness.map(|t| t + pt_b);
                    }
                    Mod::SwitchPt => (c.power, c.toughness) = (c.toughness, c.power),
                    Mod::SetBaseToughness(_) => c.toughness = Some(pt_b),
                    // 208.4a, 613.4b: base power only.
                    Mod::SetBasePower(_) => c.power = Some(pt_a),
                    _ => {}
                }
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // Legality and cost reads (v0.5 §5.4.3)

    pub(crate) fn legal_mods(&self, s: Subject) -> Vec<(Mod, Ctx)> {
        self.with_projection(|p| p.legal.iter().filter(|l| l.subject == s).map(|l| (l.rule.clone(), l.ctx)).collect())
    }

    /// The players' rules about their library's top card and ascend (401.5, 702.131b), each once.
    pub(crate) fn top_and_ascend(&self) -> Vec<(PlayerId, Mod)> {
        self.with_projection(|p| {
            let mut out: Vec<(PlayerId, Mod)> = Vec::new();
            for l in &p.legal {
                let Subject::Player(q) = l.subject else { continue };
                if matches!(l.rule, Mod::Ascends | Mod::LookAtTop | Mod::RevealTop | Mod::PlayFromTop(_))
                    && !out.iter().any(|(x, m)| *x == q && *m == l.rule)
                {
                    out.push((q, l.rule.clone()));
                }
            }
            out
        })
    }

    /// 401.5: whether `p` may play lands from the top of their library.
    pub(crate) fn lands_from_top(&self, p: PlayerId) -> bool {
        self.with_projection(|x| x.legal.iter().any(|l| l.subject == Subject::Player(p) && l.rule == Mod::LandsFromTop))
    }

    /// `legal_mods`, with each rule's bindings.
    pub(crate) fn legal_mods_env(&self, s: Subject) -> Vec<(Mod, Ctx, Vec<crate::value::Value>)> {
        self.with_projection(|p| {
            p.legal.iter().filter(|l| l.subject == s).map(|l| (l.rule.clone(), l.ctx, l.env.clone())).collect()
        })
    }

    /// 601.2f: the change to the generic mana for casting this card (increases minus reductions).
    pub(crate) fn cost_change(&self, card: ObjectId) -> i32 {
        let incs = self.with_projection(|p| p.cost_increases.clone());
        incs.iter().map(|(pred, n, ctx, env)| self.cost_change_of(*ctx, env, card, pred, n)).sum()
    }

    /// 601.2f: the additional costs that apply to casting this spell (Terror of the Peaks's "cost
    /// an additional 3 life"), read once its targets are chosen.
    pub(crate) fn cost_additions(&self, spell: ObjectId) -> Vec<tcg_ir::Cost> {
        let adds = self.with_projection(|p| p.cost_additions.clone());
        adds.into_iter()
            .filter(|(pred, _, ctx, env)| self.matches(*ctx, env, spell, pred))
            .map(|(_, c, ..)| c)
            .collect()
    }

    /// 601.2f: what one cost change adds to a spell's generic mana (0 if it doesn't apply). While
    /// pricing a card for the best targets it could have, a reduction that depends on targets
    /// applies if it could; an increase only if it does.
    pub(crate) fn cost_change_of(
        &self,
        ctx: Ctx,
        env: &[crate::value::Value],
        card: ObjectId,
        pred: &tcg_ir::Pred,
        n: &tcg_ir::Expr,
    ) -> i32 {
        if self.matches(ctx, env, card, pred) {
            return self.cost_delta(ctx, env, n);
        }
        if self.target_pricing.get().is_none() {
            return 0;
        }
        self.target_probe.set(true);
        let could = self.matches(ctx, env, card, pred);
        self.target_probe.set(false);
        if could { self.cost_delta(ctx, env, n).min(0) } else { 0 }
    }

    /// The amount of a cost change: a reduction is compiled as `0 - N`. A negative N is zero
    /// (107.1b: "costs {X} less, where X is this creature's power" of a creature with power -1).
    fn cost_delta(&self, ctx: Ctx, env: &[crate::value::Value], n: &tcg_ir::Expr) -> i32 {
        match n {
            tcg_ir::Expr::Sub(zero, less) if **zero == tcg_ir::Expr::Int(0) => {
                -(self.eval(ctx, env, less).int().max(0) as i32)
            }
            _ => self.eval(ctx, env, n).int().max(0) as i32,
        }
    }

    /// 602.2b, 601.2f: an activated ability's cost with the changes to its source's abilities
    /// applied to the generic part (not below {0}; with a min-one change, the mana not below one).
    pub(crate) fn ability_cost(&self, source: ObjectId, act: Option<Activation>, cost: &tcg_ir::Cost) -> tcg_ir::Cost {
        let mut c = cost.clone();
        let (n, min_one) = self.ability_cost_change(source, act);
        if n != 0
            && let Some(m) = c.mana.as_mut()
        {
            // (107.4h: a change to the generic part never touches {S}.)
            let others = m.colored.iter().sum::<u32>()
                + m.colorless
                + m.snow
                + m.phyrexian.iter().sum::<u32>()
                + m.hybrid.iter().chain(&m.twobrid).map(|&k| u32::from(k)).sum::<u32>();
            let before = m.generic + others;
            m.generic = m.generic.saturating_add_signed(n);
            if min_one && before >= 1 && m.generic + others == 0 {
                m.generic = 1;
            }
        }
        // 601.2b: whichever cost is chosen.
        for p in c.parts.iter_mut() {
            if let tcg_ir::CostPart::OneOf(ways) = p {
                for w in ways.iter_mut() {
                    *w = self.ability_cost(source, act, w);
                }
            }
        }
        c
    }

    /// 702.193a: a power-up ability's cost, reduced by its permanent's mana cost (what it is now; none
    /// for a token without one) if the permanent entered this turn (702.193b, 118.7).
    pub(crate) fn power_up_cost(&self, source: ObjectId, cost: &tcg_ir::Cost) -> tcg_ir::Cost {
        let mut c = cost.clone();
        let entered = tcg_ir::Pred::ArrivedThisTurn { from: None, discarded: false };
        let Some(ch) = self.chars(source) else { return c };
        if let (Some(m), Some(by)) = (c.mana.as_mut(), ch.mana_cost)
            && self.matches(crate::interp::Ctx { this: source, you: ch.controller, it: None }, &[], source, &entered)
        {
            *m = m.reduced_by(&by);
        }
        c
    }

    /// 702.193a: the designation that remembers a power-up ability was activated: "only once", by this
    /// object (a new object after a zone change, 400.7, may again).
    pub(crate) fn powered_up(&self, source: ObjectId, ability: u16) -> bool {
        self.state.designation(source, &power_up_name(ability)).is_some()
    }

    /// 702.177a: whether this object has activated its exhaust ability (by its index) already.
    pub(crate) fn exhausted(&self, source: ObjectId, ability: u16) -> bool {
        self.state.designation(source, &exhaust_name(ability)).is_some()
    }

    /// The change to the generic part of the activation costs of `source`'s abilities, and whether it
    /// can't take the mana below one.
    pub(crate) fn ability_cost_change(&self, source: ObjectId, act: Option<Activation>) -> (i32, bool) {
        let changes = self.with_projection(|p| p.ability_cost_changes.clone());
        let mut n = 0i32;
        let mut min_one = false;
        for r in &changes {
            if !self.matches(r.ctx, &r.env, source, &r.sources) {
                continue;
            }
            // Only that keyword's abilities: an ability not known to be one isn't. Power-up and exhaust
            // (702.193a, 702.177a) mark the ability itself.
            if let Some(k) = &r.kind
                && !act.is_some_and(|a| {
                    let opts = a.ability.and_then(|i| match self.db.def(a.card).abilities.get(i as usize) {
                        Some(x) => match x.unhidden() {
                            tcg_ir::Ability::Activated { opts, .. } => Some(opts),
                            _ => None,
                        },
                        None => None,
                    });
                    match k.as_str() {
                        "power-up" => opts.is_some_and(|o| o.power_up),
                        "exhaust" => opts.is_some_and(|o| o.exhaust),
                        _ => self.db.holds_keyword_kind(a.card, k),
                    }
                })
            {
                continue;
            }
            // 601.2c: the targets chosen; none chosen yet (an offer): the best ones.
            if let Some(t) = &r.targeting
                && let Some(o) = act.and_then(|a| a.object)
            {
                let targets = self.state.stack_data(o).map(|d| d.targets.clone()).unwrap_or_default();
                let any = targets.iter().flatten().any(|c| match c {
                    crate::protocol::TargetChoice::Object(x) => self.matches(r.ctx, &r.env, *x, t),
                    crate::protocol::TargetChoice::Player(_) => false,
                });
                if !any {
                    continue;
                }
            }
            n += self.cost_delta(r.ctx, &r.env, &r.generic);
            min_one |= r.min_one;
        }
        (n, min_one)
    }

    /// `Forbid` and replacement rules from the projection.
    pub(crate) fn event_rules(&self) -> Vec<EventRule> {
        self.with_projection(|p| p.events.clone())
    }

    pub(crate) fn cant_lose(&self, p: PlayerId) -> bool {
        self.with_projection(|x| x.cant_lose.contains(&p))
    }

    /// 608.2h: an object's characteristics, or for one that left its zone, as it last existed.
    pub(crate) fn chars_or_lki(&self, id: ObjectId) -> Option<Arc<Chars>> {
        self.chars(id).or_else(|| self.state.lki(id).map(|l| l.chars.clone()))
    }

    /// 707.2, 702.103b: what bestowed does isn't copiable: a bestowed Aura's copiable values are its
    /// card's.
    fn unbestowed(&self, mut c: Chars) -> Chars {
        let Some(base) = self.db.bestow_base(c.card) else { return c };
        let face = core::mem::replace(&mut c.card, base);
        let d = self.db.def(base);
        (c.types, c.subtypes) = (d.types.clone(), d.subtypes.clone());
        (c.power, c.toughness) = (d.power, d.toughness);
        c.abilities.retain_mut(|a| match &mut a.def {
            AbilityRef::Card { card, index } if *card == face => {
                *card = base;
                usize::from(*index) < d.abilities.len()
            }
            _ => true,
        });
        c
    }

    /// 707.2b: the copiable values a recorded copy effect fixed as it began.
    fn recorded_copy(&self, inst: &Inst) -> Option<Chars> {
        if inst.key.0 != 1 {
            return None;
        }
        self.state.effects().iter().find(|e| u64::from(e.id) == inst.key.1).and_then(|e| e.copied.as_deref().cloned())
    }

    /// 707.9b: the exceptions of a copy effect on an object, part of its copiable values, applied
    /// in the order of the layers. (`key.2 == 1`: their arguments aren't the recorded grants'.)
    fn apply_exceptions(&self, partial: &mut Partial, inst: &Inst, id: ObjectId, except: &[Mod]) {
        // 707.9d: a characteristic-defining ability that defines a characteristic the exceptions
        // provide isn't copied.
        let db = &self.db;
        if let Some(c) = partial.get_mut(&id).map(Arc::make_mut) {
            if except.iter().any(|m| matches!(m, Mod::SetBasePt(..))) {
                c.abilities.retain(|a| match &a.def {
                    AbilityRef::Card { card, index } => {
                        !db.def(*card).abilities.get(*index as usize).is_some_and(|ab| {
                            matches!(ab.unhidden(), Ability::Static { rules, .. }
                                if rules.iter().any(|r| matches!(r, Rule::Affect { mods, .. }
                                    if mods.iter().any(|m| matches!(m, Mod::CdaPt(..))))))
                        })
                    }
                    AbilityRef::Keyword(_) => true,
                });
            }
            let creature = |s: &String| crate::subtypes::set_of(s) == crate::subtypes::SubtypeSet::Creature;
            if except.iter().any(|m| matches!(m, Mod::SetSubtypes(v) if v.iter().any(creature))) {
                c.abilities.retain(|a| !matches!(&a.def, AbilityRef::Keyword(k) if k == "changeling"));
            }
        }
        let x = Inst {
            key: (inst.key.0, inst.key.1, 1, inst.key.3),
            timestamp: inst.timestamp,
            ctx: inst.ctx,
            env: inst.env.clone(),
            set: alloc::vec![Subject::Object(id)],
            mods: except.to_vec(),
            card: inst.card,
        };
        for layer in [Layer::Type, Layer::Color, Layer::Ability, Layer::PtSet] {
            self.apply_layer(partial, layer, &x);
        }
        if let Some(c) = partial.get_mut(&id).map(Arc::make_mut) {
            // 702.73a, 604.3a: changeling got from the copy effect defines its types.
            let changeling = |m: &Mod| {
                matches!(m, Mod::AddAbility(a)
                    if matches!(a.as_ref(), Ability::Keyword(k, _) if k == "changeling"))
            };
            if except.iter().any(changeling) {
                c.subtypes.extend(tcg_ir::CREATURE_TYPES.iter().map(|t| String::from(*t)));
                c.subtypes.sort();
                c.subtypes.dedup();
            }
            if except.iter().any(|m| gains_subtypes(m) || changeling(m)) {
                own_subtypes(c);
            }
            // 707.9b, 202.3a: "it has no mana cost": its mana value is 0.
            if except.contains(&Mod::NoManaCost) {
                c.mana_cost = None;
                c.mana_value = 0;
            }
        }
    }

    /// The copy effects recorded on an object (613.2a), oldest first: the effect and its rule.
    fn copy_effects(&self, o: ObjectId) -> Vec<(&crate::state::RecordedEffect, usize)> {
        let is_copy =
            |r: &Rule| matches!(r, Rule::Affect { mods, .. } if mods.iter().any(|m| matches!(m, Mod::CopyOf(..))));
        self.state
            .effects()
            .iter()
            .flat_map(|e| (0..e.rules.len()).map(move |i| (e, i)))
            .filter(|(e, i)| e.sets.get(*i).is_some_and(|s| s.contains(&o)) && is_copy(&e.rules[*i]))
            .collect()
    }

    /// The copy effect applied last to an object: the effect and the index of its rule (707.9e).
    pub(crate) fn last_copy_effect(&self, o: ObjectId) -> Option<(u32, usize)> {
        self.copy_effects(o).last().map(|(e, i)| (e.id, *i))
    }

    /// 707.2, 613.2c: an object's copiable values: its printed face (the face it shows, 712), or
    /// its face-down status, as modified by copy effects and their exceptions; as it last existed if
    /// it has left its zone (608.2h).
    pub(crate) fn copiable_values(&self, o: ObjectId) -> Option<Chars> {
        let Some(base) = self.base_chars(o) else {
            return self.copy_source(o).map(|s| self.source_chars(o, &s));
        };
        let mut partial: Partial = BTreeMap::new();
        partial.insert(o, Arc::new(base));
        for (e, i) in self.copy_effects(o) {
            let Rule::Affect { mods, .. } = &e.rules[i] else { continue };
            let inst = Inst {
                key: (1, u64::from(e.id), 0, i as u32),
                timestamp: e.timestamp,
                ctx: e.ctx,
                env: e.env.clone(),
                set: alloc::vec![Subject::Object(o)],
                mods: mods.clone(),
                card: None,
            };
            self.apply_layer(&mut partial, Layer::Copy, &inst);
        }
        partial.remove(&o).map(|c| self.unbestowed(Arc::unwrap_or_clone(c)))
    }

    /// 707.2: what a token that copies this object is created from. A plain object's is its
    /// definition (707.8a: with the face that's up, so that a double-faced token has both); one whose
    /// values were changed by another copy effect or by being face down, those values.
    pub(crate) fn copy_source(&self, o: ObjectId) -> Option<crate::state::CopySource> {
        use crate::state::CopySource;
        let Some(x) = self.state.object(o) else {
            let l = self.state.lki(o)?;
            return Some(l.copy.as_deref().cloned().unwrap_or(CopySource { card: l.card, ..Default::default() }));
        };
        let stacked = matches!(x.zone, Zone::Stack | Zone::Battlefield);
        let effects = self.copy_effects(o);
        // A token copy's own exceptions (`CopyOf(It, …)`) modify both of its faces; they go along.
        let own = |(e, i): &(&crate::state::RecordedEffect, usize)| {
            e.copied.is_none()
                && matches!(&e.rules[*i], Rule::Affect { mods, .. }
                    if matches!(mods.as_slice(), [Mod::CopyOf(tcg_ir::Expr::It, _)]))
        };
        if !x.face_down && effects.iter().all(own) {
            let mut except = Vec::new();
            for (e, i) in effects {
                if let Rule::Affect { mods, .. } = &e.rules[i]
                    && let [Mod::CopyOf(_, m)] = mods.as_slice()
                {
                    except.push((m.clone(), e.ctx.this, e.ctx.you, e.env.clone(), e.source_card));
                }
            }
            // 719.3d: a copy of a prototyped permanent has the prototype's characteristics.
            let card = match self.db.prototype_of(x.card) {
                Some(p) if x.prototyped && stacked => p,
                _ => x.card,
            };
            return Some(CopySource {
                card,
                transformed: x.transformed && stacked,
                pt: x.base_pt,
                except,
                values: None,
            });
        }
        let values = self.copiable_values(o)?;
        if x.face_down {
            // Nothing of the card it is may follow.
            let values = Chars { card: self.db.blank(), ..values };
            return Some(CopySource { card: values.card, values: Some(values.into()), ..Default::default() });
        }
        let printed = self.card_chars(values.card, values.controller, true);
        let card = values.card;
        // (707.8a: a permanent that only copies a double-faced one has a single face: its values
        // stay, whichever face of the definition is up.)
        let own_face = values != printed || self.db.back_of(card).is_some();
        Some(CopySource { card, values: own_face.then(|| values.into()), ..Default::default() })
    }

    /// The copiable values a copy source stands for (an object that has left its zone).
    fn source_chars(&self, o: ObjectId, s: &crate::state::CopySource) -> Chars {
        if let Some(v) = &s.values {
            return (**v).clone();
        }
        let face = if s.transformed { self.db.back_of(s.card).unwrap_or(s.card) } else { s.card };
        let mut c = self.card_chars(face, PlayerId(0), true);
        if s.transformed && !self.db.def(s.card).modal {
            c.mana_value = self.db.def(s.card).mana_cost.map_or(0, |m| m.mana_value());
        }
        if let Some((p, t)) = s.pt {
            (c.power, c.toughness) = (Some(p), Some(t));
        }
        let mut partial: Partial = BTreeMap::new();
        partial.insert(o, Arc::new(c));
        for (mods, this, you, env, card) in &s.except {
            let inst = Inst {
                key: (4, 0, 0, 0),
                timestamp: 0,
                ctx: Ctx { this: *this, you: *you, it: None },
                env: env.clone(),
                set: Vec::new(),
                mods: Vec::new(),
                card: *card,
            };
            self.apply_exceptions(&mut partial, &inst, o, mods);
        }
        Arc::unwrap_or_clone(partial.remove(&o).expect("inserted above"))
    }

    pub(crate) fn cant_win(&self, p: PlayerId) -> bool {
        self.with_projection(|x| x.cant_win.contains(&p))
    }

    /// The abilities of an object as (card, index) of its printed or copied card, for activation.
    /// The arguments of a grant to `subject`: a resolving effect's, as recorded when it
    /// began (611.2c); a static ability's, evaluated now (611.3a).
    fn grant_values(
        &self,
        inst: &Inst,
        subject: ObjectId,
        mi: u32,
        es: &[tcg_ir::Expr],
        partial: &Partial,
    ) -> Vec<crate::value::Value> {
        if inst.key.0 == 1
            && inst.key.2 == 0
            && let Some(e) = self.state.effects().iter().find(|e| u64::from(e.id) == inst.key.1)
            && let Some(g) = e.grant_args.iter().find(|g| g.0 == inst.key.3 && g.1 == mi && g.2 == subject)
        {
            return g.3.clone();
        }
        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
        let ctx = Ctx { it: Some(subject), ..inst.ctx };
        es.iter()
            .map(|e| self.half_cost(subject, e).unwrap_or_else(|| self.eval_in(&view, ctx, &inst.env, e)))
            .collect()
    }

    /// 709.3a: "its mana cost" of a split card given as an ability's cost (Snapcaster Mage) is that of
    /// the half being cast: the card itself stands for it until the half is known (`fix_cost`).
    pub(crate) fn half_cost(&self, o: ObjectId, e: &tcg_ir::Expr) -> Option<crate::value::Value> {
        let card = self.state.object(o)?.card;
        (matches!(e, tcg_ir::Expr::ManaCostOf(x) if **x == tcg_ir::Expr::It) && self.db.halves_of(card).is_some())
            .then_some(crate::value::Value::Object(o))
    }

    /// An activated ability instance's cost as written, with a keyword's cost parameter fixed by the
    /// instance's arguments ("Equip {2}"), before any change to it; for naming the ability.
    pub fn instance_cost(&self, source: ObjectId, card: CardId, ability: u16, nth: u16) -> Option<tcg_ir::Cost> {
        let (_, _, _, args) =
            self.ability_instances(source).into_iter().find(|x| x.0 == card && x.1 == ability && x.2 == nth)?;
        let Ability::Activated { cost, program, .. } = self.db.def(card).abilities.get(ability as usize)?.unhidden()
        else {
            return None;
        };
        let controller = self.chars(source).map_or(self.state.object(source)?.owner, |c| c.controller);
        let mut env = args;
        env.resize(program.binds.len().max(env.len()), crate::value::Value::None);
        let ctx = crate::interp::Ctx { this: source, you: controller, it: None };
        Some(self.fix_cost(ctx, &env, cost.clone()))
    }

    /// An object's card-defined ability instances: (card, index, nth instance of that
    /// definition, arguments).
    pub(crate) fn ability_instances(&self, id: ObjectId) -> Vec<(CardId, u16, u16, Vec<crate::value::Value>)> {
        let mut out: Vec<(CardId, u16, u16, Vec<crate::value::Value>)> = Vec::new();
        for a in self.chars(id).map(|c| c.abilities.clone()).unwrap_or_default() {
            match &a.def {
                AbilityRef::Card { card, index } => {
                    let (card, index) = (*card, *index);
                    let nth = out.iter().filter(|x| x.0 == card && x.1 == index).count() as u16;
                    out.push((card, index, nth, a.args));
                }
                // A keyword's activated abilities (702.29a cycling), under its generated
                // definition; each instance of the keyword is its own ability (with its own
                // arguments: two cycling costs are two abilities).
                AbilityRef::Keyword(k) => {
                    let Some(h) = self.db.keyword_holder(k) else { continue };
                    for (j, ab) in self.db.def(h).abilities.iter().enumerate() {
                        if matches!(ab.unhidden(), Ability::Activated { .. }) {
                            let index = j as u16;
                            let nth = out.iter().filter(|x| x.0 == h && x.1 == index).count() as u16;
                            out.push((h, index, nth, a.args.clone()));
                        }
                    }
                }
            }
        }
        out
    }

    pub(crate) fn card_abilities(&self, id: ObjectId) -> Vec<(CardId, u16)> {
        self.chars(id)
            .map(|c| {
                c.abilities
                    .iter()
                    .filter_map(|a| match &a.def {
                        AbilityRef::Card { card, index } => Some((*card, *index)),
                        AbilityRef::Keyword(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// 122.1a: a counter kind `+X/+Y` or `-X/-Y` (each sign its own: `+1/+0`, `-0/-1`, `+1/-1`), as
/// what it adds to power and toughness; any other kind, `None`.
pub(crate) fn pt_counter(kind: &str) -> Option<(i32, i32)> {
    let (p, t) = kind.split_once('/')?;
    let num = |s: &str| -> Option<i32> {
        let (sign, digits) = match s.as_bytes().first()? {
            b'+' => (1, &s[1..]),
            b'-' => (-1, &s[1..]),
            _ => return None,
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(sign * digits.parse::<i32>().ok()?)
    };
    Some((num(p)?, num(t)?))
}

/// 702.193a: the designation of a power-up ability (by its index) that was activated.
pub(crate) fn power_up_name(ability: u16) -> alloc::string::String {
    alloc::format!("powered-up {ability}")
}

/// 702.177a: the designation of an exhaust ability (by its index) that was activated.
pub(crate) fn exhaust_name(ability: u16) -> alloc::string::String {
    alloc::format!("exhausted {ability}")
}

/// Zones named in an expression, to decide what to project (v0.5 §5.4.6).
#[allow(dead_code)]
pub(crate) fn zones_in(_e: &tcg_ir::Expr) -> Vec<ZoneName> {
    Vec::new()
}
