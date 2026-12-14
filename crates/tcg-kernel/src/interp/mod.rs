//! The program interpreter (arch: engine.interpreter): IR v2 run directly, with an explicit continuation
//! (a work stack of blocks, loops and `together` buffers) and an environment of bindings. A
//! `Program` frame suspends only by asking a decision or by proposing a batch (arch: engine.turn.frames).

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use tcg_ir::{Ability, Cmp, Count, Expr, ManaSpec, MoveCause, Place, Pred, Program, Stmt, Verb, ZoneName};

use crate::chars::Chars;
use crate::db::CardId;
use crate::events::{Cause, DamageTarget, Event, Position};
use crate::events::{Inherit, ProposeFrame};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::protocol::{DecisionKind, Reason, Response};
use crate::state::{NO_INSTANCE, Zone};
use crate::value::Value;

mod exec;
mod expressions;
mod predicates;
mod verbs;

/// Which program: ability `ability` of `card` (a spell's program is its `Spell` ability).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ProgKey {
    pub card: CardId,
    pub ability: u16,
}

/// Who and what a program is about (arch: engine.interp.context).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ctx {
    /// `this`: the spell, or the source of an ability.
    pub this: ObjectId,
    pub you: PlayerId,
    /// Inside a rule's `affect`: the object being affected (arch: engine.interp.context, `it`).
    pub it: Option<ObjectId>,
}

/// A position in the program: (statement index, child block) pairs from the body down.
type Path = Vec<(u16, u8)>;

#[derive(Clone, Debug)]
enum Work {
    Block {
        path: Path,
        next: u16,
    },
    /// A `for-each` in progress: the statement's path, its items, and the next index.
    ForEach {
        at: Path,
        items: Vec<Value>,
        next: u16,
        acc: Option<u16>,
    },
    /// Programs run one after another as child frames (702.85b: the actions taken as a player
    /// cascades), the next first.
    Run {
        frames: Vec<ProgFrame>,
    },
    /// End of a `together`: propose the collected events as one batch.
    EndTogether {
        capture: Option<u16>,
        /// 121.2: the draws of the batch, proposed after the rest: where the log was before it
        /// (what `capture` binds starts there), and what the rest acts on.
        from: Option<(usize, Acted)>,
    },
}

/// What a suspended program waits for.
#[derive(Clone, Debug)]
enum Wait {
    /// The result of a child frame: bind it when the program resumes.
    Child {
        bind: u16,
        kind: Capture,
        log_from: usize,
        of: Acted,
    },
    Choose {
        bind: u16,
        from: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
        remaining: u32,
        can_stop: bool,
        by: PlayerId,
        one: bool,
        /// 401.4: an ordered choice, and the library end its objects go to.
        order: Option<Option<bool>>,
        /// "With total mana value (power) N or less": what adds up, and N.
        total: Option<(tcg_ir::TotalOf, i64)>,
        /// What is then done with them (the question's words).
        purpose: Option<tcg_ir::Purpose>,
        /// 601.2c: relations every two of the chosen objects have.
        among: Vec<tcg_ir::Among>,
    },
    May {
        at: Path,
        capture: Option<u16>,
    },
    PayAsk {
        at: Path,
        capture: Option<u16>,
    },
    /// One color for all `amount` mana ("add three mana of any one color"), with the ability's
    /// spending restriction (106.6).
    Color {
        who: PlayerId,
        colors: Vec<u8>,
        amount: u32,
        only: Option<crate::state::Restriction>,
        until: Option<tcg_ir::ManaLasts>,
    },
    /// `choose-player`
    Player {
        bind: u16,
    },
    /// 508.4: what the creatures put onto the battlefield attacking attack (the statement runs
    /// again once every one is chosen).
    Attacking,
    /// 401.4: the next card of the cards the current statement puts on top or bottom of a library
    /// (the statement runs again once each owner has arranged theirs).
    Ordering,
    /// `choose-number`
    Number {
        bind: u16,
    },
    /// 115.7: a new target for slot `slot` of `spell`.
    NewTarget {
        spell: ObjectId,
        slot: u16,
        by: PlayerId,
    },
    /// 115.7b: which one of these target slots of `spell` becomes `to`.
    Retarget {
        spell: ObjectId,
        to: ObjectId,
        slots: Vec<u16>,
    },
    /// 712.9, 305.1, 601.3e: which face of `card` is played: one of `lands` as a land, else one of
    /// `casts` as a spell, without paying its mana cost.
    PlayFace {
        card: ObjectId,
        lands: Vec<crate::cast::CastFace>,
        casts: Vec<crate::cast::CastFace>,
        capture: Option<u16>,
    },
    /// `choose-value`: a number in the domain.
    Value {
        bind: u16,
        domain: tcg_ir::ValueDomain,
        by: PlayerId,
        /// For card names: the names that may be chosen.
        cards: Vec<CardId>,
    },
}

#[derive(Clone, Copy, Debug)]
enum Capture {
    /// The moved objects, linked to this source (610.3).
    Link(ObjectId),
    /// The copy a `copy-spell` put on the stack.
    Copied,
    /// 608.2g, 400.7: the spell a cast during resolution put on the stack (none if it wasn't
    /// cast), so later effects can follow it ("if that spell would be put into a graveyard").
    Cast,
    /// The moved objects, linked to this source without automatic return (607).
    LinkedOnly(ObjectId),
    /// Whether the coin flip was won.
    Flip,
    /// The number a die roll came up (0 if there was none).
    Roll,
    /// 500.8: the first combat phase added.
    Phase,
    /// The player chosen at random.
    RandomPlayer,
    RandomObjects,
    Moved,
    /// The damage dealt.
    Damage,
    /// The life gained or lost.
    Life,
    Paid,
}

/// What the events a verb proposed act on, so that `as` binds what the verb did and not what
/// happened because of it (610.3 returns, what an "as it enters" effect moved).
#[derive(Clone, Debug, Default)]
struct Acted {
    /// The objects moved.
    objects: Vec<ObjectId>,
    /// The objects tapped or untapped (a regenerated permanent is tapped instead of moved: it
    /// wasn't destroyed, 701.19a).
    turned: Vec<ObjectId>,
    /// The permanents counters are put on.
    countered: Vec<ObjectId>,
    /// Tokens are created.
    tokens: bool,
    /// Cards are drawn.
    draws: bool,
}

impl Acted {
    fn of(events: &[Event]) -> Acted {
        let mut a = Acted::default();
        a.add(events);
        a
    }

    fn add(&mut self, events: &[Event]) {
        for e in events {
            match e {
                Event::Move { object, .. } => self.objects.push(*object),
                Event::Tap { object } | Event::Untap { object } => self.turned.push(*object),
                Event::PutCounters { object, .. } => self.countered.push(*object),
                Event::CreateTokens { .. } => self.tokens = true,
                Event::Draw { .. } => self.draws = true,
                _ => {}
            }
        }
    }
}

/// Which program a frame runs: an ability of a card, or a rule's (a replacement's `instead`).
#[derive(Clone, Debug)]
pub(crate) enum Prog {
    Ability(ProgKey),
    Rule(alloc::sync::Arc<Program>),
}

#[derive(Clone, Debug)]
pub(crate) struct ProgFrame {
    pub prog: Prog,
    pub ctx: Ctx,
    pub env: Vec<Value>,
    work: Vec<Work>,
    /// The events of the `together` blocks being run, each with its cause (a discard, a sacrifice
    /// or a destruction made in one is still that).
    together: Vec<Vec<(Cause, Event)>>,
    wait: Option<Wait>,
    /// A replacement program: what its events inherit (614.5).
    inherit: Option<Inherit>,
    /// The lineage of the events the program waits for, when they're in a batch with others.
    joined: Option<crate::ids::EventId>,
    /// The resolving spell or ability (S4 watches).
    pub stack: Option<ObjectId>,
    /// 611.2b: a one-way condition of the resolving spell or ability failed while it was on the
    /// stack and held again before it began to resolve: that duration didn't begin again during
    /// the resolution, so the effect does nothing.
    pub while_regained: bool,
    /// A mana ability's program: the cause its mana has (106.12, 605.1b).
    pub mana_cause: Option<Cause>,
    /// 614.12a: an "as it enters" program: the entering object, which the effects it creates
    /// follow onto the battlefield.
    pub entering: Option<ObjectId>,
    /// 508.4: what each creature the current statement puts onto the battlefield attacking
    /// attacks, as its controller chose.
    attacked: Vec<crate::protocol::TargetChoice>,
    /// 401.4: the cards the current statement puts on top or bottom of a library, in the order their
    /// owners chose so far.
    ordered: Vec<ObjectId>,
}

impl ProgFrame {
    pub fn new(key: ProgKey, ctx: Ctx, env: Vec<Value>) -> ProgFrame {
        ProgFrame {
            prog: Prog::Ability(key),
            ctx,
            env,
            work: vec![Work::Block { path: Vec::new(), next: 0 }],
            together: Vec::new(),
            wait: None,
            inherit: None,
            joined: None,
            stack: None,
            while_regained: false,
            mana_cause: None,
            entering: None,
            attacked: Vec::new(),
            ordered: Vec::new(),
        }
    }

    /// A rule's program (an as-enters body), with nothing inherited.
    pub fn rule(prog: Prog, ctx: Ctx, env: Vec<Value>) -> ProgFrame {
        ProgFrame { prog, ..ProgFrame::new(ProgKey { card: CardId(0), ability: 0 }, ctx, env) }
    }

    pub fn with_inherit(prog: Prog, ctx: Ctx, env: Vec<Value>, inherit: Inherit) -> ProgFrame {
        ProgFrame { prog, inherit: Some(inherit), ..ProgFrame::new(ProgKey { card: CardId(0), ability: 0 }, ctx, env) }
    }

    /// A `Propose` frame for events this program proposes.
    fn propose(&self, cause: Cause, events: Vec<Event>) -> Frame {
        self.propose_mixed(events.into_iter().map(|e| (cause, e)).collect())
    }

    /// `propose`, for a batch whose events have causes of their own.
    fn propose_mixed(&self, mut events: Vec<(Cause, Event)>) -> Frame {
        // A replacement's move of the replaced card keeps a discard's, cycling's or sacrifice's
        // cause (Inherit::cause).
        if let Some(i) = &self.inherit
            && (i.cause.is_discard() || i.cause == Cause::Sacrifice)
            && events.iter().all(|(_, e)| matches!(e, Event::Move { .. }))
        {
            for (cause, _) in &mut events {
                *cause = i.cause;
            }
        }
        Frame::Propose(Box::new(ProposeFrame::mixed(events, self.inherit.as_ref())))
    }

    /// Whether such an event waits in a `together` block being run.
    pub fn gathered(&self, is: impl Fn(&Event) -> bool) -> bool {
        self.together.iter().flatten().any(|(_, e)| is(e))
    }

    /// 614.6: the replaced move this program runs instead of.
    pub fn replaced(&self) -> Option<crate::events::Replaced> {
        self.inherit.as_ref().and_then(|i| i.moved)
    }

    /// What the program moved is applied with the batch of the event it replaced: of that batch,
    /// its own events (its lineage) are what it binds.
    pub fn joined(&mut self) {
        self.joined = self.inherit.as_ref().map(|i| i.lineage);
    }
}

fn prog_of<'a>(g: &'a Game, p: &'a Prog) -> &'a Program {
    match p {
        Prog::Ability(k) => program_of(g, *k),
        Prog::Rule(a) => a,
    }
}

/// The program of an ability.
pub(crate) fn program_of(g: &Game, key: ProgKey) -> &Program {
    match g.db.def(key.card).abilities[key.ability as usize].unhidden() {
        Ability::Spell(p) | Ability::OpeningHand(p) => p,
        Ability::Activated { program, .. } | Ability::Triggered { program, .. } => program,
        Ability::Static { .. }
        | Ability::Keyword(..)
        | Ability::Enchant(_)
        | Ability::EnchantPlayer(_)
        | Ability::AdditionalCost(_)
        | Ability::Hidden(_) => {
            unreachable!("not a program")
        }
    }
}

fn block_at<'p>(p: &'p Program, path: &[(u16, u8)]) -> &'p [Stmt] {
    let mut block: &[Stmt] = &p.body;
    for &(i, c) in path {
        block = child(&block[i as usize], c);
    }
    block
}

fn child(s: &Stmt, c: u8) -> &[Stmt] {
    match s {
        Stmt::As { stmt, .. } => child(stmt, c),
        Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => body,
        Stmt::If { then, otherwise, .. } => {
            if c == 0 {
                then
            } else {
                otherwise
            }
        }
        _ => &[],
    }
}

fn unwrap_as(s: &Stmt) -> &Stmt {
    match s {
        Stmt::As { stmt, .. } => unwrap_as(stmt),
        other => other,
    }
}

fn cmp(op: Cmp, a: i64, b: i64) -> bool {
    match op {
        Cmp::Lt => a < b,
        Cmp::Le => a <= b,
        Cmp::Eq => a == b,
        Cmp::Ge => a >= b,
        Cmp::Gt => a > b,
    }
}

pub(crate) fn zone_of(z: ZoneName) -> Zone {
    match z {
        ZoneName::Library => Zone::Library,
        ZoneName::Hand => Zone::Hand,
        ZoneName::Battlefield => Zone::Battlefield,
        ZoneName::Graveyard => Zone::Graveyard,
        ZoneName::Stack => Zone::Stack,
        ZoneName::Exile => Zone::Exile,
        ZoneName::Command => Zone::Command,
    }
}

/// 115.4 targets: the candidates of a target set, players included for "any target".
pub(crate) fn target_candidates(g: &Game, ctx: Ctx, env: &[Value], from: &Expr) -> Vec<crate::protocol::TargetChoice> {
    use crate::protocol::TargetChoice;
    let mut out = Vec::new();
    match from {
        Expr::PlayersAmongOr { players, objects } => {
            let among = g.eval(ctx, env, players).players();
            let order = g.state.turn_order_from(g.state.active()).into_iter();
            out.extend(order.filter(|p| among.contains(p)).map(TargetChoice::Player));
            out.extend(g.eval(ctx, env, objects).objects().into_iter().map(TargetChoice::Object));
        }
        Expr::PlayersOrObjects { players, objects } => {
            if *players {
                out.extend(g.state.turn_order_from(g.state.active()).into_iter().map(TargetChoice::Player));
            }
            out.extend(g.eval(ctx, env, objects).objects().into_iter().map(TargetChoice::Object));
        }
        e => match g.eval(ctx, env, e) {
            Value::Players(ps) => out.extend(ps.into_iter().map(TargetChoice::Player)),
            v => out.extend(v.objects().into_iter().map(TargetChoice::Object)),
        },
    }
    // 115.5: a spell or ability on the stack is an illegal target for itself. For an activated
    // or triggered ability `this` is its source, which it may target ("destroy target
    // permanent" can destroy the Spine of Ish Sah that triggered).
    if g.state.object(ctx.this).is_some_and(|o| o.zone == crate::state::Zone::Stack) {
        out.retain(|t| *t != TargetChoice::Object(ctx.this));
    }
    // 702.11b hexproof (opponents' spells and abilities); 702.16b protection from the source.
    // 113.7a, 608.2h: the source as it last existed, if it has left its zone.
    let source = g.chars_or_lki(ctx.this);
    let gone = g.state.object(ctx.this).is_none();
    let matches = |mctx: Ctx, menv: &[Value], p: &Pred| match gone {
        false => g.matches(mctx, menv, ctx.this, p),
        true => g.matches_in(&|o| g.chars_or_lki(o), mctx, menv, ctx.this, p),
    };
    // "Can't be the target of spells or abilities [a player] controls" (101.2): the controller is
    // the spell's or the ability's (113.8: who activated it, or controlled its source when it
    // triggered), which may no longer control the source; the source's other characteristics are
    // read as they are, or as it last existed (113.7a).
    let targeter = |mctx: Ctx, menv: &[Value], p: &Pred| {
        let cv = |o: ObjectId| {
            let mut c = if gone { g.chars_or_lki(o) } else { g.chars(o) }?;
            if o == ctx.this {
                alloc::sync::Arc::make_mut(&mut c).controller = ctx.you;
            }
            Some(c)
        };
        g.matches_in(&cv, mctx, menv, ctx.this, p)
    };
    out.retain(|t| match t {
        TargetChoice::Object(o) => {
            g.legal_mods_env(crate::chars::Subject::Object(*o)).iter().all(|(m, mctx, menv)| match m {
                tcg_ir::Mod::Hexproof => g.chars(*o).is_none_or(|c| c.controller == ctx.you),
                // 702.11d: only of spells and sources of that quality.
                tcg_ir::Mod::HexproofFrom(p) => {
                    source.is_none() || g.chars(*o).is_none_or(|c| c.controller == ctx.you) || !targeter(*mctx, menv, p)
                }
                tcg_ir::Mod::Protection(p) => source.is_none() || !matches(*mctx, menv, p),
                tcg_ir::Mod::CantBeTargetedBy(p) => source.is_none() || !targeter(*mctx, menv, p),
                _ => true,
            })
        }
        _ => true,
    });
    // 702.16j: a player with protection from everything can't be targeted; 702.11c: a player
    // with hexproof can't be targeted by their opponents' spells and abilities.
    out.retain(|t| match t {
        TargetChoice::Player(p) => {
            !g.protected(*p)
                // 101.2: "can't be the target of …" on a player.
                && g.legal_mods_env(crate::chars::Subject::Player(*p)).iter().all(|(m, mctx, menv)| match m {
                    tcg_ir::Mod::CantBeTargetedBy(q) => source.is_none() || !targeter(*mctx, menv, q),
                    tcg_ir::Mod::HexproofFrom(q) => {
                        *p == ctx.you || source.is_none() || !targeter(*mctx, menv, q)
                    }
                    _ => true,
                })
                && (*p == ctx.you
                    || !g
                        .legal_mods(crate::chars::Subject::Player(*p))
                        .iter()
                        .any(|(m, _)| *m == tcg_ir::Mod::Hexproof))
        }
        _ => true,
    });
    out
}

/// 122.1: the counters of `kind` in a counter list; `any` counts every kind.
fn count_kind(counters: &[(alloc::string::String, u32)], kind: &str) -> u32 {
    counters.iter().filter(|(k, _)| kind == "any" || k == kind).map(|(_, n)| *n).sum()
}

/// A type predicate on a card definition (card names, 201.4a): types, supertypes, subtypes and
/// their combinations; anything else doesn't match.
pub(crate) fn def_matches(d: &tcg_ir::CardDef, p: &Pred) -> bool {
    match p {
        Pred::Any => true,
        Pred::Type(t) => d.types.contains(t),
        Pred::Supertype(s) => d.supertypes.contains(s),
        Pred::Subtype(s) => d.subtypes.iter().any(|x| x == s),
        Pred::Not(q) => !def_matches(d, q),
        Pred::And(ps) => ps.iter().all(|q| def_matches(d, q)),
        Pred::Or(ps) => ps.iter().any(|q| def_matches(d, q)),
        _ => false,
    }
}

/// A constant expression's value (a printed keyword's arguments); anything else is None.
pub(crate) fn constant(e: &Expr) -> Value {
    match e {
        Expr::Int(n) => Value::Int(*n),
        Expr::Mana(m) => Value::Mana(*m),
        Expr::PredLit(p) => Value::Pred(alloc::sync::Arc::new((**p).clone())),
        Expr::CostLit(c) => Value::Cost(alloc::sync::Arc::new((**c).clone())),
        _ => Value::None,
    }
}
