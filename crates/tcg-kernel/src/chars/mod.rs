//! Characteristics and the projection (P5; arch: engine.chars.projection, engine.chars.layers).
//!
//! Every object's characteristics come from [`Game::chars`], which reads the projection: the
//! copiable values (613.1) with every continuous effect applied by the layer loop of arch: engine.chars.layers:
//! - at each layer, the candidate effects are the latched ones (613.6), the static abilities
//!   instantiated from the *partial* projection's abilities, and the recorded effects (611.2);
//! - they are re-instantiated after every application, so an effect whose ability was removed
//!   (305.7 in layer 4, 613.8a) never applies;
//! - order: dependencies first (613.8a–c, decided by trial application), then timestamps (613.7);
//! - an effect that starts applying is latched with its affected set for later layers (613.6).
//!
//! Legality, cost and `Forbid` rules are instantiated from the final abilities (arch: engine.chars.layers).
//! The projection is recomputed at most once per batch of events (epoch, arch: engine.chars.projection: coarse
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

mod abilities;
mod base;
mod copy;
mod layers;
mod project;
mod rules;

// What the rest of the kernel reads from the files of this module (the methods on `Game` need no import).
pub(crate) use {
    abilities::{exhaust_name, power_up_name},
    copy::copiable_exception,
};
// Shared among the files of this module.
use {base::*, layers::*};

/// Where an ability of an object comes from: a card's printed ability (by index, so copies
/// point at the copied card), or a keyword's identity (its behavior is the prelude's).
#[derive(Clone, PartialEq, Eq, Hash, Debug, tcg_derive::Canon)]
pub enum AbilityRef {
    Card { card: CardId, index: u16 },
    Keyword(String),
}

/// One ability an object has (arch: variants.grants): a definition, the values
/// of its parameters (captured referents included), and where it came from. Its identity
/// is (object, definition, provenance), never the arguments.
#[derive(Clone, PartialEq, Eq, Debug, tcg_derive::Canon)]
pub struct AbilityInst {
    pub def: AbilityRef,
    pub args: Vec<crate::value::Value>,
    pub provenance: Provenance,
}

/// Where an ability instance came from (metadata: layer order, durations, identity).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, tcg_derive::Canon)]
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
    /// printed-keyword case hashes bytes, without formatting (the bench: formatting cost 5%); a
    /// provenance hashes its stable encoding (`Canon`), never its `Debug` text.
    pub(crate) fn ident(&self, index: u32) -> u32 {
        let fnv =
            |h: u64, bytes: &[u8]| bytes.iter().fold(h, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let h = match (self.provenance, &self.def) {
            (Provenance::Printed, AbilityRef::Keyword(k)) => {
                fnv(fnv(0xcbf2_9ce4_8422_2325, k.as_bytes()), &index.to_le_bytes())
            }
            (Provenance::Printed, _) => return index,
            (p, _) => {
                struct Fnv(u64);
                impl tcg_base::Sink for Fnv {
                    fn bytes(&mut self, b: &[u8]) {
                        self.0 = b.iter().fold(self.0, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
                    }
                }
                let mut f = Fnv(0xcbf2_9ce4_8422_2325);
                tcg_base::Canon::canon(&p, &mut f);
                fnv(f.0, &index.to_le_bytes())
            }
        };
        (h as u32) | 0x8000_0000
    }
}

#[derive(Clone, PartialEq, Eq, Debug, tcg_derive::Canon)]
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
    /// `Forbid` and replacement rules (arch: engine.events.replace), in canonical key order.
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

/// Stable identity of a rule object (arch: engine.chars.rules): (0 static | 1 recorded effect, source object or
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

/// What an instantiation pass is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pass {
    /// Whether any static ability functions at all (no sets evaluated).
    Exists,
    /// Rules with a modification in this layer.
    Layer(Layer),
    /// Rules read after the layers: legality, costs, `Forbid` (arch: engine.chars.layers).
    Final,
}

/// One continuous effect: from a static ability (re-instantiated) or a recorded effect.
#[derive(Clone, Debug)]
struct Inst {
    /// Stable identity (arch: engine.chars.rules): source, ability, rule.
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

    /// 608.2h: an object's characteristics, or for one that left its zone, as it last existed.
    pub(crate) fn chars_or_lki(&self, id: ObjectId) -> Option<Arc<Chars>> {
        self.chars(id).or_else(|| self.state.lki(id).map(|l| l.chars.clone()))
    }
}

/// Zones named in an expression, to decide what to project (arch: engine.chars.projection).
#[allow(dead_code)]
pub(crate) fn zones_in(_e: &tcg_ir::Expr) -> Vec<ZoneName> {
    Vec::new()
}
