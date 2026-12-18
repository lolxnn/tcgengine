//! Base game state (arch: engine.state-and-events) and its only writer, [`State::apply`] (P6). Fields are private
//! to this module; everything else reads through accessors.
//!
//! The undo journal (arch: engine.state.scopes) keeps, per open scope, a copy of the rules state; rolling back
//! restores it exactly. This is the coarse form. 734 doesn't un-reveal
//! (arch: engine.state.scopes): cards that entered a public zone inside a scope stay known to everyone after a
//! rollback, tracked by physical card (`instance`).

use alloc::string::String;
use alloc::vec::Vec;

use tcg_base::{Arena, Canon, Pcg64, Sink};

use crate::db::{CardDb, CardId};
use crate::events::{Cause, DamageTarget, Event, EventEnv, LogEntry, LossReason, Position, Visibility};
use crate::ids::{BatchId, EventId, ObjectId, PlayerId, PlayerSet};
use crate::interp::Ctx;
use crate::protocol::{Outcome, TargetChoice};
use crate::setup::{Limit, Limits};
use crate::value::Value;

mod access;
mod apply;
mod check;
mod encode;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
    /// Not a zone of the rules: a token just created (111.1), before the move that puts it onto
    /// the battlefield, so that it enters the battlefield the one way everything does (enters
    /// replacements, 614.1c, 614.12; loyalty, 306.5b; enters triggers). Empty at every decision
    /// except during that move's replacement step.
    Staging,
}

/// An explicit tag per zone (arch: engine.state.encoding), never the discriminant.
impl Canon for Zone {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(match self {
            Zone::Library => 0,
            Zone::Hand => 1,
            Zone::Battlefield => 2,
            Zone::Graveyard => 3,
            Zone::Stack => 4,
            Zone::Exile => 5,
            Zone::Command => 6,
            Zone::Staging => 7,
        });
    }
}

/// An explicit tag per step, from 1 (0 is "no step" in the state's encoding).
impl Canon for Step {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(match self {
            Step::Untap => 1,
            Step::Upkeep => 2,
            Step::Draw => 3,
            Step::PrecombatMain => 4,
            Step::BeginningOfCombat => 5,
            Step::DeclareAttackers => 6,
            Step::DeclareBlockers => 7,
            Step::CombatDamage => 8,
            Step::EndOfCombat => 9,
            Step::PostcombatMain => 10,
            Step::End => 11,
            Step::Cleanup => 12,
        });
    }
}

impl Zone {
    /// 400.2
    pub fn is_public(self) -> bool {
        !matches!(self, Zone::Library | Zone::Hand)
    }
}

/// 732.1: the game's day/night designation, once it has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DayNight {
    Day,
    Night,
}

/// Steps of a turn (500.1), in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndOfCombat,
    PostcombatMain,
    End,
    Cleanup,
}

impl Step {
    pub const TURN: [Step; 12] = [
        Step::Untap,
        Step::Upkeep,
        Step::Draw,
        Step::PrecombatMain,
        Step::BeginningOfCombat,
        Step::DeclareAttackers,
        Step::DeclareBlockers,
        Step::CombatDamage,
        Step::EndOfCombat,
        Step::PostcombatMain,
        Step::End,
        Step::Cleanup,
    ];

    /// 506.1
    pub const COMBAT: [Step; 5] =
        [Step::BeginningOfCombat, Step::DeclareAttackers, Step::DeclareBlockers, Step::CombatDamage, Step::EndOfCombat];

    /// 500.1: the first step of a phase (a main phase has none: it stands for itself).
    pub(crate) fn starts_phase(self) -> bool {
        matches!(self, Step::Untap | Step::PrecombatMain | Step::BeginningOfCombat | Step::PostcombatMain | Step::End)
    }

    pub fn is_main(self) -> bool {
        matches!(self, Step::PrecombatMain | Step::PostcombatMain)
    }

    /// Its name, as clients write it (`Upkeep`, `End`, …).
    pub fn name(self) -> &'static str {
        match self {
            Step::Untap => "Untap",
            Step::Upkeep => "Upkeep",
            Step::Draw => "Draw",
            Step::PrecombatMain => "PrecombatMain",
            Step::BeginningOfCombat => "BeginningOfCombat",
            Step::DeclareAttackers => "DeclareAttackers",
            Step::DeclareBlockers => "DeclareBlockers",
            Step::CombatDamage => "CombatDamage",
            Step::EndOfCombat => "EndOfCombat",
            Step::PostcombatMain => "PostcombatMain",
            Step::End => "End",
            Step::Cleanup => "Cleanup",
        }
    }
}

/// Physical-card identity of abilities on the stack (they aren't cards).
pub(crate) const NO_INSTANCE: u32 = u32::MAX;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Object {
    pub card: CardId,
    /// The physical card; constant across zone changes (`NO_INSTANCE` for abilities).
    pub instance: u32,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub zone: Zone,
    pub tapped: bool,
    pub damage: u32,
    /// 613.7d
    pub timestamp: u64,
    /// Turn number at which the current controller gained control (302.6); 0 = before the game.
    pub control_turn: u32,
    /// 303.4, 301.5: the object this Aura or Equipment is attached to.
    pub attached: Option<ObjectId>,
    /// 122.1: counters by kind, sorted by kind.
    pub counters: Vec<(String, u32)>,
    /// 111.1
    pub token: bool,
    /// 114.1: an emblem, a marker in the command zone (not a card).
    pub emblem: bool,
    /// 702.2b: dealt damage by a deathtouch source since damage was last removed.
    pub deathtouched: bool,
    /// Players who know which card this is (P8).
    pub known_to: PlayerSet,
    /// 406.3, 708: face down (no characteristics; only `known_to` may look at it).
    pub face_down: bool,
    /// What made it face down, while it is (708.2: the characteristics it lists).
    pub down_as: FaceDown,
    /// 712.6d, 701.27h: a double-faced permanent with its back face up.
    pub transformed: bool,
    /// 701.27g: the timestamp it last transformed at (0: never).
    pub transformed_at: u64,
    /// 719.3b, 719.4: cast as a prototyped spell: it has the prototype's mana cost, power and
    /// toughness on the stack and on the battlefield (never anywhere else).
    pub prototyped: bool,
    /// 702.103b: a bestowed Aura spell or permanent.
    pub bestowed: bool,
    /// 111.3, 707.2: a token's power and toughness set by the effect that created it ("an X/X
    /// token"): part of its copiable values, instead of its definition's.
    pub base_pt: Option<(i32, i32)>,
    /// 303.4: the player this Aura is attached to ("Enchant player").
    pub attached_player: Option<PlayerId>,
}

/// What a spell or ability on the stack carries besides its card (arch: language.ir.bindings, S14).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct StackData {
    /// For an activated ability: (source object, ability index). `None` for a spell.
    pub ability: Option<(ObjectId, u16)>,
    pub targets: Vec<Option<TargetChoice>>,
    /// Header bindings (targets, cost results), by binding slot.
    pub env: Vec<Value>,
    /// S4: a "for as long as" condition of its effect failed while it was on the stack.
    pub watch_failed: bool,
    /// 107.3, 601.2b: the value chosen for X.
    pub x: u32,
    /// A delayed trigger's program (603.7).
    pub program: Option<alloc::sync::Arc<tcg_ir::Program>>,
    /// 702.34a: cast with flashback (exiled instead of going anywhere else).
    pub flashback: bool,
    /// 716.3b: cast as an Adventure: it has only the Adventure's characteristics (716.3c: and
    /// so does a copy).
    pub adventure: bool,
    /// 709.3b: the half of a split card being cast (1: left, 2: right; 0: not a split spell).
    pub half: u8,
    /// 903.8: the commander tax it was cast with (generic mana added to its total cost).
    pub tax: u32,
    /// 118.9: the named alternative cost it was cast with (`:as evoke`).
    pub via: Option<alloc::string::String>,
    /// 118.9, 601.2h: what the parts of its alternative cost were paid with, as they were then (`Bind::ALT`).
    pub paid_with: Vec<ObjectId>,
    /// 601.3: the named permission it was cast under, one that sets no cost. A copy has none: it isn't cast
    /// (707.10), and a permission is no cost it copies.
    pub under: Option<alloc::string::String>,
    /// 601.2h: the mana spent to cast it, by color (W U B R G C).
    pub spent: [u8; 6],
    /// 106.3, 601.2h: each unit spent to cast it that had a source: its color and what produced
    /// it, as it was then ("if mana from a Treasure was spent", snow mana, 107.4h).
    pub spent_from: Vec<(u8, ManaSource)>,
    /// 601.2b: the optional additional costs paid to cast it, by name (buyback).
    pub optional: Vec<alloc::string::String>,
    /// 701.27g: for a delayed trigger, when it was created (`DelayedTrigger::created`); 0 otherwise.
    pub created: u64,
}

/// What made a face-down object face down (708.2): the characteristics that rule lists and how it
/// may be turned face up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FaceDown {
    /// A 2/2 creature with no text (708.2a): morph, megamorph, or no listed characteristics.
    #[default]
    Plain,
    /// 702.168a disguise: also ward {2}.
    Ward,
    /// 701.40a manifested: a 2/2; may be turned face up for its mana cost if it's a creature card.
    Manifested,
    /// 701.58a cloaked: a 2/2 with ward {2}; turned face up as a manifested permanent is.
    Cloaked,
    /// 708.2: put onto the battlefield face down by an effect; the definition has the characteristics
    /// the effect lists, if it lists any (else a 2/2 creature, 708.2a).
    Put(Option<CardId>),
}

impl FaceDown {
    /// 702.168a, 701.58a: it has ward {2}.
    pub fn ward(self) -> bool {
        matches!(self, FaceDown::Ward | FaceDown::Cloaked)
    }
    /// 701.40b, 701.58b: it may be turned face up for its mana cost (a creature card).
    pub fn by_mana_cost(self) -> bool {
        matches!(self, FaceDown::Manifested | FaceDown::Cloaked)
    }
    /// 708.3, 701.40a, 701.58a: turned face down to be put onto the battlefield: it has its face-down
    /// characteristics already in the zone it leaves.
    pub fn entering(self) -> bool {
        self.by_mana_cost() || matches!(self, FaceDown::Put(_))
    }
    /// A number per kind, for the state's encoding.
    pub(crate) fn code(self) -> u8 {
        match self {
            FaceDown::Plain => 0,
            FaceDown::Ward => 1,
            FaceDown::Manifested => 2,
            FaceDown::Cloaked => 3,
            FaceDown::Put(_) => 4,
        }
    }
}

/// A triggered ability waiting to be put on the stack (603.3), with the bindings its pattern made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct PendingTrigger {
    pub source: ObjectId,
    pub card: CardId,
    pub ability: u16,
    pub controller: PlayerId,
    pub env: Vec<Value>,
    /// A delayed trigger's program (603.7).
    pub program: Option<alloc::sync::Arc<tcg_ir::Program>>,
    /// What a delayed or keyword trigger comes from.
    pub origin: Option<crate::protocol::TriggerOrigin>,
    /// 603.7b: the bindings for the other events it could have triggered for.
    pub among: Vec<Vec<Value>>,
    /// 701.27g: a delayed trigger's creation (`DelayedTrigger::created`); 0 for another trigger.
    pub created: u64,
}

impl PendingTrigger {
    /// The object the triggering event was about, by these bindings: the first one that differs
    /// from another event's (the bindings before a pattern's are the same for every event).
    pub fn event_object(&self, env: &[Value]) -> Option<ObjectId> {
        let envs = || core::iter::once(&self.env).chain(&self.among);
        env.iter().enumerate().find_map(|(i, v)| match v {
            Value::Object(o) if envs().any(|e| e.get(i) != Some(v)) => Some(*o),
            _ => None,
        })
    }
}

/// 603.7: a delayed triggered ability waiting for its event.
#[derive(Clone, PartialEq, Eq, Debug, tcg_derive::Canon)]
pub(crate) struct DelayedTrigger {
    pub id: u32,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub pattern: tcg_ir::EventPattern,
    pub once: bool,
    pub this_turn: bool,
    /// Only during this turn number (`:next-turn`), ending with it.
    pub only_turn: Option<u32>,
    pub program: alloc::sync::Arc<tcg_ir::Program>,
    pub env: Vec<Value>,
    /// The ability that created it.
    pub from: Option<u16>,
    /// 701.27g: when it was created, as the next timestamp then (none taken, so later timestamps
    /// don't move): it transforms its permanent only if that hasn't transformed since.
    pub created: u64,
}

/// A recorded continuous effect (611.2): its rules, and the sets they affect, fixed when it began
/// (611.2c).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct RecordedEffect {
    pub id: u32,
    /// 613.7b
    pub timestamp: u64,
    pub ctx: Ctx,
    pub duration: tcg_ir::Duration,
    pub rules: Vec<tcg_ir::Rule>,
    pub sets: Vec<Vec<ObjectId>>,
    pub players: Vec<Vec<PlayerId>>,
    /// The program's bindings when the effect began (611.2d: values fixed then).
    pub env: Vec<crate::value::Value>,
    /// A delayed-start duration has begun.
    pub started: bool,
    /// 615.7: damage a prevention shield has already prevented.
    pub used: u32,
    /// 611.2d: X as it was when the effect began.
    pub x: u32,
    /// 611.2c: the arguments of its grants, per (rule, modification, object), fixed when it
    /// began.
    pub grant_args: Vec<(u32, u32, ObjectId, Vec<crate::value::Value>)>,
    /// 614.12a: created as this object entered: its sets follow it onto the battlefield.
    pub follows: Option<ObjectId>,
    /// 707.2b, 707.2c: a copy effect's copiable values, fixed when it began (later changes to
    /// the original don't follow).
    pub copied: Option<alloc::boxed::Box<crate::chars::Chars>>,
    /// The card of its source when it began: what an inline grant of the source's own
    /// abilities reads after the source has left its zone (608.2h; last known information is
    /// kept only for the turn). Not encoded: it follows from the source (`ctx.this`).
    pub source_card: Option<crate::CardId>,
}

/// 707.2, 707.8a: what a token that copies an object is created from: the definition, the face
/// that's up, a token's own power and toughness (111.3), and either the exceptions it was itself
/// copied with or, for an object that is a copy or face down, its copiable values.
#[derive(Clone, PartialEq, Eq, Debug, Default, tcg_derive::Canon)]
pub(crate) struct CopySource {
    pub card: CardId,
    pub transformed: bool,
    pub pt: Option<(i32, i32)>,
    pub except: Vec<crate::events::CopyExcept>,
    pub values: Option<alloc::boxed::Box<crate::chars::Chars>>,
}

/// 106.6: what restricted mana may be spent on: spells matching `only`, or abilities whose
/// source matches it, evaluated for the mana ability's source and controller.
#[derive(Clone, PartialEq, Eq, Debug, tcg_derive::Canon)]
pub struct Restriction {
    pub only: tcg_ir::Pred,
    pub this: ObjectId,
    pub you: PlayerId,
    /// 106.6: what a spell matching it that this mana is spent on gets ("that spell can't be
    /// countered").
    pub rider: Option<(tcg_ir::Pred, Vec<tcg_ir::Mod>)>,
    /// 603.7a: the ability that triggers as this mana is spent on a spell matching it ("when that mana is
    /// spent to cast …"), with the bindings of the program that added it.
    pub when_spent: Option<(alloc::boxed::Box<tcg_ir::WhenSpent>, Vec<Value>)>,
}

/// 106.3: what produced a unit of mana (a spell, or an ability's source), as it was then: what
/// "spend only mana produced by …", snow mana (107.4h) and "mana from a Treasure" look at.
#[derive(Clone, PartialEq, Eq, Debug, tcg_derive::Canon)]
pub struct ManaSource {
    pub object: ObjectId,
    /// 109.2: a permanent on the battlefield then (a creature, not a creature card in a hand).
    pub permanent: bool,
    pub types: Vec<tcg_ir::CardType>,
    pub supertypes: Vec<tcg_ir::Supertype>,
    pub subtypes: Vec<alloc::string::String>,
}

/// 106.4: one unit of mana in a pool: its color (W U B R G C = 0..5), what produced it (106.3),
/// and its spending restriction (106.6).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ManaUnit {
    pub color: u8,
    pub source: Option<ManaSource>,
    pub only: Option<Restriction>,
    /// Until when it isn't lost as steps and phases end.
    pub until: Option<tcg_ir::ManaLasts>,
}

/// Last known information (608.2h) of an object that left the battlefield or the stack.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Lki {
    pub card: CardId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub mana_value: u32,
    /// What was attached to it (Auras, Equipment) when it left (Kemba, Kha Regent).
    pub attachments: Vec<ObjectId>,
    /// What it was attached to when it left (it became unattached from it).
    pub attached_to: Option<ObjectId>,
    /// The player it was attached to.
    pub attached_player: Option<PlayerId>,
    /// 608.2h: its characteristics as it last existed, for turn history ("a creature died this
    /// turn" counts a token that has since ceased to exist; "you controlled" reads its controller
    /// then, not its owner).
    pub chars: alloc::sync::Arc<crate::chars::Chars>,
    /// 608.2h: its counters as it last existed ("draw a card for each +1/+1 counter on it";
    /// census c3: Toothy, Slurrk, Nikara).
    pub counters: Vec<(alloc::string::String, u32)>,
    /// 608.2h: its named designations (701.37c: the X of "monstrosity X").
    pub designations: Vec<(alloc::string::String, i64)>,
    /// 608.2h: whether it was a token, and tapped, as it last existed ("whenever a nontoken
    /// creature dies"; found by firing coverage: these read the live object, gone by then).
    pub token: bool,
    pub tapped: bool,
    /// 708.2: face down as it last existed ("whenever a face-down creature you control dies").
    pub face_down: bool,
    /// 701.27h: transformed (back face up) as it last existed.
    pub transformed: bool,
    /// The zone it left (109.2: whether it was a permanent, "an ability of an artifact" whose source
    /// was sacrificed to activate it).
    pub zone: Zone,
    /// 113.7a, 707.10: a spell as it last existed on the stack (its object and the decisions made
    /// casting it), so it can still be copied after it left (storm's copies of a countered spell).
    pub spell: Option<alloc::boxed::Box<(Object, StackData)>>,
    /// 608.2h, 707.2: what a copy of it is made from, when its definition alone doesn't say.
    pub copy: Option<alloc::boxed::Box<CopySource>>,
    /// 608.2h: the value it remembered ("the chosen type" of a permanent that left with its
    /// trigger on the stack or its restricted mana unspent).
    pub memory: Option<Value>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Player {
    pub life: i64,
    /// Top of library is the last element.
    pub library: Vec<ObjectId>,
    pub hand: Vec<ObjectId>,
    /// Top is the last element.
    pub graveyard: Vec<ObjectId>,
    pub lost: Option<LossReason>,
    /// 704.5b
    pub drew_from_empty: bool,
    pub lands_played: u32,
    /// 302.6: the number of the turn this player's most recent turn is (0: they have had none).
    pub turn_began: u32,
    pub mulligans: u32,
    /// 106.4: the mana pool, unit by unit, in the order it was added.
    pub mana: Vec<ManaUnit>,
    /// 122.1: counters on the player (poison, 122.1f), by kind, sorted.
    pub counters: Vec<(alloc::string::String, u32)>,
    /// 800.4a: the player left the game and the procedure of 800.4a was carried out.
    pub left: bool,
}

impl Player {
    /// 106.4: unrestricted mana by color, W U B R G C.
    pub fn pool(&self) -> [u32; 6] {
        let mut n = [0u32; 6];
        for u in self.mana.iter().filter(|u| u.only.is_none()) {
            n[u.color as usize] += 1;
        }
        n
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Combat {
    pub attackers: Vec<(ObjectId, PlayerId)>,
    /// (blocker, attacker)
    pub blocks: Vec<(ObjectId, ObjectId)>,
    /// 509.1h: attackers that became blocked stay blocked.
    pub blocked: Vec<ObjectId>,
    /// 510.4: the creatures that had first or double strike as the first-strike step began.
    pub first_strike: Option<Vec<ObjectId>>,
    pub second_step: bool,
    /// 508.1b: (attacker, planeswalker it attacks).
    pub at_planeswalker: Vec<(ObjectId, ObjectId)>,
    /// 506.4c: attacked planeswalkers removed from combat.
    pub lost_targets: Vec<ObjectId>,
    /// 802.2a: (creature removed from combat, the defending player it was attacking).
    pub removed: Vec<(ObjectId, PlayerId)>,
}

/// The rules state: everything that is hashed, snapshotted and rolled back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Core {
    objects: Arena<Object>,
    players: Vec<Player>,
    /// In the order permanents entered.
    battlefield: Vec<ObjectId>,
    exile: Vec<ObjectId>,
    /// 114: emblems.
    command: Vec<ObjectId>,
    /// Bottom first.
    stack: Vec<ObjectId>,
    stack_data: Vec<(ObjectId, StackData)>,
    /// 725.1c: skipping to the cleanup step.
    ending: bool,
    /// 603.7: delayed triggered abilities.
    delayed: Vec<DelayedTrigger>,
    next_delayed: u32,
    /// 500.11: players who skip their next combat phase.
    skip_combat: Vec<PlayerId>,
    /// 500.8: phases to add after the current one, each group as it was created.
    added_phases: Vec<Vec<(tcg_ir::PhaseName, u32)>>,
    /// How many phases effects have added; which of them is the current phase (0: none of them).
    phases_added: u32,
    added_phase: u32,
    /// 724.1: (player, controller, the turn it applies to once it began).
    player_control: Vec<(PlayerId, PlayerId, Option<u32>)>,
    /// 702.26: phased-out permanents (zone battlefield, not in `battlefield`).
    phased: Vec<ObjectId>,
    /// 702.26g: (what phased out indirectly, what it was attached to): it phases in with it.
    phased_with: Vec<(ObjectId, ObjectId)>,
    /// 610.3: (source, exiled object): the object returns when the source leaves the battlefield.
    links: Vec<(ObjectId, ObjectId, bool)>,
    /// 702.99b-c: (card in exile, creature it is encoded on). A relation of its own, not a link (607):
    /// a creature's `(linked)` never returns a card encoded on it. It ends as either object leaves its
    /// zone.
    encoded: Vec<(ObjectId, ObjectId)>,
    /// Kept for the current turn, and longer for what a lasting effect or delayed trigger refers to.
    lki: Vec<(ObjectId, Lki)>,
    /// 608.2h, turn history: each permanent that entered this turn, as it was once that event's
    /// batch was applied ("two nonland permanents entered this turn" judges them as they
    /// entered: a creature Ashaya made a land is a land). Kept for the current turn.
    entered_as: Vec<(ObjectId, alloc::sync::Arc<crate::chars::Chars>)>,
    /// 608.2i: the objects of this turn's and the last turn's events as they were then, by event;
    /// only of the kinds a card in the game looks back at (`CardDb::looks_back`).
    history: Vec<(u64, Vec<Witness>)>,
    /// The events that began the last turn and this one.
    turn_marks: (u64, u64),
    effects: Vec<RecordedEffect>,
    next_effect: u32,
    /// 800.4a: physical cards that left the game with their owner (card conservation counts them).
    left_game: u32,
    /// 702.131c: the players with the city's blessing.
    blessed: Vec<PlayerId>,
    /// 726: the monarch, once a player has become it.
    monarch: Option<PlayerId>,
    /// 732.1: day or night, once the game has become either (neither before).
    day_night: Option<DayNight>,
    /// Tokens just created, waiting for the move that puts them onto the battlefield.
    staging: Vec<ObjectId>,
    /// 712.11a: objects whose move onto the battlefield (proposed with them) is transformed.
    enter_transformed: Vec<ObjectId>,
    /// 500.7: extra turns to be taken, the most recently created last (taken first).
    extra_turns: Vec<PlayerId>,
    /// 500.7: whose regular turn came last: the turn order resumes after it once extra turns
    /// are over (`None` before the first turn: the active player).
    regular: Option<PlayerId>,
    /// 716.3d: cards exiled by resolving as an Adventure, and who may cast them from exile.
    adventures: Vec<(ObjectId, PlayerId)>,
    /// 903.3: the commanders, by physical card (`Object::instance`, constant across zones), and
    /// their owners.
    commanders: Vec<(u32, PlayerId)>,
    /// 903.8: how many times each commander has been cast from the command zone.
    commander_casts: Vec<(u32, u32)>,
    /// 903.10a: combat damage dealt by each commander to each player over the game.
    commander_damage: Vec<(u32, PlayerId, u32)>,
    /// 903.9a: commander objects in a graveyard or exile their owner chose to leave there.
    commander_stays: Vec<ObjectId>,
    /// 603.3: triggered abilities waiting to be put on the stack, in trigger order.
    triggers: Vec<PendingTrigger>,
    /// Turn history (S8, S13): cards drawn and abilities triggered this turn.
    drawn_this_turn: Vec<ObjectId>,
    /// (source, ability instance), for "only once each turn".
    triggered_this_turn: Vec<(ObjectId, u32)>,
    /// 116.2d: (player, source, static ability) effects a player ignores this turn.
    ignoring: Vec<(PlayerId, ObjectId, u32)>,
    /// 606.3: permanents whose loyalty ability was activated this turn; (source, ability)
    /// activated this turn ("only once each turn").
    loyalty_used: Vec<ObjectId>,
    activated: Vec<(ObjectId, u16)>,
    /// 601.2h: the mana spent to cast the spells these permanents were.
    spent_perm: Vec<(ObjectId, [u8; 6])>,
    /// 106.3: and the sources of that mana (StackData.spent_from).
    spent_from_perm: Vec<(ObjectId, Vec<(u8, ManaSource)>)>,
    /// 702.171b: saddled permanents (cleared as the next turn begins: until end of turn).
    saddled: Vec<ObjectId>,
    /// 702.171c: (permanent, creature that saddled it) this turn.
    saddlers: Vec<(ObjectId, ObjectId)>,
    /// 702.170a: plotted cards, with the turn each became plotted.
    plotted: Vec<(ObjectId, u32)>,
    /// 702.185b: warped cards, with the turn each was exiled.
    warped: Vec<(ObjectId, u32)>,
    /// Named designations of objects, each with its value (701.37, 701.54); sorted by object.
    designations: Vec<(ObjectId, alloc::string::String, i64)>,
    /// 702.143a, 702.143c: foretold cards in exile, and spells cast from them, with the turn
    /// each became foretold.
    foretold: Vec<(ObjectId, u32)>,
    /// 118.9: permanents that were spells cast with a named alternative cost.
    cast_via: Vec<(ObjectId, alloc::string::String)>,
    /// 118.9: (permanent, object) for what the alternative cost of the spell it was was paid with
    /// (`StackData::paid_with`).
    paid_with: Vec<(ObjectId, ObjectId)>,
    /// 702.167c: (card about to be returned by a craft ability, its materials in exile), until its move.
    crafting: Vec<(ObjectId, Vec<ObjectId>)>,
    /// 702.167c: (permanent, card in exile) for the exiled cards used to craft the permanent.
    crafted_with: Vec<(ObjectId, ObjectId)>,
    /// 709.5c: Rooms' unlocked designations (bit 0 left half, bit 1 right half).
    unlocked: Vec<(ObjectId, u8)>,
    /// 702.95: paired creatures (soulbond) and the player who controlled both when paired.
    pairs: Vec<(ObjectId, ObjectId, PlayerId)>,
    /// 723.3a: permanents with the prepared designation.
    prepared: Vec<ObjectId>,
    /// 723.3c: (copy in exile, the prepared permanent it was created for).
    prepare_copies: Vec<(ObjectId, ObjectId)>,
    /// Turn history: (source, object) for damage dealt to objects this turn.
    damage_history: Vec<(ObjectId, ObjectId)>,
    /// Turn history: players dealt damage this turn (bloodthirst).
    damaged_players: Vec<PlayerId>,
    /// 400.7: (old, new) for zone changes this turn.
    successors: Vec<(ObjectId, ObjectId)>,
    /// 614.12a: what objects remember (as-enters choices).
    memory: Vec<(ObjectId, Value)>,
    /// 700.2: (source, ability, turn, modes) chosen for "choose one that hasn't been chosen".
    modes_chosen: Vec<(ObjectId, u16, u32, u32)>,
    /// 601.3: (source, rule hash, turn) of the once-each-turn permissions used (this turn's only).
    permissions_used: Vec<(ObjectId, u64, u32)>,
    turn_number: u32,
    active: PlayerId,
    step: Option<Step>,
    starting: Option<PlayerId>,
    combat: Option<Combat>,
    batches_this_turn: u32,
    rng: Pcg64,
    next_timestamp: u64,
    next_event: u64,
    next_batch: u64,
    next_instance: u32,
    outcome: Option<Outcome>,
}

#[derive(Clone, PartialEq, Eq, Debug, tcg_derive::Canon)]
pub(crate) struct Witness {
    pub id: ObjectId,
    pub chars: alloc::sync::Arc<crate::chars::Chars>,
    pub owner: PlayerId,
    pub token: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct State {
    core: Core,
    log: Vec<LogEntry>,
    /// Each with the length of the log as it opened.
    scopes: Vec<(Core, usize)>,
    /// Physical cards that entered a public zone inside the open scopes (734 doesn't un-reveal).
    revealed: Vec<u32>,
    limits: Limits,
    /// Runtime invariants (step 6, `crate::invariants`): checked mode's switch and findings. Not
    /// part of the rules state (not encoded, hashed or rolled back).
    checks: check::Checks,
}
