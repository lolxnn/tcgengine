//! The program interpreter (v0.5 §5.7.4): IR v2 run directly, with an explicit continuation
//! (a work stack of blocks, loops and `together` buffers) and an environment of bindings. A
//! `Program` frame suspends only by asking a decision or by proposing a batch (v0.5 §5.2).

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use tcg_ir::{Ability, Cmp, Count, Expr, ManaSpec, MoveCause, Place, Pred, Program, Stmt, Verb, ZoneName};

use crate::chars::Chars;
use crate::db::CardId;
use crate::event::{Cause, DamageTarget, Event, Position};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::protocol::{DecisionKind, Reason, Response};
use crate::replace::{Inherit, ProposeFrame};
use crate::state::{NO_INSTANCE, Zone};
use crate::value::Value;

/// Which program: ability `ability` of `card` (a spell's program is its `Spell` ability).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ProgKey {
    pub card: CardId,
    pub ability: u16,
}

/// Who and what a program is about (ir-v2 §7.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Ctx {
    /// `this`: the spell, or the source of an ability.
    pub this: ObjectId,
    pub you: PlayerId,
    /// Inside a rule's `affect`: the object being affected (ir-v2 §7.1 `it`).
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
    /// End of a `together`: propose the collected events as one batch.
    EndTogether {
        capture: Option<u16>,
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
    },
    Choose {
        bind: u16,
        from: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
        remaining: u32,
        can_stop: bool,
        by: PlayerId,
        one: bool,
    },
    May {
        at: Path,
        capture: Option<u16>,
    },
    PayAsk {
        at: Path,
        capture: Option<u16>,
    },
    Color {
        who: PlayerId,
        colors: Vec<u8>,
    },
    /// `choose-player`
    Player {
        bind: u16,
    },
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
    /// The moved objects, linked to this source without automatic return (607).
    LinkedOnly(ObjectId),
    /// Whether the coin flip was won.
    Flip,
    /// The player chosen at random.
    RandomPlayer,
    RandomObjects,
    Moved,
    Amount,
    Paid,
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
    together: Vec<Vec<Event>>,
    wait: Option<Wait>,
    /// A replacement program: what its events inherit (614.5).
    inherit: Option<Inherit>,
    /// The resolving spell or ability (S4 watches).
    pub stack: Option<ObjectId>,
    /// A mana ability's program: the cause its mana has (106.12, 605.1b).
    pub mana_cause: Option<Cause>,
    /// 614.12a: an "as it enters" program: the entering object, which the effects it creates
    /// follow onto the battlefield.
    pub entering: Option<ObjectId>,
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
            stack: None,
            mana_cause: None,
            entering: None,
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
        Frame::Propose(Box::new(ProposeFrame::new(cause, events, self.inherit.as_ref())))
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

impl Game {
    // ---------------------------------------------------------------------------------------
    // Expressions (ir-v2 §7): read the projection only (P5), or last known information.

    pub(crate) fn eval(&self, ctx: Ctx, env: &[Value], e: &Expr) -> Value {
        self.eval_in(&|id| self.chars(id), ctx, env, e)
    }

    /// Evaluate against a characteristics view: the projection, or inside the layer loop the
    /// partial projection (v0.5 §5.4.4).
    pub(crate) fn eval_in(&self, cv: &dyn Fn(ObjectId) -> Option<Chars>, ctx: Ctx, env: &[Value], e: &Expr) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
            Expr::Int(n) => Value::Int(*n),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::This => Value::Object(ctx.this),
            Expr::It => ctx.it.map_or(Value::None, Value::Object),
            // 107.3: X of the spell (or of the spell an entering permanent was).
            Expr::ActivePlayer => Value::Player(self.state.active()),
            Expr::YourTurn => Value::Bool(self.state.active() == ctx.you),
            Expr::Mana(m) => Value::Mana(*m),
            // 202.1: no mana cost is no value (a spell with none can't be cast for "its mana
            // cost", e.g. with a granted flashback).
            // A card that has since moved (exiled to pay a cost): the card it became.
            Expr::ManaCostOf(o) => ev(o)
                .objects()
                .first()
                .and_then(|&o| cv(o).or_else(|| self.state.successor(o).and_then(cv)))
                .and_then(|c| c.mana_cost)
                .map_or(Value::None, Value::Mana),
            Expr::CanSearch(p) => Value::Players(
                ev(p)
                    .players()
                    .into_iter()
                    .filter(|&q| {
                        !self
                            .legal_mods(crate::chars::Subject::Player(q))
                            .iter()
                            .any(|(m, _)| *m == tcg_ir::Mod::CantSearch)
                    })
                    .collect(),
            ),
            Expr::ThisTurn(p) | Expr::LastTurn(p) => {
                let log = self.state.log();
                let began =
                    |before: usize| log[..before].iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. }));
                let (start, end) = match e {
                    Expr::ThisTurn(_) => (began(log.len()).map_or(0, |i| i + 1), log.len()),
                    // The previous turn: between the last two turn beginnings (none on turn 1).
                    _ => match began(log.len()) {
                        Some(this) => (began(this).map_or(this, |i| i + 1), this),
                        None => (0, 0),
                    },
                };
                let full = log;
                let log = &log[..end];
                // An object that has since changed zones is read as the card it became (a stand-in
                // for its last known characteristics, 608.2h, which aren't kept for history): a
                // permanent that left the battlefield, a spell that was cast and resolved.
                let stand_in = |mut o: ObjectId| {
                    for _ in 0..8 {
                        if self.state.object(o).is_some() {
                            return self.chars(o);
                        }
                        o = full.iter().find_map(|e| match e.env.event {
                            Event::Move { object, new: Some(n), .. } if object == o => Some(n),
                            _ => None,
                        })?;
                    }
                    None
                };
                let n = log[start..]
                    .iter()
                    .filter(|e| {
                        let mut before = alloc::collections::BTreeMap::new();
                        if let Event::Move { object, new: Some(n), from: Zone::Battlefield, .. } = e.env.event
                            && let Some(c) = self.chars(n)
                        {
                            before.insert(object, c);
                        }
                        if let Event::Cast { spell } = e.env.event
                            && self.state.object(spell).is_none()
                            && let Some(c) = stand_in(spell)
                        {
                            before.insert(spell, c);
                        }
                        let mut env2 = env.to_vec();
                        self.trigger_matches(p, ctx, &mut env2, e.env.cause, &e.env.event, &before)
                    })
                    .count();
                Value::Int(n as i64)
            }
            Expr::DefendingPlayerOf(a) => {
                let a = ev(a).objects().first().copied();
                self.state
                    .combat()
                    .and_then(|c| c.attackers.iter().find(|x| Some(x.0) == a).map(|x| x.1))
                    .map_or(Value::None, Value::Player)
            }
            Expr::DefendingPlayer => {
                let attacked =
                    self.state.combat().and_then(|c| c.attackers.iter().find(|a| a.0 == ctx.this).map(|a| a.1));
                let nonactive = self.state.turn_order_from(self.state.active()).into_iter().nth(1);
                attacked.or(nonactive).map_or(Value::None, Value::Player)
            }
            Expr::LibraryUntil(p, q) => {
                let Some(&pl) = ev(p).players().first() else { return Value::Objects(Vec::new()) };
                let mut out = Vec::new();
                // The top of a library is its last element.
                for &o in self.state.player(pl).library.iter().rev() {
                    out.push(o);
                    if self.matches(ctx, env, o, q) {
                        break;
                    }
                }
                Value::Objects(out)
            }
            Expr::AttackTarget(o) => {
                let Some(&a) = ev(o).objects().first() else { return Value::None };
                let combat = self.state.combat();
                match combat.and_then(|c| c.at_planeswalker.iter().find(|x| x.0 == a).map(|x| x.1)) {
                    Some(pw) => Value::Object(pw),
                    None => combat
                        .and_then(|c| c.attackers.iter().find(|x| x.0 == a).map(|x| x.1))
                        .map_or(Value::None, Value::Player),
                }
            }
            Expr::ManaPotential(p) => {
                let p = ev(p).players().first().copied().unwrap_or(ctx.you);
                Value::Int(i64::from(self.mana_potential(p)))
            }
            Expr::During(st) => Value::Bool(self.state.step().map(crate::triggers::step_name) == Some(*st)),
            Expr::Linked => Value::Objects(
                self.state
                    .links()
                    .iter()
                    .filter(|l| l.0 == ctx.this && self.state.object(l.1).is_some())
                    .map(|l| l.1)
                    .collect(),
            ),
            Expr::SomePlayer { bind, over, cond } => Value::Bool(ev(over).players().into_iter().any(|p| {
                let mut e = env.to_vec();
                if e.len() <= bind.0 as usize {
                    e.resize(bind.0 as usize + 1, Value::None);
                }
                e[bind.0 as usize] = Value::Player(p);
                self.eval_in(cv, ctx, &e, cond).truthy()
            })),
            Expr::MaxOver { bind, over, value } | Expr::SumOver { bind, over, value } => {
                let o = ev(over);
                let items: Vec<Value> = o
                    .players()
                    .into_iter()
                    .map(Value::Player)
                    .chain(o.objects().into_iter().map(Value::Object))
                    .collect();
                let vals = items.into_iter().map(|v| {
                    let mut e = env.to_vec();
                    if e.len() <= bind.0 as usize {
                        e.resize(bind.0 as usize + 1, Value::None);
                    }
                    e[bind.0 as usize] = v;
                    self.eval_in(cv, ctx, &e, value).int()
                });
                Value::Int(if matches!(e, Expr::SumOver { .. }) { vals.sum() } else { vals.max().unwrap_or(0) })
            }
            Expr::DealtDamageThisTurn(ps) => {
                Value::Bool(ev(ps).players().iter().any(|p| self.state.damaged_this_turn(*p)))
            }
            Expr::Chosen => self.state.memory(ctx.this).cloned().unwrap_or_default(),
            // 107.3: the announced X of this spell; for an ability (whose `this` is its source),
            // of the ability resolving now, else of its topmost ability on the stack (the one
            // being activated, 601.2a: its targets may depend on X).
            Expr::X => {
                let resolving = self.frames.iter().rev().find_map(|f| match f {
                    crate::frames::Frame::Resolve { object, .. } => Some(*object),
                    _ => None,
                });
                let own_ability = || {
                    self.state.stack().iter().rev().copied().find(|&o| {
                        self.state.stack_data(o).is_some_and(|d| d.ability.is_some_and(|(src, _)| src == ctx.this))
                    })
                };
                let x = self
                    .state
                    .stack_data(ctx.this)
                    .map(|d| d.x)
                    .or_else(|| {
                        resolving
                            .filter(|&o| {
                                self.state.stack_data(o).is_some_and(|d| d.ability.is_some_and(|(s, _)| s == ctx.this))
                            })
                            .or_else(own_ability)
                            .and_then(|o| self.state.stack_data(o))
                            .map(|d| d.x)
                    })
                    // 611.2d: an effect the spell or ability created keeps the X it had then.
                    .or_else(|| self.state.effects().iter().rev().find(|e| e.ctx.this == ctx.this).map(|e| e.x))
                    .unwrap_or(0);
                Value::Int(i64::from(x))
            }
            Expr::Counters(o, k) => {
                let v = ev(o);
                let n = match v.players().first() {
                    Some(&p) if v.objects().is_empty() => self.player_counters(p, k),
                    _ => v.objects().first().map_or(0, |&id| self.counters_on(id, k)),
                };
                Value::Int(i64::from(n))
            }
            Expr::Enchanted => self.state.object(ctx.this).and_then(|o| o.attached).map_or(Value::None, Value::Object),
            Expr::EnchantedPlayer => {
                self.state.object(ctx.this).and_then(|o| o.attached_player).map_or(Value::None, Value::Player)
            }
            Expr::NewObject(o) => {
                ev(o).objects().first().and_then(|&id| self.state.successor(id)).map_or(Value::None, Value::Object)
            }
            Expr::Holds(o, p) => Value::Bool(
                ev(o)
                    .objects()
                    .first()
                    .is_some_and(|&id| self.state.object(id).is_some() && self.matches_in(cv, ctx, env, id, p)),
            ),
            Expr::You => Value::Player(ctx.you),
            Expr::Var(b) => env.get(b.0 as usize).cloned().unwrap_or_default(),
            Expr::Players => Value::Players(self.state.turn_order_from(self.state.active())),
            Expr::Opponents(of) => {
                let me = ev(of).players();
                Value::Players(
                    self.state.turn_order_from(self.state.active()).into_iter().filter(|p| !me.contains(p)).collect(),
                )
            }
            Expr::ControllerOf(o) => match ev(o) {
                Value::Player(p) => Value::Player(p),
                v => v.objects().first().map_or(Value::None, |&id| Value::Player(self.controller_or_lki(cv, id))),
            },
            Expr::OwnerOf(o) => ev(o).objects().first().map_or(Value::None, |&id| match self.state.object(id) {
                Some(x) => Value::Player(x.owner),
                None => self.state.lki(id).map_or(Value::None, |l| Value::Player(l.owner)),
            }),
            Expr::Objects { zones, owner, pred } => {
                let owners = match owner {
                    Some(o) => ev(o).players(),
                    None => self.state.turn_order_from(self.state.active()),
                };
                let mut out = Vec::new();
                for z in zones {
                    let ids: Vec<ObjectId> = match z {
                        // 614.12: a hypothetical projection sees the entering object there.
                        ZoneName::Battlefield => {
                            let mut v = self.state.battlefield().to_vec();
                            v.extend(self.hypothetical.get().filter(|h| !v.contains(h)));
                            v
                        }
                        ZoneName::Stack => self
                            .state
                            .stack()
                            .iter()
                            .rev()
                            .copied()
                            .filter(|&o| self.state.object(o).is_some_and(|x| x.instance != NO_INSTANCE))
                            .collect(),
                        ZoneName::Exile => self.state.exile().to_vec(),
                        ZoneName::Hand => owners.iter().flat_map(|&p| self.state.player(p).hand.clone()).collect(),
                        ZoneName::Library => owners
                            .iter()
                            .flat_map(|&p| self.state.player(p).library.iter().rev().copied().collect::<Vec<_>>())
                            .collect(),
                        ZoneName::Graveyard => {
                            owners.iter().flat_map(|&p| self.state.player(p).graveyard.clone()).collect()
                        }
                    };
                    let owned = |id: ObjectId| {
                        owner.is_none() || self.state.object(id).is_some_and(|o| owners.contains(&o.owner))
                    };
                    out.extend(ids.into_iter().filter(|&id| owned(id) && self.matches_in(cv, ctx, env, id, pred)));
                }
                Value::Objects(out)
            }
            Expr::PlayersOrObjects { objects, .. } => {
                // Only used as a target set; see `target_candidates`.
                ev(objects)
            }
            Expr::TopOfLibrary(p, n) => {
                let lib = ev(p).players().first().map(|&p| self.state.player(p).library.clone()).unwrap_or_default();
                let n = ev(n).int().max(0) as usize;
                Value::Objects(lib.iter().rev().take(n).copied().collect())
            }
            Expr::LifeCanChange(p) => Value::Bool(ev(p).players().first().is_some_and(|&p| {
                !self
                    .legal_mods(crate::chars::Subject::Player(p))
                    .iter()
                    .any(|(m, _)| *m == tcg_ir::Mod::LifeCantChange)
            })),
            // The library's first element is its bottom.
            Expr::BottomOfLibrary(p, n) => {
                let lib = ev(p).players().first().map(|&p| self.state.player(p).library.clone()).unwrap_or_default();
                let n = ev(n).int().max(0) as usize;
                Value::Objects(lib.iter().take(n).copied().collect())
            }
            Expr::Count(s) => {
                let v = ev(s);
                Value::Int((v.objects().len() + v.players().len()) as i64)
            }
            Expr::Power(o) => {
                ev(o).objects().first().map_or(Value::Int(0), |&id| Value::Int(i64::from(self.power_or_lki(cv, id))))
            }
            Expr::Toughness(o) => ev(o).objects().first().map_or(Value::Int(0), |&id| {
                let t = cv(id).and_then(|c| c.toughness).or_else(|| self.state.lki(id).and_then(|l| l.toughness));
                Value::Int(i64::from(t.unwrap_or(0)))
            }),
            Expr::ManaValue(o) => ev(o).objects().first().map_or(Value::Int(0), |&id| {
                let mv = cv(id).map(|c| c.mana_value).or_else(|| self.state.lki(id).map(|l| l.mana_value));
                Value::Int(i64::from(mv.unwrap_or(0)))
            }),
            Expr::Life(p) => ev(p).players().first().map_or(Value::Int(0), |&p| Value::Int(self.state.player(p).life)),
            Expr::Add(a, b) => Value::Int(ev(a).int().saturating_add(ev(b).int())),
            Expr::Sub(a, b) => Value::Int(ev(a).int().saturating_sub(ev(b).int())),
            Expr::Mul(a, b) => Value::Int(ev(a).int().saturating_mul(ev(b).int())),
            Expr::Div(a, b) => Value::Int(ev(a).int().checked_div(ev(b).int()).unwrap_or(0)),
            Expr::Share { shares, target } => {
                let t = match ev(target) {
                    Value::Object(o) => Some(crate::protocol::TargetChoice::Object(o)),
                    Value::Player(p) => Some(crate::protocol::TargetChoice::Player(p)),
                    _ => None,
                };
                match env.get(shares.0 as usize) {
                    Some(Value::Shares(v)) => {
                        Value::Int(i64::from(v.iter().find(|x| Some(x.0) == t).map_or(0, |x| x.1)))
                    }
                    _ => Value::Int(0),
                }
            }
            Expr::Compare(op, a, b) => Value::Bool(cmp(*op, ev(a).int(), ev(b).int())),
            Expr::Exists(s) => {
                let v = ev(s);
                Value::Bool(!v.objects().is_empty() || !v.players().is_empty())
            }
            Expr::And(xs) => Value::Bool(xs.iter().all(|x| ev(x).truthy())),
            Expr::Or(xs) => Value::Bool(xs.iter().any(|x| ev(x).truthy())),
            Expr::Not(x) => Value::Bool(!ev(x).truthy()),
            Expr::Union(xs) => Value::Objects(xs.iter().flat_map(|x| ev(x).objects()).collect()),
        }
    }

    /// 122.1: counters of a kind on an object.
    /// 701.3b, 301.5c, 303.4: whether `what` can be attached to `to` (on the battlefield): an
    /// Equipment only to a creature; an Aura only to what its enchant ability allows; neither to
    /// a permanent with protection from it (702.16c).
    pub(crate) fn attachment_legal(&self, what: ObjectId, to: ObjectId) -> bool {
        let on_field = |o: ObjectId| self.state.object(o).is_some_and(|x| x.zone == Zone::Battlefield);
        if what == to || !on_field(to) {
            return false;
        }
        let (Some(w), Some(t)) = (self.chars(what), self.chars(to)) else { return false };
        if w.subtypes.iter().any(|s| s == "equipment") && !t.is(tcg_ir::CardType::Creature) {
            return false;
        }
        if let Some(card) = self.state.object(what).map(|o| o.card)
            && let Some(pred) = self.db.def(card).abilities.iter().find_map(|a| match a {
                tcg_ir::Ability::Enchant(p) => Some(p),
                _ => None,
            })
        {
            let ctx = Ctx { this: what, you: w.controller, it: None };
            if !self.matches(ctx, &[], to, pred) {
                return false;
            }
        }
        !self
            .legal_mods(crate::chars::Subject::Object(to))
            .iter()
            .any(|(m, ctx)| matches!(m, tcg_ir::Mod::Protection(p) if self.matches(*ctx, &[], what, p)))
    }

    /// The counters of `kind` on an object; `any` counts every kind (122.1).
    pub(crate) fn counters_on(&self, id: ObjectId, kind: &str) -> u32 {
        self.state.object(id).map_or(0, |o| count_kind(&o.counters, kind))
    }

    pub(crate) fn player_counters(&self, p: PlayerId, kind: &str) -> u32 {
        count_kind(&self.state.player(p).counters, kind)
    }

    pub(crate) fn power_or_lki(&self, cv: &dyn Fn(ObjectId) -> Option<Chars>, id: ObjectId) -> i32 {
        cv(id).and_then(|c| c.power).or_else(|| self.state.lki(id).and_then(|l| l.power)).unwrap_or(0)
    }

    fn controller_or_lki(&self, cv: &dyn Fn(ObjectId) -> Option<Chars>, id: ObjectId) -> PlayerId {
        match cv(id) {
            Some(c) => c.controller,
            None => self.state.lki(id).map_or(self.state.active(), |l| l.controller),
        }
    }

    pub(crate) fn matches(&self, ctx: Ctx, env: &[Value], id: ObjectId, p: &Pred) -> bool {
        self.matches_in(&|o| self.chars(o), ctx, env, id, p)
    }

    pub(crate) fn matches_in(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<Chars>,
        ctx: Ctx,
        env: &[Value],
        id: ObjectId,
        p: &Pred,
    ) -> bool {
        let Some(c) = cv(id) else { return false };
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match p {
            Pred::Any => true,
            Pred::Type(t) => c.is(*t),
            Pred::Supertype(s) => c.supertypes.contains(s),
            Pred::Subtype(s) => c.subtypes.contains(s),
            Pred::ControlledBy(pl) => ev(pl).players().contains(&c.controller),
            // 301.5a; for an object that left the battlefield, what was attached to it then
            // (608.2h).
            Pred::AttachedTo(o) if matches!(ev(o), Value::Player(_) | Value::Players(_)) => {
                let ps = ev(o).players();
                self.state.object(id).and_then(|x| x.attached_player).is_some_and(|p| ps.contains(&p))
            }
            Pred::AttachedTo(o) => ev(o).objects().into_iter().any(|a| {
                let gone = self.state.object(a).is_none_or(|x| x.zone != Zone::Battlefield);
                if gone {
                    self.state.lki(a).is_some_and(|l| l.attachments.contains(&id))
                } else {
                    self.state.object(id).is_some_and(|x| x.attached == Some(a))
                }
            }),
            Pred::OwnedBy(pl) => self.state.object(id).is_some_and(|o| ev(pl).players().contains(&o.owner)),
            Pred::Tapped => self.state.object(id).is_some_and(|o| o.tapped),
            // 111.1; a token that left the battlefield is still an object (in its new zone) until
            // 704.5d makes it cease to exist, which is when leave triggers have been matched.
            Pred::Token => self.state.object(id).is_some_and(|o| o.token),
            Pred::Transformed => self.state.object(id).is_some_and(|o| o.transformed),
            Pred::Untapped => self.state.object(id).is_some_and(|o| !o.tapped),
            Pred::Other => id != ctx.this,
            Pred::Is(x) => ev(x).objects().contains(&id),
            Pred::SameNameAs(x) => ev(x).objects().first().is_some_and(|&o| {
                let card = self.state.object(o).map(|x| x.card).or_else(|| self.state.lki(o).map(|l| l.card));
                card.is_some_and(|k| self.db.def(k).name == c.name)
            }),
            Pred::Power(op, x) => c.power.is_some_and(|v| cmp(*op, i64::from(v), ev(x).int())),
            Pred::Toughness(op, x) => c.toughness.is_some_and(|v| cmp(*op, i64::from(v), ev(x).int())),
            Pred::ManaValue(op, x) => cmp(*op, i64::from(c.mana_value), ev(x).int()),
            Pred::Has(k) => c.has(k),
            Pred::Color(i) => c.colors & (1 << i) != 0,
            Pred::DrawnThisTurn => self.state.drawn_this_turn(id),
            Pred::NameIs(n) => c.name == *n,
            Pred::TypeValue(v) => {
                let i = ev(v).int();
                i >= 0 && tcg_ir::PERMANENT_TYPES.get(i as usize).is_some_and(|t| c.is(*t))
            }
            Pred::SubtypeValue(v) => {
                let i = ev(v).int();
                i >= 0 && self.db.creature_types().get(i as usize).is_some_and(|t| c.subtypes.contains(t))
            }
            Pred::DealtDamageBy(o) => ev(o).objects().first().is_some_and(|&src| self.state.dealt_damage(src, id)),
            Pred::InZone(z) => self.state.object(id).is_some_and(|x| x.zone == zone_of(*z)),
            Pred::Spell => {
                self.casting_probe.get() == Some(id)
                    || self.state.object(id).is_some_and(|x| x.zone == Zone::Stack && x.instance != NO_INSTANCE)
            }
            Pred::TargetsOnly(q) => self.state.stack_data(id).is_some_and(|d| {
                let mut ts: Vec<crate::protocol::TargetChoice> = d.targets.iter().flatten().copied().collect();
                ts.sort();
                ts.dedup();
                matches!(ts[..], [crate::protocol::TargetChoice::Object(o)] if self.matches_in(cv, ctx, env, o, q))
            }),
            Pred::CouldTarget(s) => ev(s).objects().first().is_some_and(|&spell| {
                let Some(o) = self.state.object(spell).filter(|o| o.zone == Zone::Stack) else { return false };
                let data = self.state.stack_data(spell).cloned().unwrap_or_default();
                let sctx = Ctx { this: spell, you: o.controller, it: None };
                self.spell_targets(spell).iter().any(|t| {
                    target_candidates(self, sctx, &data.env, &t.from)
                        .contains(&crate::protocol::TargetChoice::Object(id))
                })
            }),
            Pred::Targets(q) => self.state.stack_data(id).is_some_and(|d| {
                d.targets.iter().flatten().any(|t| match t {
                    crate::protocol::TargetChoice::Object(o) => self.matches_in(cv, ctx, env, *o, q),
                    crate::protocol::TargetChoice::Player(_) => false,
                })
            }),
            Pred::SharesTypeWith(o) => ev(o)
                .objects()
                .iter()
                .filter_map(|&x| cv(x))
                .any(|other| other.types.iter().any(|t| c.types.contains(t))),
            Pred::SharesColorWith(o) => {
                ev(o).objects().first().and_then(|&x| cv(x)).is_some_and(|other| other.colors & c.colors != 0)
            }
            Pred::Enchanted => {
                self.state.battlefield().iter().any(|&a| self.state.object(a).is_some_and(|x| x.attached == Some(id)))
            }
            Pred::Attacking => self.state.combat().is_some_and(|k| k.attackers.iter().any(|a| a.0 == id)),
            Pred::Blocking => self.state.combat().is_some_and(|k| k.blocks.iter().any(|b| b.0 == id)),
            Pred::ColorIs(v) => match ev(v) {
                Value::Int(i @ 0..=4) => c.colors & (1 << i) != 0,
                _ => false,
            },
            Pred::Named(v) => match ev(v) {
                Value::Int(i) if i >= 0 => self.db.get(crate::db::CardId(i as u32)).is_some_and(|d| d.name == c.name),
                _ => false,
            },
            Pred::Counters(k, op, n) => cmp(*op, i64::from(self.counters_on(id, k)), ev(n).int()),
            Pred::And(ps) => ps.iter().all(|q| self.matches_in(cv, ctx, env, id, q)),
            Pred::Or(ps) => ps.iter().any(|q| self.matches_in(cv, ctx, env, id, q)),
            Pred::Not(q) => !self.matches_in(cv, ctx, env, id, q),
        }
    }

    // ---------------------------------------------------------------------------------------
    // Execution

    pub(crate) fn step_program(&mut self, mut f: Box<ProgFrame>) -> Next {
        // 115.7: the next slot of a new-targets choice.
        if matches!(f.wait, Some(Wait::NewTarget { .. }))
            && let Some(n) = self.ask_new_target(&mut f)
        {
            return n;
        }
        // Resume: bind what a child frame produced.
        if let Some(Wait::Child { bind, kind, log_from }) = f.wait.clone() {
            f.wait = None;
            let v = self.capture(kind, log_from);
            if let Some(slot) = f.env.get_mut(bind as usize) {
                *slot = v;
            }
        }
        loop {
            let Some(top) = f.work.last_mut() else { return Next::Pop };
            match top {
                Work::EndTogether { capture } => {
                    let capture = *capture;
                    f.work.pop();
                    let events = f.together.pop().unwrap_or_default();
                    if events.is_empty() {
                        if let Some(b) = capture {
                            f.env[b as usize] = Value::Objects(Vec::new());
                        }
                        continue;
                    }
                    if let Some(b) = capture {
                        f.wait = Some(Wait::Child { bind: b, kind: Capture::Moved, log_from: self.state.log().len() });
                    }
                    let child = f.propose(Cause::Effect, events);
                    return Next::Call(Frame::Program(f), child);
                }
                Work::ForEach { at, items, next, .. } => {
                    if (*next as usize) >= items.len() {
                        f.work.pop();
                        continue;
                    }
                    let item = items[*next as usize].clone();
                    *next += 1;
                    let at = at.clone();
                    let p = prog_of(self, &f.prog);
                    let (i, _) = *at.last().expect("for-each path");
                    let parent = &at[..at.len() - 1];
                    let Stmt::ForEach { bind, .. } = unwrap_as(&block_at(p, parent)[i as usize]) else {
                        unreachable!()
                    };
                    f.env[bind.0 as usize] = item;
                    let mut body = at.clone();
                    body.last_mut().expect("path").1 = 0;
                    f.work.push(Work::Block { path: body, next: 0 });
                    continue;
                }
                Work::Block { path, next } => {
                    let p = prog_of(self, &f.prog);
                    let block = block_at(p, path);
                    if (*next as usize) >= block.len() {
                        f.work.pop();
                        continue;
                    }
                    let i = *next;
                    *next += 1;
                    let at: Path = path.iter().copied().chain([(i, 0)]).collect();
                    let s = block[i as usize].clone();
                    if let Some(n) = self.exec(&mut f, &s, at, None) {
                        return n;
                    }
                }
            }
        }
    }

    /// Execute one statement. `capture` is the binding of an enclosing `as`. Returns `Some` when
    /// the program suspends.
    fn exec(&mut self, f: &mut Box<ProgFrame>, s: &Stmt, at: Path, capture: Option<u16>) -> Option<Next> {
        let (ctx, env) = (f.ctx, f.env.clone());
        match s {
            Stmt::Let { bind, expr } => {
                f.env[bind.0 as usize] = self.eval(ctx, &env, expr);
                None
            }
            Stmt::As { bind, stmt } => self.exec(f, stmt, at, Some(bind.0)),
            Stmt::Choose { bind, from, by, count, ordered, .. } => {
                let from = self.eval(ctx, &env, from).objects();
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                let (n, can_stop) = match count {
                    Count::Exactly(e) => (self.eval(ctx, &env, e).int().max(0) as u32, false),
                    Count::UpTo(e) => (self.eval(ctx, &env, e).int().max(0) as u32, true),
                };
                let one = matches!(count, Count::Exactly(Expr::Int(1)));
                // 609.3: if fewer objects than required exist, all of them are chosen (unless their
                // order is being chosen).
                if !can_stop && (from.len() as u32) <= n && !(*ordered && from.len() > 1) {
                    f.env[bind.0 as usize] = if one {
                        from.first().map_or(Value::None, |&o| Value::Object(o))
                    } else {
                        Value::Objects(from)
                    };
                    return None;
                }
                if n == 0 || from.is_empty() {
                    f.env[bind.0 as usize] = if one { Value::None } else { Value::Objects(Vec::new()) };
                    return None;
                }
                f.wait = Some(Wait::Choose { bind: bind.0, from, chosen: Vec::new(), remaining: n, can_stop, by, one });
                Some(self.ask_wait(f))
            }
            Stmt::May { by, .. } => {
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                f.wait = Some(Wait::May { at, capture });
                Some(Next::Ask(Frame::Program(f.clone()), by, DecisionKind::YesNo { reason: Reason::May }))
            }
            Stmt::If { cond, .. } => {
                let mut path = at;
                path.last_mut().expect("path").1 = if self.eval(ctx, &env, cond).truthy() { 0 } else { 1 };
                f.work.push(Work::Block { path, next: 0 });
                None
            }
            Stmt::ForEach { over, .. } => {
                let v = self.eval(ctx, &env, over);
                let items: Vec<Value> = match v {
                    Value::Players(ps) => ps.into_iter().map(Value::Player).collect(),
                    Value::Objects(os) => os.into_iter().map(Value::Object).collect(),
                    Value::Targets(ts) => ts
                        .into_iter()
                        .map(|t| match t {
                            crate::protocol::TargetChoice::Object(o) => Value::Object(o),
                            crate::protocol::TargetChoice::Player(p) => Value::Player(p),
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                if let Some(b) = capture {
                    f.env[b as usize] = Value::Objects(Vec::new());
                }
                f.work.push(Work::ForEach { at, items, next: 0, acc: capture });
                None
            }
            Stmt::Yield(e) => {
                let add = self.eval(ctx, &env, e).objects();
                let acc = f.work.iter().rev().find_map(|w| match w {
                    Work::ForEach { acc: Some(a), .. } => Some(*a),
                    _ => None,
                });
                if let Some(a) = acc {
                    let mut all = f.env[a as usize].objects();
                    all.extend(add);
                    f.env[a as usize] = Value::Objects(all);
                }
                None
            }
            Stmt::Together(_) => {
                f.work.push(Work::EndTogether { capture });
                f.together.push(Vec::new());
                f.work.push(Work::Block { path: at, next: 0 });
                None
            }
            Stmt::Pay { by, optional, .. } => {
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                if *optional {
                    f.wait = Some(Wait::PayAsk { at, capture });
                    return Some(Next::Ask(Frame::Program(f.clone()), by, DecisionKind::YesNo { reason: Reason::May }));
                }
                Some(self.start_pay(f, at, capture, by))
            }
            // 611.2c: the affected sets are fixed now.
            Stmt::Effect { duration, rules } => {
                // 611.2b, S4: a one-way duration that failed (now, or while the spell or ability was
                // on the stack) means the effect does nothing.
                if let tcg_ir::Duration::While(c) = duration {
                    let failed = f.stack.and_then(|o| self.state.stack_data(o)).is_some_and(|d| d.watch_failed);
                    if failed || !self.eval(ctx, &env, c).truthy() {
                        return None;
                    }
                }
                let sets: Vec<Vec<ObjectId>> = rules
                    .iter()
                    .map(|r| match r {
                        tcg_ir::Rule::Affect { set, .. } => self.eval(ctx, &env, set).objects(),
                        _ => Vec::new(),
                    })
                    .collect();
                let players: Vec<Vec<PlayerId>> = rules
                    .iter()
                    .map(|r| match r {
                        tcg_ir::Rule::Affect { set, .. } => self.eval(ctx, &env, set).players(),
                        _ => Vec::new(),
                    })
                    .collect();
                let grant_args = self.grant_args_now(ctx, &env, rules, &sets);
                let e = Event::CreateEffect {
                    source: ctx.this,
                    controller: ctx.you,
                    duration: duration.clone(),
                    rules: rules.clone(),
                    sets,
                    players,
                    env: env.clone(),
                    x: self.eval(ctx, &env, &Expr::X).int().max(0) as u32,
                    grant_args,
                    follows: f.entering,
                    id: None,
                };
                if let Some(buf) = f.together.last_mut() {
                    buf.push(e);
                    return None;
                }
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            Stmt::ChooseValue { bind, domain, by, of } => {
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                // 201.3: the names of real cards (not token definitions), of the given types.
                let cards: Vec<CardId> = if *domain == tcg_ir::ValueDomain::CardName {
                    (0..self.db.len())
                        .map(CardId)
                        .filter(|&c| {
                            let d = self.db.def(c);
                            d.oracle_id.is_some() && of.as_ref().is_none_or(|p| def_matches(d, p))
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                f.wait = Some(Wait::Value { bind: bind.0, domain: *domain, by, cards });
                Some(self.ask_wait(f))
            }
            Stmt::ChoosePlayer { bind, from, by } => {
                let among = self.eval(ctx, &env, from).players();
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                match among.as_slice() {
                    [] => {
                        f.env[bind.0 as usize] = Value::None;
                        None
                    }
                    [one] => {
                        f.env[bind.0 as usize] = Value::Player(*one);
                        None
                    }
                    _ => {
                        f.wait = Some(Wait::Player { bind: bind.0 });
                        Some(Next::Ask(
                            Frame::Program(f.clone()),
                            by,
                            DecisionKind::ChoosePlayer { reason: Reason::Effect, among },
                        ))
                    }
                }
            }
            // 603.7a: the delayed trigger keeps this program's bindings.
            Stmt::Delayed { pattern, once, this_turn, program } => {
                let e = Event::CreateDelayed {
                    source: ctx.this,
                    controller: ctx.you,
                    pattern: pattern.clone(),
                    once: *once,
                    this_turn: *this_turn,
                    program: program.clone(),
                    env: env.clone(),
                    id: None,
                };
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            Stmt::ChooseRandom { bind, from, count } => {
                let among = self.eval(ctx, &env, from).objects();
                let count = self.eval(ctx, &env, count).int().max(0) as u32;
                f.wait =
                    Some(Wait::Child { bind: bind.0, kind: Capture::RandomObjects, log_from: self.state.log().len() });
                let child = f.propose(Cause::Effect, vec![Event::RandomObjects { among, count, chosen: Vec::new() }]);
                Some(Next::Call(Frame::Program(f.clone()), child))
            }
            // 705
            Stmt::ChooseRandomPlayer { bind, from } => {
                let among = self.eval(ctx, &env, from).players();
                f.wait =
                    Some(Wait::Child { bind: bind.0, kind: Capture::RandomPlayer, log_from: self.state.log().len() });
                let child = f.propose(Cause::Effect, vec![Event::RandomPlayer { among, chosen: None }]);
                Some(Next::Call(Frame::Program(f.clone()), child))
            }
            Stmt::ChooseNumber { bind, by, max } => {
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                let max = self.eval(ctx, &env, max).int().max(0) as u32;
                f.wait = Some(Wait::Number { bind: bind.0 });
                Some(Next::Ask(
                    Frame::Program(f.clone()),
                    by,
                    DecisionKind::ChooseNumber { reason: Reason::Effect, min: 0, max },
                ))
            }
            Stmt::ChooseNewTargets(v) => {
                let spell = self.eval(ctx, &env, v).objects().first().copied()?;
                f.wait = Some(Wait::NewTarget { spell, slot: 0, by: ctx.you });
                self.ask_new_target(f)
            }
            Stmt::Remember(v) => {
                let value = self.eval(ctx, &env, v);
                let e = Event::Remember { object: ctx.this, value };
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            Stmt::Verb(v) => self.verb(f, v, capture),
        }
    }

    fn ask_wait(&self, f: &mut Box<ProgFrame>) -> Next {
        match f.wait.clone() {
            Some(Wait::Choose { from, chosen, remaining, can_stop, by, .. }) => {
                let left: Vec<ObjectId> = from.into_iter().filter(|o| !chosen.contains(o)).collect();
                let kind = DecisionKind::ChooseObject { reason: Reason::Effect, from: left, remaining, can_stop };
                Next::Ask(Frame::Program(f.clone()), by, kind)
            }
            Some(Wait::Value { domain, by, cards, .. }) => {
                let (reason, max) = match domain {
                    tcg_ir::ValueDomain::Color => (Reason::ChooseColor, 4),
                    tcg_ir::ValueDomain::CardName => {
                        let max = (cards.len() as u32).saturating_sub(1);
                        (Reason::CardName { cards }, max)
                    }
                    tcg_ir::ValueDomain::CreatureType => {
                        (Reason::CreatureType, (self.db.creature_types().len() as u32).saturating_sub(1))
                    }
                    tcg_ir::ValueDomain::PermanentType => (Reason::PermanentType, 5),
                };
                Next::Ask(Frame::Program(f.clone()), by, DecisionKind::ChooseNumber { reason, min: 0, max })
            }
            Some(Wait::Color { who, colors }) => {
                let max = colors.len() as u32 - 1;
                Next::Ask(
                    Frame::Program(f.clone()),
                    who,
                    DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, min: 0, max },
                )
            }
            _ => unreachable!("ask without a waiting choice"),
        }
    }

    /// 118.12, 605.3a: a payment during resolution, inside its own journal scope.
    fn start_pay(&mut self, f: &mut Box<ProgFrame>, at: Path, capture: Option<u16>, by: PlayerId) -> Next {
        let p = prog_of(self, &f.prog);
        let Stmt::Pay { cost, .. } = unwrap_as(&block_at(p, &at[..at.len() - 1])[at.last().expect("path").0 as usize])
        else {
            unreachable!("pay statement")
        };
        let mut cost = cost.clone();
        // Generic mana chosen during resolution ({X}): its amount is fixed now.
        let env = f.env.clone();
        let extra: u32 = cost
            .parts
            .iter()
            .map(|p| match p {
                tcg_ir::CostPart::GenericMana(e) => self.eval(f.ctx, &env, e).int().max(0) as u32,
                _ => 0,
            })
            .sum();
        cost.parts.retain(|p| !matches!(p, tcg_ir::CostPart::GenericMana(_)));
        if extra > 0 {
            let mut m = cost.mana.unwrap_or_default();
            m.generic += extra;
            cost.mana = Some(m);
        }
        let bind = capture.unwrap_or(u16::MAX);
        f.wait = Some(Wait::Child { bind, kind: Capture::Paid, log_from: self.state.log().len() });
        self.state.open_scope();
        let pay = crate::cast::PayFrame::new(by, None, f.ctx, &cost, true, true);
        Next::Call(Frame::Program(f.clone()), Frame::Pay(Box::new(pay)))
    }

    fn capture(&mut self, kind: Capture, log_from: usize) -> Value {
        match kind {
            Capture::Link(_) | Capture::LinkedOnly(_) => {
                let (source, auto) = match kind {
                    Capture::Link(s) => (s, true),
                    Capture::LinkedOnly(s) => (s, false),
                    _ => unreachable!(),
                };
                let moved = self.capture(Capture::Moved, log_from);
                let links: Vec<_> = moved
                    .objects()
                    .into_iter()
                    .filter(|o| self.state.object(*o).is_some_and(|x| x.zone == Zone::Exile))
                    .map(|object| (Cause::Procedure, Event::Link { source, object, auto }, None))
                    .collect();
                if !links.is_empty() {
                    self.apply_events(links);
                }
                moved
            }
            Capture::Paid => Value::Bool(self.last_pay.take().unwrap_or(false)),
            Capture::Moved => Value::Objects(
                self.state.log()[log_from..]
                    .iter()
                    .flat_map(|e| match &e.env.event {
                        Event::Move { new: Some(n), .. } => vec![*n],
                        Event::CreateTokens { created, .. } => created.clone(),
                        _ => Vec::new(),
                    })
                    .collect(),
            ),
            Capture::RandomObjects => self.state.log()[log_from..]
                .iter()
                .find_map(|e| match &e.env.event {
                    Event::RandomObjects { chosen, .. } => Some(Value::Objects(chosen.clone())),
                    _ => None,
                })
                .unwrap_or(Value::Objects(Vec::new())),
            Capture::RandomPlayer => self.state.log()[log_from..]
                .iter()
                .find_map(|e| match e.env.event {
                    Event::RandomPlayer { chosen: Some(p), .. } => Some(Value::Player(p)),
                    _ => None,
                })
                .unwrap_or_default(),
            Capture::Flip => Value::Bool(
                self.state.log()[log_from..]
                    .iter()
                    .any(|e| matches!(e.env.event, Event::CoinFlip { won: Some(true), .. })),
            ),
            Capture::Copied => self.state.log()[log_from..]
                .iter()
                .find_map(|e| match e.env.event {
                    Event::CopySpell { object: Some(o), .. } => Some(Value::Object(o)),
                    _ => None,
                })
                .unwrap_or_default(),
            Capture::Amount => Value::Int(
                self.state.log()[log_from..]
                    .iter()
                    .map(|e| match e.env.event {
                        Event::Damage { amount, .. }
                        | Event::LifeGain { amount, .. }
                        | Event::LifeLoss { amount, .. } => i64::from(amount),
                        _ => 0,
                    })
                    .sum(),
            ),
        }
    }

    /// Build a verb's events; collect them inside `together`, else propose them now.
    fn verb(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        let (ctx, env) = (f.ctx, f.env.clone());
        let ev = |g: &Self, e: &Expr| g.eval(ctx, &env, e);
        let live = |g: &Self, e: &Expr| -> Vec<ObjectId> {
            ev(g, e).objects().into_iter().filter(|&o| g.state.object(o).is_some()).collect()
        };
        let player = |g: &Self, e: &Expr| ev(g, e).players().first().copied();
        let mv = |o: ObjectId, to: Zone, place: Place, tapped: bool, controller: Option<PlayerId>| Event::Move {
            object: o,
            card: None,
            from: to,
            to,
            position: if place == Place::Bottom { Position::Bottom } else { Position::Top },
            tapped,
            controller,
            new: None,
        };
        let on = |g: &Self, o: ObjectId, z: Zone| g.state.object(o).is_some_and(|x| x.zone == z);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            Verb::Move { objs, to, place, tapped, under, cause } => {
                let to = zone_of(*to);
                let under = under.as_ref().and_then(|u| player(self, u));
                let c = match cause {
                    MoveCause::Exile => Cause::Exile,
                    _ => Cause::Effect,
                };
                (c, live(self, objs).into_iter().map(|o| mv(o, to, *place, *tapped, under)).collect(), Capture::Moved)
            }
            // 701.8: only permanents can be destroyed.
            // 701.19c: "can't be regenerated" is part of the destruction's cause.
            Verb::Destroy { objs: x, regenerate } => (
                if *regenerate { Cause::Destroy } else { Cause::DestroyNoRegen },
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Battlefield))
                    .map(|o| mv(o, Zone::Graveyard, Place::Top, false, None))
                    .collect(),
                Capture::Moved,
            ),
            // 701.21a: sacrifice moves a permanent its controller controls to its owner's graveyard.
            Verb::Sacrifice(x) => (
                Cause::Sacrifice,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Battlefield))
                    .map(|o| mv(o, Zone::Graveyard, Place::Top, false, None))
                    .collect(),
                Capture::Moved,
            ),
            // 701.9a
            Verb::Discard(x) => (
                Cause::Discard,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Hand))
                    .map(|o| mv(o, Zone::Graveyard, Place::Top, false, None))
                    .collect(),
                Capture::Moved,
            ),
            // 701.6a: a countered spell goes to its owner's graveyard.
            // 701.6a; an ability is removed from the stack (701.6b); 101.2: "can't be countered".
            Verb::Counter(x, to) => (
                Cause::Counter,
                live(self, x)
                    .into_iter()
                    .filter(|&o| {
                        on(self, o, Zone::Stack)
                            && !self.legal_mods(crate::chars::Subject::Object(o)).iter().any(|(m, mctx)| match m {
                                tcg_ir::Mod::CantBeCountered => true,
                                tcg_ir::Mod::CantBeCounteredBy(p) => self.matches(*mctx, &[], ctx.this, p),
                                _ => false,
                            })
                    })
                    .map(|o| match self.state.stack_data(o).and_then(|d| d.ability) {
                        Some(_) => Event::AbilityRemoved { object: o },
                        None => mv(o, to.map_or(Zone::Graveyard, zone_of), Place::Top, false, None),
                    })
                    .collect(),
                Capture::Moved,
            ),
            // 104.2b: each other player loses.
            Verb::WinGame(p) => {
                let winner = player(self, p);
                let e = self
                    .state
                    .turn_order_from(self.state.active())
                    .into_iter()
                    .filter(|q| Some(*q) != winner && winner.is_some())
                    .map(|q| Event::LoseGame { player: q, reason: crate::event::LossReason::OpponentWon })
                    .collect();
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.8: as many as there are, up to N.
            Verb::RemoveCounters { objs, kind, n } => {
                let n = ev(self, n).int().max(0) as u32;
                let e = live(self, objs)
                    .into_iter()
                    .filter_map(|o| {
                        let have = self.counters_on(o, kind);
                        (have > 0 && n > 0).then(|| Event::RemoveCounters {
                            object: o,
                            kind: kind.clone(),
                            amount: n.min(have),
                        })
                    })
                    .collect();
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.3
            // 406.3, 708: the players who know the card now keep knowing it face down.
            // 701.27
            Verb::Transform(x) => {
                // 701.27g: an ability of the permanent transforms it only if it hasn't
                // transformed since the ability was put on the stack (delayed triggers excepted).
                let since = f
                    .stack
                    .and_then(|s| self.state.object(s).map(|o| (s, o)))
                    .filter(|(s, o)| {
                        o.instance == crate::state::NO_INSTANCE
                            && self.state.stack_data(*s).is_some_and(|d| d.program.is_none())
                    })
                    .map(|(_, o)| o.timestamp);
                let e = live(self, x)
                    .into_iter()
                    .filter(|&o| {
                        let Some(obj) = self.state.object(o) else { return false };
                        let Some(back) = self.db.back_of(obj.card) else { return false }; // 701.27d
                        let other = if obj.transformed { obj.card } else { back };
                        let d = self.db.def(other);
                        obj.zone == Zone::Battlefield
                            && !obj.face_down // 712.12a
                            && !d.has_type(tcg_ir::CardType::Instant) // 701.27e
                            && !d.has_type(tcg_ir::CardType::Sorcery)
                            && (o != ctx.this || since.is_none_or(|t| obj.transformed_at <= t))
                    })
                    .map(|object| Event::Transform { object })
                    .collect();
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::TurnFace { objs, down } => (
                Cause::Effect,
                ev(self, objs)
                    .objects()
                    .into_iter()
                    .filter_map(|o| self.state.object(o).map(|x| (o, x.known_to)))
                    .map(|(object, known)| Event::TurnFace { object, down: *down, known })
                    .collect(),
                Capture::Moved,
            ),
            // 701.3d
            Verb::Unattach(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter_map(|o| self.state.object(o).and_then(|ob| ob.attached).map(|from| (o, from)))
                    .map(|(object, from)| Event::Unattach { object, from })
                    .collect(),
                Capture::Moved,
            ),
            // 303.4: an Aura that enchants players becomes attached to a player it can enchant.
            Verb::Attach { what, to } if matches!(ev(self, to), Value::Player(_)) => {
                let w = ev(self, what).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                let p = ev(self, to).players().first().copied();
                let e = match (w, p) {
                    (Some(object), Some(to)) => {
                        let card = self.state.object(object).map(|o| o.card);
                        let set = card.and_then(|c| self.enchant_players(c));
                        let ctx2 = Ctx { this: object, you: self.controller(object), it: None };
                        match set {
                            Some(set) if self.eval(ctx2, &[], &set).players().contains(&to) => {
                                vec![Event::AttachPlayer { object, to }]
                            }
                            _ => Vec::new(),
                        }
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::Attach { what, to } => {
                let w = ev(self, what).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                let t = ev(self, to).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                // 701.3b: an attachment that wouldn't be legal doesn't happen.
                let e = match (w, t) {
                    (Some(object), Some(to)) if object != to && self.attachment_legal(object, to) => {
                        let from = self.state.object(object).and_then(|o| o.attached);
                        vec![Event::Attach { object, to, from }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 607: exiled and linked to this object's other abilities.
            Verb::ExileLinked { objs, face_down } => {
                let mut e = Vec::new();
                for o in live(self, objs) {
                    e.push(mv(o, Zone::Exile, Place::Top, false, None));
                    // 406.3: face down in the same batch, known to those who knew it.
                    if *face_down {
                        let known = self.state.object(o).map_or(crate::ids::PlayerSet::EMPTY, |x| x.known_to);
                        e.push(Event::TurnFace { object: o, down: true, known });
                    }
                }
                (Cause::Exile, e, Capture::LinkedOnly(ctx.this))
            }
            Verb::Draw { who, n } => {
                let n = ev(self, n).int().max(0);
                let who = player(self, who);
                (
                    Cause::Effect,
                    who.map(|p| (0..n).map(|_| Event::Draw { player: p, card: None }).collect()).unwrap_or_default(),
                    Capture::Moved,
                )
            }
            Verb::Damage { source, amount, to, unpreventable } => {
                let amount = ev(self, amount).int().max(0) as u32;
                let src = ev(self, source).objects().first().copied();
                let to = match ev(self, to) {
                    Value::Object(o) if self.state.object(o).is_some() => Some(DamageTarget::Object(o)),
                    Value::Player(p) if self.state.player(p).lost.is_none() => Some(DamageTarget::Player(p)),
                    _ => None,
                };
                let e = match (src, to, amount) {
                    (Some(source), Some(to), 1..) => vec![Event::Damage {
                        source,
                        to,
                        amount,
                        combat: false,
                        deathtouch: self.chars(source).is_some_and(|c| c.has("deathtouch")),
                        wither: self.chars(source).is_some_and(|c| c.has("wither")),
                        infect: self.chars(source).is_some_and(|c| c.has("infect")),
                        unpreventable: *unpreventable,
                    }],
                    _ => Vec::new(), // 120.8: 0 damage isn't dealt
                };
                (Cause::Effect, e, Capture::Amount)
            }
            Verb::GainLife { who, n } => {
                let n = ev(self, n).int().max(0) as u32;
                (
                    Cause::Effect,
                    ev(self, who)
                        .players()
                        .into_iter()
                        .filter(|_| n > 0)
                        .map(|p| Event::LifeGain { player: p, amount: n })
                        .collect(),
                    Capture::Amount,
                )
            }
            Verb::LoseLife { who, n } => {
                let n = ev(self, n).int().max(0) as u32;
                (
                    Cause::Effect,
                    ev(self, who)
                        .players()
                        .into_iter()
                        .filter(|_| n > 0)
                        .map(|p| Event::LifeLoss { player: p, amount: n })
                        .collect(),
                    Capture::Amount,
                )
            }
            Verb::Shuffle(p) => (
                Cause::Effect,
                ev(self, p).players().into_iter().map(|player| Event::Shuffle { player }).collect(),
                Capture::Moved,
            ),
            Verb::Tap(x) => {
                (Cause::Effect, live(self, x).into_iter().map(|object| Event::Tap { object }).collect(), Capture::Moved)
            }
            // 701.19a
            Verb::RemoveDamage(x) => (
                Cause::Effect,
                live(self, x).into_iter().map(|object| Event::DamageRemoved { object }).collect(),
                Capture::Moved,
            ),
            // 610.3: exile until this leaves; if it already has, the exile doesn't happen.
            // 111.1
            Verb::CreateTokens { def, count, under, tapped, attacking, pt } => {
                let n = ev(self, count).int().max(0) as u32;
                let pt = pt.as_ref().map(|(p, t)| (ev(self, p).int() as i32, ev(self, t).int() as i32));
                // 508.4: attacking the defending player (only during combat).
                let attacking = (*attacking && self.state.combat().is_some()).then(|| self.defending_player());
                let card = self.db.token_id(def);
                let e = match (card, player(self, under), n) {
                    (Some(card), Some(controller), 1..) => vec![Event::CreateTokens {
                        card,
                        controller,
                        count: n,
                        tapped: *tapped,
                        attacking,
                        pt,
                        created: Vec::new(),
                    }],
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 114.1
            Verb::CreateEmblem { def, under } => {
                let e = match (self.db.token_id(def), player(self, under)) {
                    (Some(card), Some(controller)) => {
                        vec![Event::CreateEmblem { card, controller, created: Vec::new() }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 707.2, 111.10: tokens that are copies of an object: created from its card, the
            // copiable values (copy effects on it aren't followed yet: a copy of a copy is a copy
            // of the original card).
            Verb::CreateTokenCopy { of, count, under } => {
                let n = ev(self, count).int().max(0) as u32;
                let source = ev(self, of).objects().first().copied();
                let card = source
                    .and_then(|o| self.state.object(o).map(|x| x.card).or_else(|| self.state.lki(o).map(|l| l.card)));
                // 707.2: a token's own power and toughness are copiable values.
                let pt = source.and_then(|o| self.state.object(o)).and_then(|x| x.base_pt);
                let e = match (card, player(self, under), n) {
                    (Some(card), Some(controller), 1..) => {
                        vec![Event::CreateTokens {
                            card,
                            controller,
                            count: n,
                            tapped: false,
                            attacking: None,
                            pt,
                            created: Vec::new(),
                        }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.1
            Verb::PutCounters { objs, kind, n } => {
                let n = ev(self, n).int().max(0) as u32;
                let mut e: Vec<Event> = live(self, objs)
                    .into_iter()
                    .filter(|_| n > 0)
                    .map(|object| Event::PutCounters { object, kind: kind.clone(), amount: n })
                    .collect();
                if n > 0 {
                    e.extend(ev(self, objs).players().into_iter().map(|player| Event::PutPlayerCounters {
                        player,
                        kind: kind.clone(),
                        amount: n,
                    }));
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.34a: one more of each kind already there, on each permanent and player.
            Verb::AddCounterOfEachKind(targets) => {
                let mut e: Vec<Event> = Vec::new();
                for object in live(self, targets) {
                    let kinds: Vec<alloc::string::String> = self
                        .state
                        .object(object)
                        .map(|o| o.counters.iter().filter(|c| c.1 > 0).map(|c| c.0.clone()).collect())
                        .unwrap_or_default();
                    e.extend(kinds.into_iter().map(|kind| Event::PutCounters { object, kind, amount: 1 }));
                }
                for player in ev(self, targets).players() {
                    let kinds: Vec<alloc::string::String> =
                        self.state.player(player).counters.iter().filter(|c| c.1 > 0).map(|c| c.0.clone()).collect();
                    e.extend(kinds.into_iter().map(|kind| Event::PutPlayerCounters { player, kind, amount: 1 }));
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.10e: put as many more as it has.
            Verb::DoubleCounters { objs, kind } => {
                let e = live(self, objs)
                    .into_iter()
                    .filter_map(|object| {
                        let amount = self.counters_on(object, kind);
                        (amount > 0).then(|| Event::PutCounters { object, kind: kind.clone(), amount })
                    })
                    .collect();
                (Cause::Effect, e, Capture::Moved)
            }
            // 725.1: exile every object on the stack, remove creatures from combat, then skip to
            // the cleanup step.
            Verb::EndTurn => {
                let mut e: Vec<Event> = self
                    .state
                    .stack()
                    .iter()
                    .rev()
                    .map(|&o| match self.state.stack_data(o).and_then(|d| d.ability) {
                        Some(_) => Event::AbilityRemoved { object: o },
                        None => mv(o, Zone::Exile, Place::Top, false, None),
                    })
                    .collect();
                if self.state.combat().is_some() {
                    e.push(Event::CombatEnded);
                }
                e.push(Event::EndTurn);
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::ControlNextTurn(who) => (
                Cause::Effect,
                player(self, who)
                    .map(|p| Event::ControlPlayer { player: p, controller: ctx.you })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
            // 705
            Verb::FlipCoin(who) => (
                Cause::Effect,
                player(self, who).map(|p| Event::CoinFlip { player: p, won: None }).into_iter().collect(),
                Capture::Flip,
            ),
            Verb::CopySpell { spell, by } => {
                let spell = ev(self, spell).objects().into_iter().find(|&o| on(self, o, Zone::Stack));
                let controller = match by {
                    Some(p) => player(self, p).unwrap_or(ctx.you),
                    None => ctx.you,
                };
                (
                    Cause::Effect,
                    spell.map(|original| Event::CopySpell { original, controller, object: None }).into_iter().collect(),
                    Capture::Copied,
                )
            }
            // 115.7: every object target of the spell becomes this one.
            Verb::Retarget { spell, to } => {
                let spell = ev(self, spell).objects().into_iter().find(|&o| on(self, o, Zone::Stack));
                let to = ev(self, to).objects().first().copied();
                let mut e = Vec::new();
                if let (Some(s), Some(to)) = (spell, to) {
                    let targets = self.state.stack_data(s).map(|d| d.targets.clone()).unwrap_or_default();
                    let slots = self.spell_targets(s);
                    for (i, t) in targets.iter().enumerate() {
                        if matches!(t, Some(crate::protocol::TargetChoice::Object(_))) {
                            // The target and the binding the spell reads it from (as 707.10c).
                            let bind = slots.get(i).map_or(i as u16, |x| x.bind.0);
                            let target = crate::protocol::TargetChoice::Object(to);
                            e.push(Event::BecameTarget { object: s, slot: i as u16, target });
                            e.push(Event::Bound { object: s, slot: bind, value: Value::Object(to) });
                        }
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 500.11
            Verb::SkipNextCombat(who) => (
                Cause::Effect,
                player(self, who).map(|p| Event::SkipCombat { player: p }).into_iter().collect(),
                Capture::Moved,
            ),
            // 701.20a
            Verb::Reveal(x) => (
                Cause::Effect,
                vec![Event::Reveal { objects: live(self, x), to: crate::ids::PlayerSet::all(self.state.players()) }],
                Capture::Moved,
            ),
            Verb::LookAt { who, objs } => (
                Cause::Effect,
                player(self, who)
                    .map(|p| Event::Reveal { objects: live(self, objs), to: crate::ids::PlayerSet::only(p) })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
            // Play it without paying its mana cost: a land is played (305.1, 305.2: only with a land
            // play left on your turn), anything else is cast now (601.2b).
            Verb::PlayFree(x) => {
                let card = ev(self, x).objects().first().copied().filter(|&o| self.state.object(o).is_some())?;
                let land = self.chars(card).is_some_and(|c| c.is(tcg_ir::CardType::Land));
                if land {
                    let st = &self.state;
                    let ok = st.active() == ctx.you && st.player(ctx.you).lands_played < 1;
                    let e = if ok {
                        vec![Event::Move {
                            object: card,
                            card: None,
                            from: Zone::Battlefield,
                            to: Zone::Battlefield,
                            position: Position::Top,
                            tapped: false,
                            controller: Some(ctx.you),
                            new: None,
                        }]
                    } else {
                        Vec::new()
                    };
                    (Cause::PlayLand, e, Capture::Moved)
                } else {
                    let cast = self.begin_cast_free(ctx.you, card);
                    return Some(Next::Call(Frame::Program(f.clone()), cast));
                }
            }
            Verb::PhaseOut(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Battlefield))
                    .map(|object| Event::PhaseOut { object })
                    .collect(),
                Capture::Moved,
            ),
            Verb::ExileUntil(x) => {
                let here = self.state.object(ctx.this).is_some_and(|o| o.zone == Zone::Battlefield);
                let objs = if here { live(self, x) } else { Vec::new() };
                (
                    Cause::Exile,
                    objs.into_iter().map(|o| mv(o, Zone::Exile, Place::Top, false, None)).collect(),
                    Capture::Link(ctx.this),
                )
            }
            Verb::RemoveFromCombat(x) => (
                Cause::Effect,
                live(self, x).into_iter().map(|object| Event::RemovedFromCombat { object }).collect(),
                Capture::Moved,
            ),
            Verb::Untap(x) => (
                Cause::Effect,
                live(self, x).into_iter().map(|object| Event::Untap { object }).collect(),
                Capture::Moved,
            ),
            Verb::AddMana { who, mana, times, only } => {
                let p = player(self, who)?;
                let k = times.as_ref().map_or(1, |t| ev(self, t).int().max(0) as u32);
                match mana {
                    ManaSpec::Exactly(c) => {
                        let e = c.colored.iter().enumerate().filter(|(_, n)| **n > 0).map(|(i, n)| Event::AddMana {
                            player: p,
                            color: i as u8,
                            amount: *n * k,
                        });
                        let mut e: Vec<Event> = e.filter(|x| !matches!(x, Event::AddMana { amount: 0, .. })).collect();
                        if c.generic > 0 && k > 0 {
                            e.push(Event::AddMana { player: p, color: 5, amount: c.generic * k });
                        }
                        // 106.6: restricted mana.
                        if let Some(only) = only {
                            let r = crate::state::Restriction { only: only.clone(), this: ctx.this, you: ctx.you };
                            e = e
                                .into_iter()
                                .map(|x| match x {
                                    Event::AddMana { player, color, amount } => {
                                        Event::AddRestrictedMana { player, color, amount, only: r.clone() }
                                    }
                                    x => x,
                                })
                                .collect();
                        }
                        (f.mana_cause.unwrap_or(Cause::Effect), e, Capture::Moved)
                    }
                    ManaSpec::OneOf(colors) => {
                        f.wait = Some(Wait::Color { who: p, colors: colors.clone() });
                        return Some(self.ask_wait(f));
                    }
                }
            }
        };
        if let Some(buf) = f.together.last_mut() {
            buf.extend(events);
            return None;
        }
        if events.is_empty() {
            if let Some(b) = capture {
                f.env[b as usize] =
                    if matches!(kind, Capture::Amount) { Value::Int(0) } else { Value::Objects(Vec::new()) };
            }
            return None;
        }
        // A link is recorded after the move even when nothing binds the result.
        let bind = capture.or(matches!(kind, Capture::Link(_) | Capture::LinkedOnly(_)).then_some(u16::MAX));
        if let Some(b) = bind {
            f.wait = Some(Wait::Child { bind: b, kind, log_from: self.state.log().len() });
        }
        Some(Next::Call(Frame::Program(f.clone()), f.propose(cause, events)))
    }

    /// A response to a decision a program asked.
    pub(crate) fn handle_program(&mut self, mut f: Box<ProgFrame>, r: Response) -> Next {
        match (f.wait.take(), r) {
            (Some(Wait::Choose { bind, from, mut chosen, remaining, can_stop, by, one }), Response::Object(o)) => {
                chosen.push(o);
                let left = from.iter().filter(|x| !chosen.contains(x)).count();
                if remaining > 1 && left > 0 {
                    f.wait = Some(Wait::Choose { bind, from, chosen, remaining: remaining - 1, can_stop, by, one });
                    return self.ask_wait(&mut f);
                }
                f.env[bind as usize] = if one { Value::Object(o) } else { Value::Objects(chosen) };
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Choose { bind, chosen, one, .. }), Response::Done) => {
                f.env[bind as usize] = if one {
                    chosen.first().map_or(Value::None, |&o| Value::Object(o))
                } else {
                    Value::Objects(chosen)
                };
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::May { at, capture }), Response::Bool(yes)) => {
                if let Some(b) = capture {
                    f.env[b as usize] = Value::Bool(yes);
                }
                if yes {
                    f.work.push(Work::Block { path: at, next: 0 });
                }
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::PayAsk { at, capture }), Response::Bool(yes)) => {
                if !yes {
                    if let Some(b) = capture {
                        f.env[b as usize] = Value::Bool(false);
                    }
                    return Next::Keep(Frame::Program(f));
                }
                let ctx = f.ctx;
                let p = prog_of(self, &f.prog);
                let parent = &at[..at.len() - 1];
                let Stmt::Pay { by, .. } = unwrap_as(&block_at(p, parent)[at.last().expect("path").0 as usize]) else {
                    unreachable!()
                };
                let by = by.clone();
                let env = f.env.clone();
                let by = self.eval(ctx, &env, &by).players().first().copied().unwrap_or(ctx.you);
                self.start_pay(&mut f, at, capture, by)
            }
            (Some(Wait::Player { bind }), Response::Player(p)) => {
                f.env[bind as usize] = Value::Player(p);
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::NewTarget { spell, slot, by }), Response::Target(t)) => {
                f.wait = Some(Wait::NewTarget { spell, slot: slot + 1, by });
                let current =
                    self.state.stack_data(spell).and_then(|d| d.targets.get(slot as usize).copied().flatten());
                if current == Some(t) {
                    return Next::Keep(Frame::Program(f));
                }
                let bind = self.spell_targets(spell).get(slot as usize).map_or(slot, |x| x.bind.0);
                let v = match t {
                    crate::protocol::TargetChoice::Object(o) => Value::Object(o),
                    crate::protocol::TargetChoice::Player(p) => Value::Player(p),
                };
                let events = vec![
                    Event::BecameTarget { object: spell, slot, target: t },
                    Event::Bound { object: spell, slot: bind, value: v },
                ];
                let child = f.propose(Cause::Effect, events);
                Next::Call(Frame::Program(f), child)
            }
            (Some(Wait::Number { bind }), Response::Number(n)) => {
                f.env[bind as usize] = Value::Int(i64::from(n));
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Value { bind, domain, cards, .. }), Response::Number(n)) => {
                // A card name is stored as its card id.
                let v =
                    if domain == tcg_ir::ValueDomain::CardName { cards.get(n as usize).map_or(0, |c| c.0) } else { n };
                f.env[bind as usize] = Value::Int(i64::from(v));
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Color { who, colors }), Response::Number(i)) => {
                let color = colors[i as usize];
                let e = Event::AddMana { player: who, color, amount: 1 };
                if let Some(buf) = f.together.last_mut() {
                    buf.push(e);
                    return Next::Keep(Frame::Program(f));
                }
                let child = f.propose(f.mana_cause.unwrap_or(Cause::Effect), vec![e]);
                Next::Call(Frame::Program(f), child)
            }
            (w, r) => unreachable!("program response {r:?} while waiting for {w:?}"),
        }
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
    }
}

/// 115.4 targets: the candidates of a target set, players included for "any target".
pub(crate) fn target_candidates(g: &Game, ctx: Ctx, env: &[Value], from: &Expr) -> Vec<crate::protocol::TargetChoice> {
    use crate::protocol::TargetChoice;
    let mut out = Vec::new();
    match from {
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
    let source = g.chars(ctx.this);
    out.retain(|t| match t {
        TargetChoice::Object(o) => g.legal_mods(crate::chars::Subject::Object(*o)).iter().all(|(m, mctx)| match m {
            tcg_ir::Mod::Hexproof => g.chars(*o).is_none_or(|c| c.controller == ctx.you),
            tcg_ir::Mod::Protection(p) | tcg_ir::Mod::CantBeTargetedBy(p) => {
                source.is_none() || !g.matches(*mctx, &[], ctx.this, p)
            }
            _ => true,
        }),
        _ => true,
    });
    // 702.16j: a player with protection from everything can't be targeted; 702.11c: a player
    // with hexproof can't be targeted by their opponents' spells and abilities.
    out.retain(|t| match t {
        TargetChoice::Player(p) => {
            !g.protected(*p)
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

impl Game {
    /// The target slots of a spell on the stack (its program's header).
    pub(crate) fn spell_targets(&self, spell: ObjectId) -> Vec<tcg_ir::Target> {
        let Some(o) = self.state.object(spell) else { return Vec::new() };
        let Some(header) = self.db.def(o.card).abilities.iter().find_map(|a| match a {
            Ability::Spell(p) => Some(&p.header),
            _ => None,
        }) else {
            return Vec::new();
        };
        // 700.2: the chosen mode's targets only, indexed as when it was cast.
        let mode = header
            .mode
            .and_then(|b| self.state.stack_data(spell).and_then(|d| d.env.get(b.0 as usize).cloned()))
            .map(|v| v.int() as u32);
        header.targets.iter().filter(|t| crate::cast::mode_applies(t.mode, mode, header.modes_any)).cloned().collect()
    }

    /// 115.7: ask for the next slot's new target, or go on when all slots are done.
    fn ask_new_target(&self, f: &mut Box<ProgFrame>) -> Option<Next> {
        let Some(Wait::NewTarget { spell, slot, by }) = f.wait.clone() else { return None };
        let slots = self.spell_targets(spell);
        let Some(t) = slots.get(slot as usize) else {
            f.wait = None;
            return None;
        };
        let Some(o) = self.state.object(spell).filter(|o| o.zone == Zone::Stack) else {
            f.wait = None;
            return None;
        };
        let data = self.state.stack_data(spell).cloned().unwrap_or_default();
        let sctx = Ctx { this: spell, you: o.controller, it: None };
        let mut among = target_candidates(self, sctx, &data.env, &t.from);
        if let Some(cur) = data.targets.get(slot as usize).copied().flatten()
            && !among.contains(&cur)
        {
            among.push(cur);
        }
        if among.is_empty() {
            f.wait = None;
            return None;
        }
        Some(Next::Ask(Frame::Program(f.clone()), by, DecisionKind::ChooseTarget { slot, among, can_stop: false }))
    }
}

/// 122.1: the counters of `kind` in a counter list; `any` counts every kind.
fn count_kind(counters: &[(alloc::string::String, u32)], kind: &str) -> u32 {
    counters.iter().filter(|(k, _)| kind == "any" || k == kind).map(|(_, n)| *n).sum()
}

/// A type predicate on a card definition (card names, 201.3): types, supertypes, subtypes and
/// their combinations; anything else doesn't match.
fn def_matches(d: &tcg_ir::CardDef, p: &Pred) -> bool {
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

impl Game {
    /// 611.2c: a resolving effect's grant arguments, evaluated for each affected object now.
    fn grant_args_now(
        &self,
        ctx: Ctx,
        env: &[Value],
        rules: &[tcg_ir::Rule],
        sets: &[Vec<ObjectId>],
    ) -> Vec<(u32, u32, ObjectId, Vec<Value>)> {
        let mut out = Vec::new();
        for (ri, r) in rules.iter().enumerate() {
            let tcg_ir::Rule::Affect { mods, .. } = r else { continue };
            for (mi, m) in mods.iter().enumerate() {
                let es: &[Expr] = match m {
                    tcg_ir::Mod::AddAbility(a) => match a.as_ref() {
                        tcg_ir::Ability::Keyword(_, es) => es,
                        _ => continue,
                    },
                    tcg_ir::Mod::Grant { args, .. } => args,
                    _ => continue,
                };
                if es.is_empty() {
                    continue;
                }
                for &o in sets.get(ri).map_or(&[][..], |v| v.as_slice()) {
                    let c = Ctx { it: Some(o), ..ctx };
                    out.push((ri as u32, mi as u32, o, es.iter().map(|e| self.eval(c, env, e)).collect()));
                }
            }
        }
        out
    }
}

/// A constant expression's value (a printed keyword's arguments); anything else is None.
pub(crate) fn constant(e: &Expr) -> Value {
    match e {
        Expr::Int(n) => Value::Int(*n),
        Expr::Mana(m) => Value::Mana(*m),
        _ => Value::None,
    }
}
