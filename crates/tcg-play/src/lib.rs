//! A play session for the simulator (`web/`): one human plays both players through the public
//! protocol, following the rules like any host would. Everything here is host-side:
//! - readable labels for every legal response and decision;
//! - helpers that only answer decisions the way a player could (pass until something happens,
//!   pay with available mana, a random agent);
//! - a replay file: the seed, both decks and each answer as its index into `legal()` (canonical
//!   order, v0.5 B.5), so a bug seen in the UI can be replayed exactly (`tcg replay FILE`).
//!
//! The interface is text commands answered with JSON, so the same session runs natively and as a
//! dependency-free wasm module (`wasm` below).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;

use tcg_base::Pcg64;
use tcg_ir::{CardDef, CardType};
use tcg_kernel::*;

pub mod trace;

/// A pool of cards with what the UI shows about them.
pub struct Pool {
    pub db: Arc<CardDb>,
    /// By card name: Oracle text and image URL.
    text: BTreeMap<String, String>,
    image: BTreeMap<String, String>,
    /// A double-faced card's other face, both ways (for "transforms into").
    faces: BTreeMap<String, String>,
}

impl Pool {
    /// Build from a bundle written by `tcg bundle`: `%%PRELUDE`, `%%CARD`, `%%RAW` and `%%IMAGES`
    /// sections.
    pub fn from_bundle(bundle: &str) -> Result<Pool, String> {
        let mut prelude = String::new();
        let mut cards: Vec<String> = Vec::new();
        let mut raws: Vec<String> = Vec::new();
        let mut images = String::new();
        let mut cur: Option<(&str, String)> = None;
        let flush = |cur: &mut Option<(&str, String)>,
                     prelude: &mut String,
                     cards: &mut Vec<String>,
                     raws: &mut Vec<String>,
                     images: &mut String| {
            if let Some((k, t)) = cur.take() {
                match k {
                    "PRELUDE" => *prelude = t,
                    "CARD" => cards.push(t),
                    "RAW" => raws.push(t),
                    _ => *images = t,
                }
            }
        };
        for line in bundle.lines() {
            if let Some(k) = line.strip_prefix("%%") {
                flush(&mut cur, &mut prelude, &mut cards, &mut raws, &mut images);
                let k = match k.trim() {
                    "PRELUDE" => "PRELUDE",
                    "CARD" => "CARD",
                    "RAW" => "RAW",
                    _ => "IMAGES",
                };
                cur = Some((k, String::new()));
            } else if let Some((_, t)) = cur.as_mut() {
                t.push_str(line);
                t.push('\n');
            }
        }
        flush(&mut cur, &mut prelude, &mut cards, &mut raws, &mut images);
        let p = tcg_lang::load_prelude(&prelude).map_err(|e| format!("prelude: {e:?}"))?;
        let keywords = p.keywords().map_err(|e| format!("keywords: {e:?}"))?;
        let mut defs: Vec<CardDef> = Vec::new();
        let mut text = BTreeMap::new();
        for r in &raws {
            if let Ok(d) = tcg_harness::parse_raw(r) {
                defs.push(d);
            }
            let name = r.lines().find_map(|l| l.strip_prefix("name: ")).unwrap_or("").to_string();
            let oracle: Vec<&str> = r
                .lines()
                .skip_while(|l| !l.starts_with("oracle_text:"))
                .skip(1)
                .take_while(|l| l.starts_with("  "))
                .map(str::trim)
                .collect();
            text.insert(name, oracle.join("\n"));
        }
        for c in &cards {
            defs.extend(tcg_lang::compile_source(c, &p).map_err(|e| format!("card: {e:?}"))?);
        }
        defs.sort_by(|a, b| a.name.cmp(&b.name));
        defs.dedup_by(|a, b| a.name == b.name);
        let mut image = BTreeMap::new();
        let mut faces = BTreeMap::new();
        for l in images.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() >= 3 {
                image.insert(f[1].to_string(), f[2].to_string());
                // A double-faced card's faces, by their own names: Scryfall serves the back face
                // at the same path under `back/`.
                if let Some((front, back)) = f[1].split_once(" // ") {
                    image.insert(front.to_string(), f[2].to_string());
                    image.insert(back.to_string(), f[2].replacen("/front/", "/back/", 1));
                    faces.insert(front.to_string(), back.to_string());
                    faces.insert(back.to_string(), front.to_string());
                }
            }
        }
        let db = CardDb::with_keywords(defs, keywords).map_err(|e| format!("{e:?}"))?;
        Ok(Pool { db: Arc::new(db), text, image, faces })
    }

    /// Playable cards (the capability gate), by name.
    pub fn playable(&self) -> Vec<CardId> {
        (0..self.db.len())
            .map(CardId)
            .filter(|&c| self.db.support(c).is_some_and(|s| s.is_ok()) && !self.db.is_generated(c))
            .collect()
    }

    fn find(&self, name: &str) -> Option<CardId> {
        self.db.find(name).filter(|&c| self.db.support(c).is_some_and(|s| s.is_ok()) && !self.db.is_generated(c))
    }
}

/// A deck list: lines of `N Name` (or `Name`); `#` comments.
pub fn parse_deck(pool: &Pool, text: &str) -> Result<Vec<CardId>, String> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (n, name) = match line.split_once(' ') {
            Some((n, rest)) if n.parse::<u32>().is_ok() => (n.parse::<u32>().unwrap(), rest.trim()),
            _ => (1, line),
        };
        let id = pool.find(name).ok_or_else(|| format!("not a playable card: {name}"))?;
        out.extend((0..n).map(|_| id));
    }
    if out.is_empty() {
        return Err("empty deck".into());
    }
    Ok(out)
}

fn deck_text(pool: &Pool, deck: &[CardId]) -> String {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for &c in deck {
        *counts.entry(pool.db.get(c).expect("card").name.clone()).or_default() += 1;
    }
    counts.iter().map(|(n, k)| format!("{k} {n}")).collect::<Vec<_>>().join("\n")
}

/// One answer in the decision tree. Answering differently after a rewind makes a branch; every
/// node stays reachable (P4: a node is its path of answers from the start).
struct Node {
    parent: usize,
    answer: u32,
    label: String,
    /// Answered by the person (not auto-pass, auto-pay or the agent).
    human: bool,
    turn: u32,
    decider: u8,
    /// The child last visited, for redo.
    last_child: Option<usize>,
    children: Vec<usize>,
}

/// A snapshot every this many answers along a path (P3: a snapshot is a clone), so a jump
/// replays at most this many answers.
const SNAPSHOT_EVERY: usize = 32;

/// One game in progress, with what's needed to replay it.
pub struct Session {
    pub pool: Pool,
    game: Option<Game>,
    seed: u64,
    decks: [String; 2],
    /// The answers on the current path (the replay).
    answers: Vec<u32>,
    /// The decision tree (node 0 is the start), the current path of node ids (`path[k]` is the
    /// node after `k` answers), and snapshots by node id.
    nodes: Vec<Node>,
    path: Vec<usize>,
    snapshots: BTreeMap<usize, Game>,
    /// Whether the answer being made comes from the person (set by the `respond` command).
    human: bool,
    names: BTreeMap<ObjectId, String>,
    /// Who controlled each object when last seen (for "Player 2 casts …" after it moved on).
    controllers: BTreeMap<ObjectId, PlayerId>,
    /// Events before this index are not "recent" (the page marks before each answer).
    mark: usize,
    agent: Pcg64,
}

/// A greyed-out card's reason, for the player.
fn unplayable_text(u: Unplayable) -> &'static str {
    match u {
        Unplayable::Unsupported => "The engine can't play this card yet",
        Unplayable::Land => "Lands are played, not cast",
        Unplayable::SorceryTiming => "Only in your own main phase (sorcery speed)",
        Unplayable::StackNotEmpty => "Only while the stack is empty (sorcery speed)",
        Unplayable::CantCast => "An effect stops you from casting it",
        Unplayable::NoTargets => "No legal target for it",
        Unplayable::CantPay => "You can't pay its cost",
        Unplayable::LandPlayed => "You already played a land this turn",
        Unplayable::NotYourTurn => "Lands are played only on your turn",
        Unplayable::NotMainPhase => "Lands are played only in your main phase",
        Unplayable::LandStackNotEmpty => "Lands are played only while the stack is empty",
    }
}

/// `{X}{2}{G}{G}`.
fn mana_text(m: &tcg_ir::ManaCost) -> String {
    let mut s = "{X}".repeat(m.x as usize);
    if m.generic > 0 || m.mana_value() == 0 {
        s.push_str(&format!("{{{}}}", m.generic));
    }
    for (k, n) in m.colored.iter().enumerate() {
        s.push_str(&format!("{{{}}}", "WUBRG".chars().nth(k).unwrap_or('C')).repeat(*n as usize));
    }
    for (k, n) in m.phyrexian.iter().enumerate() {
        s.push_str(&format!("{{{}/P}}", "WUBRG".chars().nth(k).unwrap_or('C')).repeat(*n as usize));
    }
    s
}

/// A cost component in words ("Pay 2 life", "Sacrifice 1"). The objects it may use are chosen
/// next, from the options the engine offers.
fn part_text(p: &tcg_ir::CostPart) -> String {
    use tcg_ir::CostPart::*;
    let n = |count: u32, what: &str| format!("{count} {what}{}", plural(count));
    match p {
        Tap => "{T}: tap it".into(),
        // 107.4f
        Phyrexian(c) => format!("Pay 2 life for {{{}/P}}", "WUBRG".chars().nth(*c as usize).unwrap_or('C')),
        Sacrifice { count, .. } => format!("Sacrifice {}", n(*count, "permanent")),
        Discard { count, .. } => format!("Discard {}", n(*count, "card")),
        ExileFrom { count, .. } => format!("Exile {}", n(*count, "card")),
        ExileX { .. } => "Exile X cards".into(),
        PayLife(k) => format!("Pay {k} life"),
        Loyalty(k) if *k >= 0 => format!("Put {k} loyalty counter{} on it", plural(*k as u32)),
        Loyalty(k) => format!("Remove {} loyalty counter{} from it", -k, plural(k.unsigned_abs())),
        RemoveCounters { kind, n: k } => format!("Remove {k} {kind} counter{}", plural(*k)),
        Mill(k) => format!("Mill {}", n(*k, "card")),
        TapUntapped { count, .. } => format!("Tap {} untapped permanent{}", count, plural(*count)),
        other => {
            let d = format!("{other:?}");
            d.split([' ', '{', '(']).next().unwrap_or("Pay").to_string()
        }
    }
}

/// A whole cost: mana, then the other components ("{6}{B}", "{0}, sacrifice 1 permanent").
fn cost_text(c: &tcg_ir::Cost) -> String {
    let mut out: Vec<String> = c.mana.as_ref().map(mana_text).into_iter().collect();
    out.extend(c.parts.iter().map(|p| {
        let t = part_text(p);
        let mut ch = t.chars();
        ch.next().map_or(t.clone(), |f| f.to_lowercase().collect::<String>() + ch.as_str())
    }));
    if out.is_empty() { "nothing".into() } else { out.join(", ") }
}

fn plural(n: u32) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// "Forest, Forest, Mountain" → "2 Forest, Mountain".
fn fold_names(names: &[String]) -> String {
    let mut out: Vec<(String, u32)> = Vec::new();
    for n in names {
        match out.iter_mut().find(|x| &x.0 == n) {
            Some(x) => x.1 += 1,
            None => out.push((n.clone(), 1)),
        }
    }
    out.iter().map(|(n, k)| if *k == 1 { n.clone() } else { format!("{k} {n}") }).collect::<Vec<_>>().join(", ")
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn oid(o: ObjectId) -> String {
    let s = format!("{o:?}");
    s.chars().filter(|c| c.is_ascii_digit() || *c == ',').collect::<String>().replace(',', ".")
}

const COLORS: [&str; 6] = ["W", "U", "B", "R", "G", "C"];

impl Session {
    pub fn new(pool: Pool) -> Session {
        trace::watch();
        Session {
            pool,
            game: None,
            seed: 0,
            decks: [String::new(), String::new()],
            answers: Vec::new(),
            nodes: Vec::new(),
            path: Vec::new(),
            snapshots: BTreeMap::new(),
            human: false,
            names: BTreeMap::new(),
            controllers: BTreeMap::new(),
            mark: 0,
            agent: Pcg64::new(1, 7),
        }
    }

    /// Handle one text command; the answer is JSON.
    pub fn command(&mut self, cmd: &str) -> String {
        trace::COMMAND.bump();
        trace::doing(|| format!("command {}", cmd.lines().next().unwrap_or("").chars().take(60).collect::<String>()));
        let (head, rest) = cmd.split_once(|c: char| c.is_whitespace()).unwrap_or((cmd, ""));
        let r = match head {
            "pool" => Ok(self.pool_json()),
            "random-deck" => Ok(self.random_deck(rest.trim().parse().unwrap_or(1))),
            "new" => self.new_game(rest),
            "state" => self.state(rest.trim()),
            "mark" => {
                self.mark = self.game.as_ref().map_or(0, |g| g.events(Audience::Omniscient).len());
                Ok("{\"ok\":true}".into())
            }
            "respond" => match rest.split_whitespace().next().unwrap_or("").parse::<u32>() {
                Ok(i) => {
                    self.human = true;
                    let r = self.respond(i);
                    self.human = false;
                    r.and_then(|_| self.state(cmd_view(rest)))
                }
                Err(_) => Err("respond N".into()),
            },
            "undo" => self.undo().and_then(|_| self.state(rest.trim())),
            "redo" => self.redo().and_then(|_| self.state(rest.trim())),
            "jump" => {
                let mut f = rest.split_whitespace();
                match f.next().and_then(|x| x.parse::<usize>().ok()) {
                    Some(n) => self.jump(n).and_then(|_| self.state(f.next().unwrap_or(""))),
                    None => Err("jump NODE".into()),
                }
            }
            // Just before answer N was made (to change it); redo replays it.
            "before" => {
                let mut f = rest.split_whitespace();
                match f.next().and_then(|x| x.parse::<usize>().ok()).filter(|&n| n > 0 && n < self.nodes.len()) {
                    Some(n) => {
                        let parent = self.nodes[n].parent;
                        self.jump(parent).and_then(|_| {
                            self.nodes[parent].last_child = Some(n);
                            self.state(f.next().unwrap_or(""))
                        })
                    }
                    None => Err("before NODE".into()),
                }
            }
            "tree" => Ok(self.tree_json()),
            // The current path, root first: [node, turn, decider, human, label] per answer.
            "path" => Ok(self.path_json()),
            "debug" => self.debug_json(),
            "inspect" => self.inspect(rest.trim()),
            "pass-step" => self.pass_until(false).and_then(|_| self.state("")),
            "pass-turn" => self.pass_until(true).and_then(|_| self.state("")),
            "auto-pay" => self.auto_pay().and_then(|_| self.state("")),
            // `auto PAY PASS` (1/0 each): pay pending costs, and pass priority while the player can
            // do nothing but pass or activate mana abilities.
            "auto" => {
                // `auto PAY PASS [STEP,STEP…]`: extra stops by step name (`Upkeep`, `End`, …).
                let mut f = rest.split_whitespace();
                let pay = f.next().is_none_or(|x| x == "1");
                let pass = f.next().is_none_or(|x| x == "1");
                let stops: Vec<Step> = f
                    .next()
                    .unwrap_or("")
                    .split(',')
                    .filter_map(|n| Step::TURN.iter().copied().find(|s| format!("{s:?}") == n))
                    .collect();
                self.auto(pay, pass, &stops).and_then(|_| self.state(""))
            }
            "agent" => {
                let n: u32 = rest.trim().parse().unwrap_or(1);
                self.agent_moves(n).and_then(|_| self.state(""))
            }
            "replay" => Ok(format!("{{\"replay\":{}}}", esc(&self.replay_text()))),
            "load-replay" => self.load_replay(rest).and_then(|_| self.state("")),
            _ => Err(format!("unknown command {head}")),
        };
        r.unwrap_or_else(|e| format!("{{\"error\":{}}}", esc(&e)))
    }

    fn game(&self) -> Result<&Game, String> {
        self.game.as_ref().ok_or_else(|| "no game: start one".into())
    }

    fn pool_json(&self) -> String {
        let mut o = String::from("{\"cards\":[");
        for (i, c) in self.pool.playable().iter().enumerate() {
            let d = self.pool.db.get(*c).expect("card");
            if i > 0 {
                o.push(',');
            }
            // For the deck builder: mana cost, mana value, colors (W U B R G), type line.
            let cost = d.mana_cost.as_ref().map_or(String::new(), mana_text);
            let colors: String = (0..5)
                .filter(|&k| {
                    d.colors.contains(&(k as u8)) || d.mana_cost.is_some_and(|m| m.colored[k] > 0 || m.phyrexian[k] > 0)
                })
                .map(|k| "WUBRG".chars().nth(k).unwrap_or('C'))
                .collect();
            let types = [
                d.supertypes.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>().join(" "),
                d.types.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>().join(" "),
            ]
            .join(" ")
            .trim()
            .to_string();
            let _ = write!(
                o,
                "{{\"name\":{},\"img\":{},\"text\":{},\"land\":{},\"cost\":{},\"mv\":{},\"colors\":{},\"types\":{},\"subtypes\":{},\"pt\":{}}}",
                esc(&d.name),
                esc(self.pool.image.get(&d.name).map_or("", String::as_str)),
                esc(self.pool.text.get(&d.name).map_or("", String::as_str)),
                d.has_type(CardType::Land),
                esc(&cost),
                d.mana_cost.map_or(0, |m| m.mana_value()),
                esc(&colors),
                esc(&types),
                esc(&d.subtypes.join(" ")),
                match (d.power, d.toughness) {
                    (Some(p), Some(t)) => esc(&format!("{p}/{t}")),
                    _ => "null".into(),
                }
            );
        }
        o.push_str("]}");
        o
    }

    fn random_deck(&self, seed: u64) -> String {
        let s = tcg_harness::random_setup(&self.pool.db, seed, Limits::default());
        format!("{{\"deck\":{}}}", esc(&deck_text(&self.pool, &s.players[0].deck)))
    }

    /// `new SEED` then a line `---` between the two deck lists.
    fn new_game(&mut self, rest: &str) -> Result<String, String> {
        let (seed, decks) = rest.split_once('\n').ok_or("new SEED\\nDECK0\\n---\\nDECK1")?;
        let seed: u64 = seed.trim().parse().map_err(|_| "seed must be a number")?;
        let (d0, d1) = decks.split_once("\n---\n").ok_or("two deck lists separated by ---")?;
        self.start(seed, d0, d1)?;
        self.state("")
    }

    fn start(&mut self, seed: u64, d0: &str, d1: &str) -> Result<(), String> {
        let decks = [parse_deck(&self.pool, d0)?, parse_deck(&self.pool, d1)?];
        let setup = Setup {
            players: decks.iter().map(|d| PlayerSetup::deck(d.clone())).collect(),
            seed,
            limits: Limits::default(),
        };
        let g = Game::new(self.pool.db.clone(), setup).map_err(|e| format!("{e:?}"))?;
        self.game = Some(g);
        self.seed = seed;
        self.decks = [d0.to_string(), d1.to_string()];
        self.answers.clear();
        self.nodes = vec![Node {
            parent: 0,
            answer: 0,
            label: "Start".into(),
            human: true,
            turn: 0,
            decider: 0,
            last_child: None,
            children: Vec::new(),
        }];
        self.path = vec![0];
        self.snapshots.clear();
        self.snapshots.insert(0, g_snapshot(&self.game));
        self.names.clear();
        self.controllers.clear();
        self.agent = Pcg64::new(u128::from(seed), 7);
        self.remember_names();
        Ok(())
    }

    fn respond(&mut self, i: u32) -> Result<(), String> {
        let g = self.game.as_ref().ok_or("no game")?;
        let Some(p) = g.pending().cloned() else { return Err("the game is over".into()) };
        let mut legal = Vec::new();
        g.legal(&mut legal);
        let r = legal.get(i as usize).cloned().ok_or("no such response")?;
        let label = self.label(g, &p.kind, &r);
        let turn = g.turn_number();
        self.apply(i)?;
        // The tree: an existing child with the same answer, or a new branch.
        let cur = *self.path.last().expect("root");
        let child = match self.nodes[cur].children.iter().copied().find(|&c| self.nodes[c].answer == i) {
            Some(c) => c,
            None => {
                self.nodes.push(Node {
                    parent: cur,
                    answer: i,
                    label,
                    human: self.human,
                    turn,
                    decider: p.decider.0,
                    last_child: None,
                    children: Vec::new(),
                });
                let c = self.nodes.len() - 1;
                self.nodes[cur].children.push(c);
                c
            }
        };
        self.nodes[child].human |= self.human;
        self.nodes[cur].last_child = Some(child);
        self.path.push(child);
        if self.answers.len().is_multiple_of(SNAPSHOT_EVERY) && !self.snapshots.contains_key(&child) {
            self.snapshots.insert(child, g_snapshot(&self.game));
        }
        Ok(())
    }

    /// Apply one answer to the game (no bookkeeping beyond the replay path and names).
    fn apply(&mut self, i: u32) -> Result<(), String> {
        let g = self.game.as_mut().ok_or("no game")?;
        let Some(p) = g.pending().cloned() else { return Err("the game is over".into()) };
        let mut legal = Vec::new();
        g.legal(&mut legal);
        let r = legal.get(i as usize).cloned().ok_or("no such response")?;
        g.respond(p.id, r).map_err(|e| format!("{e:?}"))?;
        self.answers.push(i);
        self.remember_names();
        Ok(())
    }

    /// Go to any node of the tree: restore the nearest snapshot on its path and replay from there.
    fn jump(&mut self, node: usize) -> Result<(), String> {
        if node >= self.nodes.len() {
            return Err("no such node".into());
        }
        let mut path = vec![node];
        while let Some(&n) = path.last() {
            if n == 0 {
                break;
            }
            path.push(self.nodes[n].parent);
        }
        path.reverse();
        let k = (0..path.len()).rev().find(|&k| self.snapshots.contains_key(&path[k])).expect("the root has one");
        self.game = Some(self.snapshots[&path[k]].clone());
        self.answers = path[1..=k].iter().map(|&n| self.nodes[n].answer).collect();
        for &n in &path[k + 1..] {
            self.apply(self.nodes[n].answer)?;
        }
        for w in path.windows(2) {
            self.nodes[w[0]].last_child = Some(w[1]);
        }
        self.path = path;
        Ok(())
    }

    /// Back to just before the last answer the person made.
    fn undo(&mut self) -> Result<(), String> {
        let Some(&h) = self.path[1..].iter().rev().find(|&&n| self.nodes[n].human) else {
            return Err("nothing to undo".into());
        };
        self.jump(self.nodes[h].parent)
    }

    /// Forward along the last visited branch: the next answer the person made and what auto-pass
    /// did after it.
    fn redo(&mut self) -> Result<(), String> {
        let cur = *self.path.last().expect("root");
        let Some(mut n) = self.nodes[cur].last_child else { return Err("nothing to redo".into()) };
        while let Some(c) = self.nodes[n].last_child {
            if self.nodes[c].human {
                break;
            }
            n = c;
        }
        self.jump(n)
    }

    /// The engine panel: the continuation stack (top first), the events since the mark grouped
    /// by batch with their envelopes (id, lineage, cause; v0.5 §5.3.3), and the state hash.
    /// Omniscient by design: it is a debugger.
    fn debug_json(&self) -> Result<String, String> {
        let g = self.game()?;
        let short = |t: &str, n: usize| -> String {
            let t: String = t.chars().filter(|c| *c != '\n').collect();
            if t.chars().count() > n { format!("{}…", t.chars().take(n).collect::<String>()) } else { t }
        };
        let frames: Vec<String> = g
            .debug_frames()
            .iter()
            .rev()
            .map(|f| {
                let name: String = f.chars().take_while(|c| c.is_alphanumeric()).collect();
                format!("{{\"name\":{},\"detail\":{}}}", esc(&name), esc(&short(f, 600)))
            })
            .collect();
        let log = g.log();
        // The mark counts events visible to everyone; the log has them all, so map by event id.
        let seen = g.events(Audience::Omniscient).len();
        let from =
            log.len().saturating_sub(seen.saturating_sub(self.mark.min(seen))).max(log.len().saturating_sub(400));
        let mut batches: Vec<(String, Vec<String>)> = Vec::new();
        for e in &log[from..] {
            let env = &e.env;
            let batch = format!("{:?}", env.batch);
            let text = self.event_text(&env.event);
            let raw = format!("{:?}", env.event);
            let ev = format!(
                "{{\"id\":{},\"lineage\":{},\"cause\":{},\"text\":{},\"raw\":{},\"private\":{}}}",
                esc(&digits(&format!("{:?}", env.id))),
                esc(&digits(&format!("{:?}", env.lineage))),
                esc(&format!("{:?}", env.cause)),
                esc(&if text.is_empty() { raw.split([' ', '{', '(']).next().unwrap_or("").to_string() } else { text }),
                esc(&short(&raw, 300)),
                !matches!(e.visibility, Visibility::Public)
            );
            match batches.last_mut() {
                Some((b, list)) if *b == batch => list.push(ev),
                _ => batches.push((batch, vec![ev])),
            }
        }
        let batches: Vec<String> = batches
            .iter()
            .map(|(b, l)| format!("{{\"batch\":{},\"events\":[{}]}}", esc(&digits(b)), l.join(",")))
            .collect();
        Ok(format!(
            "{{\"frames\":[{}],\"batches\":[{}],\"hash\":{},\"events\":{},\"answers\":{},\"nodes\":{},\"snapshots\":{}}}",
            frames.join(","),
            batches.join(","),
            esc(&g.state_hash().to_string()),
            log.len(),
            self.answers.len(),
            self.nodes.len(),
            self.snapshots.len()
        ))
    }

    /// One object: the printed card and the projected characteristics (613), as debug text.
    fn inspect(&self, id: &str) -> Result<String, String> {
        let g = self.game()?;
        let obj = self.names.keys().copied().find(|&o| oid(o) == id).ok_or("unknown object")?;
        let v = g.view(Audience::Omniscient);
        let ov = v
            .battlefield
            .iter()
            .chain(&v.stack)
            .chain(&v.exile)
            .chain(v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)))
            .find(|o| o.id == obj)
            .ok_or("not in a visible zone")?;
        let printed = ov.card.and_then(|c| self.pool.db.get(c)).map_or(String::new(), |d| format!("{d:#?}"));
        let projected = g.chars(obj).map_or("(no characteristics)".into(), |c| format!("{c:#?}"));
        Ok(format!(
            "{{\"name\":{},\"printed\":{},\"projected\":{},\"view\":{}}}",
            esc(&self.name(obj)),
            esc(&printed.chars().take(6000).collect::<String>()),
            esc(&projected.chars().take(6000).collect::<String>()),
            esc(&format!("{ov:#?}"))
        ))
    }

    /// History mode: every answer on the current path (auto-pass included), root first.
    fn path_json(&self) -> String {
        let nodes: Vec<String> = self.path[1..]
            .iter()
            .map(|&n| {
                let x = &self.nodes[n];
                format!("[{n},{},{},{},{}]", x.turn, x.decider, x.human, esc(&x.label))
            })
            .collect();
        format!("{{\"path\":[{}],\"current\":{}}}", nodes.join(","), self.path.last().copied().unwrap_or(0))
    }

    /// The person's answers as a tree: id, parent (nearest answer by the person), turn, decider,
    /// label; with the current node and the nodes on the current path.
    fn tree_json(&self) -> String {
        let human_parent = |mut n: usize| loop {
            n = self.nodes[n].parent;
            if n == 0 || self.nodes[n].human {
                return n;
            }
        };
        let on_path: std::collections::BTreeSet<usize> = self.path.iter().copied().collect();
        let nodes: Vec<String> = (1..self.nodes.len())
            .filter(|&n| self.nodes[n].human)
            .map(|n| {
                let x = &self.nodes[n];
                format!("[{n},{},{},{},{},{}]", human_parent(n), x.turn, x.decider, on_path.contains(&n), esc(&x.label))
            })
            .collect();
        let cur = self.path.iter().rev().copied().find(|&n| n == 0 || self.nodes[n].human).unwrap_or(0);
        format!("{{\"nodes\":[{}],\"current\":{cur},\"depth\":{}}}", nodes.join(","), self.answers.len())
    }

    /// Pass priority (for whoever has it) until the step changes, or with `turn` the turn, or a
    /// decision other than priority comes up, or the stack changes.
    /// Auto-pass, with stops that don't depend on what a player happens to hold:
    /// - the active player always stops in both main phases (stack empty);
    /// - with something on the stack, a player who could respond stops, except right after
    ///   putting it there themselves (they hold priority only by choice);
    /// - any other step stops only if it is one of `stops` and the player has something to do.
    fn auto(&mut self, pay: bool, pass: bool, stops: &[Step]) -> Result<(), String> {
        for k in 0..3000 {
            trace::AUTO_ITER.bump();
            trace::doing(|| {
                let g = self.game().ok();
                format!(
                    "auto iteration {k}: turn {:?} step {:?}, stack {:?}, pending {:?}",
                    g.map(|g| g.turn_number()),
                    g.and_then(|g| g.step()),
                    g.map(|g| g.stack_len()),
                    g.and_then(|g| g.pending()).map(|p| format!("{:?}", p.kind).chars().take(120).collect::<String>())
                )
            });
            let before = self.answers.len();
            if pay {
                self.auto_pay()?;
            }
            if pass {
                let g = self.game()?;
                let Some(p) = g.pending() else { break };
                if matches!(p.kind, DecisionKind::Priority) {
                    let mut legal = Vec::new();
                    g.legal(&mut legal);
                    // 116.2d: ignoring a static effect is always on offer; it isn't a reason to stop.
                    let can_act = legal.iter().any(|r| {
                        !matches!(r, Response::Pass | Response::ActivateMana { .. } | Response::Ignore { .. })
                    });
                    let step = g.step();
                    let stop = if g.stack_len() > 0 {
                        let top = g.view(Audience::Omniscient).stack.last().map(|o| o.controller);
                        can_act && top != Some(p.decider)
                    } else if p.decider == g.active_player()
                        && matches!(step, Some(Step::PrecombatMain | Step::PostcombatMain))
                    {
                        true
                    } else {
                        can_act && step.is_some_and(|s| stops.contains(&s))
                    };
                    if !stop {
                        let i = legal.iter().position(|r| *r == Response::Pass).ok_or("can't pass")?;
                        self.respond(i as u32)?;
                    }
                }
            }
            if self.answers.len() == before {
                break;
            }
        }
        Ok(())
    }

    /// What an option is about, for the page: a category and the object or player it concerns.
    fn option_meta(r: &Response) -> (&'static str, String) {
        let obj = |o: &ObjectId| esc(&oid(*o));
        match r {
            Response::Pass => ("pass", "null".into()),
            Response::Done => ("done", "null".into()),
            Response::Cancel => ("cancel", "null".into()),
            Response::PlayLand(o) => ("play", obj(o)),
            Response::Cast(o) => ("cast", obj(o)),
            Response::Activate { source, .. } => ("activate", obj(source)),
            Response::ActivateMana { source, .. } => ("mana", obj(source)),
            Response::Target(TargetChoice::Object(o)) | Response::Object(o) => ("pick", obj(o)),
            Response::Target(TargetChoice::Player(p)) | Response::Player(p) => ("pick", esc(&format!("p{}", p.0))),
            Response::Attack { attacker, .. } | Response::AttackPlaneswalker { attacker, .. } => {
                ("attack", obj(attacker))
            }
            Response::Block { blocker, .. } => ("block", obj(blocker)),
            Response::Spend(_) | Response::PayPart(_) => ("pay", "null".into()),
            _ => ("other", "null".into()),
        }
    }

    fn pass_until(&mut self, turn: bool) -> Result<(), String> {
        let g = self.game()?;
        let (t0, s0, k0) = (g.turn_number(), g.step(), g.stack_len());
        for _ in 0..2000 {
            let g = self.game()?;
            let Some(p) = g.pending() else { break };
            if !matches!(p.kind, DecisionKind::Priority) {
                break;
            }
            if g.stack_len() != k0 || g.turn_number() != t0 || (!turn && g.step() != s0) {
                break;
            }
            let mut legal = Vec::new();
            g.legal(&mut legal);
            let i = legal.iter().position(|r| *r == Response::Pass).ok_or("can't pass")? as u32;
            self.respond(i)?;
        }
        Ok(())
    }

    /// Pay the pending cost: activate mana abilities while the pool falls short, then spend.
    /// Pay the pending cost like a careful player: activate mana abilities for the colors still
    /// needed (lands before creatures), then generic; choose needed colors; spend colored mana on
    /// colored requirements first. Stops when it doesn't know what to do.
    fn auto_pay(&mut self) -> Result<(), String> {
        for _ in 0..200 {
            match pay_pick(self.game()?, true) {
                Some(i) => {
                    trace::AUTO_PAY.bump();
                    self.respond(i as u32)?
                }
                None => break,
            }
        }
        Ok(())
    }

    fn agent_moves(&mut self, n: u32) -> Result<(), String> {
        for _ in 0..n {
            let g = self.game()?;
            if g.pending().is_none() {
                break;
            }
            let mut legal = Vec::new();
            g.legal(&mut legal);
            let i = self.agent.below(legal.len() as u64) as u32;
            self.respond(i)?;
        }
        Ok(())
    }

    pub fn replay_text(&self) -> String {
        // Answers made automatically are marked `*` (undo skips them after loading).
        let answers: Vec<String> = self.path[1..]
            .iter()
            .map(|&n| format!("{}{}", if self.nodes[n].human { "" } else { "*" }, self.nodes[n].answer))
            .collect();
        format!(
            "tcg-replay 1\nseed {}\ndeck0\n{}\ndeck1\n{}\nanswers {}\n",
            self.seed,
            self.decks[0].trim(),
            self.decks[1].trim(),
            answers.join(" ")
        )
    }

    /// Rebuild a game from a replay file (the answers are applied in order).
    pub fn load_replay(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim_start();
        let rest = text.strip_prefix("tcg-replay 1\n").ok_or("not a tcg replay")?;
        let (seed_line, rest) = rest.split_once('\n').ok_or("seed")?;
        let seed: u64 = seed_line.trim().strip_prefix("seed ").and_then(|s| s.parse().ok()).ok_or("seed")?;
        let rest = rest.strip_prefix("deck0\n").ok_or("deck0")?;
        let (d0, rest) = rest.split_once("\ndeck1\n").ok_or("deck1")?;
        let (d1, answers) = rest.split_once("\nanswers").ok_or("answers")?;
        self.start(seed, d0, d1)?;
        for a in answers.split_whitespace() {
            self.human = !a.starts_with('*');
            let i: u32 = a.trim_start_matches('*').parse().map_err(|_| "answer")?;
            self.respond(i)?;
        }
        self.human = false;
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // Describing

    fn remember_names(&mut self) {
        let Some(g) = &self.game else { return };
        let v = g.view(Audience::Omniscient);
        let all = v
            .battlefield
            .iter()
            .chain(&v.stack)
            .chain(&v.exile)
            .chain(v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)));
        for o in all {
            if let Some(n) = self.obj_name(g, o) {
                self.names.insert(o.id, n);
            }
            self.controllers.insert(o.id, o.controller);
        }
    }

    fn obj_name(&self, g: &Game, o: &ObjectView) -> Option<String> {
        let card = o.card?;
        let base = g.chars(o.id).map_or_else(|| self.pool.db.get(card).expect("card").name.clone(), |c| c.name);
        Some(if o.ability { format!("{base} (ability)") } else { base })
    }

    /// A name from the game itself when the session hasn't seen the object yet (a card in a
    /// library being looked at): the decider may see what they choose among.
    fn name_now(&self, g: &Game, id: ObjectId) -> String {
        self.names
            .get(&id)
            .cloned()
            .or_else(|| g.chars(id).map(|c| c.name))
            .unwrap_or_else(|| format!("object {}", oid(id)))
    }

    fn name(&self, id: ObjectId) -> String {
        self.names.get(&id).cloned().unwrap_or_else(|| format!("object {}", oid(id)))
    }

    fn target(&self, t: &TargetChoice) -> String {
        match t {
            TargetChoice::Object(o) => self.name(*o),
            TargetChoice::Player(p) => format!("Player {}", p.0 + 1),
        }
    }

    /// The n-th line of the card's Oracle text that has a cost (activated or loyalty abilities).
    /// A modal card's modes in its own words: the Oracle text's "•" lines, in order.
    fn modes_of(&self, card: CardId) -> Vec<String> {
        let Some(d) = self.pool.db.get(card) else { return Vec::new() };
        let text = self.pool.text.get(&d.name).cloned().unwrap_or_default();
        text.lines().filter_map(|l| l.trim().strip_prefix('•')).map(|l| l.trim().to_string()).collect()
    }

    fn ability_text(&self, card: CardId, ability: u16) -> String {
        let d = self.pool.db.get(card).expect("card");
        let k = d.abilities[..ability as usize]
            .iter()
            .filter(|a| matches!(a.unhidden(), tcg_ir::Ability::Activated { .. }))
            .count();
        let text = self.pool.text.get(&d.name).cloned().unwrap_or_default();
        let lines: Vec<&str> = text.lines().filter(|l| l.contains(':') && !l.starts_with("Enchant")).collect();
        lines.get(k).map_or_else(|| format!("ability {}", ability + 1), |l| l.to_string())
    }

    fn label(&self, g: &Game, kind: &DecisionKind, r: &Response) -> String {
        match r {
            Response::Pass => "Pass priority".into(),
            Response::Done => "Done".into(),
            Response::Cancel => "Cancel".into(),
            Response::Bool(b) => (if *b { "Yes" } else { "No" }).into(),
            Response::Player(p) => format!("Player {}", p.0 + 1),
            Response::Object(o) => self.name_now(g, *o),
            Response::PlayLand(o) => format!("Play {}", self.name(*o)),
            Response::Cast(o) => format!("Cast {}", self.name(*o)),
            Response::Activate { source, card, ability, .. } => {
                format!("Activate {}: {}", self.name(*source), self.ability_text(*card, *ability))
            }
            Response::Ignore { source, ability } => {
                format!(
                    "Pay to ignore {}'s effect this turn: {}",
                    self.name(*source),
                    self.ability_text(g.chars(*source).map_or(tcg_kernel::CardId(0), |c| c.card), *ability)
                )
            }
            Response::ActivateMana { source, ability } => match ability {
                ManaAbility::Intrinsic(c) => format!("Tap {} for {{{}}}", self.name(*source), COLORS[*c as usize]),
                ManaAbility::Printed { card, ability } => {
                    format!("{}: {}", self.name(*source), self.ability_text(*card, *ability))
                }
            },
            Response::Target(t) => format!("Target {}", self.target(t)),
            Response::Spend(c) if *c < 6 => format!("Spend {{{}}}", COLORS[*c as usize]),
            // 106.6: restricted mana.
            Response::Spend(c) => {
                let color = g
                    .restricted_mana(g.pending().map_or(PlayerId(0), |p| p.decider))
                    .get(usize::from(*c - 6))
                    .copied()
                    .unwrap_or(5);
                format!("Spend restricted {{{}}}", COLORS[color as usize])
            }
            Response::PayPart(i) => match g.decision_context() {
                Some(DecisionContext::Pay { parts, .. }) => parts
                    .iter()
                    .find(|(k, _)| k == i)
                    .map_or_else(|| format!("Pay cost part {}", i + 1), |(_, p)| part_text(p)),
                _ => format!("Pay cost part {}", i + 1),
            },
            Response::Attack { attacker, defender } => {
                format!("{} attacks Player {}", self.name(*attacker), defender.0 + 1)
            }
            Response::AttackPlaneswalker { attacker, planeswalker } => {
                format!("{} attacks {}", self.name(*attacker), self.name(*planeswalker))
            }
            Response::Block { blocker, attacker } => format!("{} blocks {}", self.name(*blocker), self.name(*attacker)),
            Response::Number(n) => match kind {
                DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. } => {
                    format!("{{{}}}", COLORS[colors[*n as usize] as usize])
                }
                DecisionKind::ChooseNumber { reason: Reason::ChooseColor, .. } => {
                    ["White", "Blue", "Black", "Red", "Green"].get(*n as usize).unwrap_or(&"?").to_string()
                }
                DecisionKind::ChooseNumber { reason: Reason::CardName { cards }, .. } => {
                    cards.get(*n as usize).and_then(|c| g.db().get(*c)).map_or("?".into(), |d| d.name.clone())
                }
                DecisionKind::ChooseNumber { reason: Reason::CreatureType, .. } => {
                    g.db().creature_types().get(*n as usize).cloned().unwrap_or_default()
                }
                DecisionKind::ChooseNumber { reason: Reason::Replacement { sources }, .. }
                | DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { sources }, .. } => {
                    sources.get(*n as usize).map_or("?".into(), |s| self.name(*s))
                }
                // 700.2: a mode in the card's own words (its Oracle text's bullets, in order).
                DecisionKind::ChooseNumber { reason: Reason::Mode, .. } => {
                    let (bullets, any) = match g.decision_context() {
                        Some(DecisionContext::Cast { card, ability, .. }) => {
                            // 700.2d: "one or more" modes are offered as sets (a bitmask).
                            let any = g.db().get(card).is_some_and(|d| {
                                let prog = match ability {
                                    Some(i) => d.abilities.get(i as usize).map(tcg_ir::Ability::unhidden),
                                    None => d.abilities.iter().find(|a| matches!(a, tcg_ir::Ability::Spell(_))),
                                };
                                matches!(prog, Some(tcg_ir::Ability::Spell(p) | tcg_ir::Ability::Activated { program: p, .. }
                                    | tcg_ir::Ability::Triggered { program: p, .. }) if p.header.modes_any)
                            });
                            (self.modes_of(card), any)
                        }
                        _ => (Vec::new(), false),
                    };
                    if any {
                        let chosen: Vec<String> =
                            (0..bullets.len()).filter(|i| n & (1 << i) != 0).map(|i| bullets[i].clone()).collect();
                        if chosen.is_empty() { format!("Modes {n}") } else { chosen.join(" + ") }
                    } else {
                        bullets.get(*n as usize - 1).map_or_else(|| format!("Mode {n}"), |b| b.clone())
                    }
                }
                // 601.2b: how it's cast: for its mana cost, or an alternative cost (flashback, …).
                DecisionKind::ChooseNumber { reason: Reason::CastingCost, .. } => match g.decision_context() {
                    Some(DecisionContext::Cast { card, ways, .. }) => {
                        let printed =
                            g.db().get(card).and_then(|d| d.mana_cost.as_ref().map(mana_text)).unwrap_or_default();
                        match ways.get(*n as usize) {
                            Some((None, _)) => format!("Cast it for its mana cost {printed}"),
                            Some((Some(c), true)) => format!("Flashback: {} (then exile it)", cost_text(c)),
                            Some((Some(c), false)) => format!("Cast it for {} instead", cost_text(c)),
                            None => format!("Way {}", n + 1),
                        }
                    }
                    _ => format!("Way {}", n + 1),
                },
                DecisionKind::ChooseNumber { reason: Reason::CombatDamageTo(_) | Reason::Divide(_), .. } => {
                    format!("{n} damage")
                }
                DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. } => format!("X = {n}"),
                DecisionKind::ChooseNumber { reason: Reason::PermanentType, .. } => {
                    ["Artifact", "Battle", "Creature", "Enchantment", "Land", "Planeswalker"]
                        .get(*n as usize)
                        .map_or_else(|| n.to_string(), |t| (*t).to_string())
                }
                _ => n.to_string(),
            },
        }
    }

    fn kind_text(&self, g: &Game, kind: &DecisionKind) -> String {
        // What the choice is for: the spell or ability resolving (the top of the stack), or the
        // one being cast or activated (for its cost).
        let resolving = g.stack_top().map(|o| self.name(o).trim_end_matches(" (ability)").to_string());
        let casting = match g.decision_context() {
            Some(DecisionContext::Cast { card, .. }) => g.db().get(card).map(|d| d.name.clone()),
            _ => None,
        };
        // A cost names what it's for (a mana ability's cost isn't on the stack).
        let paying_for = match g.decision_context() {
            Some(DecisionContext::Pay { source: Some(o), .. }) => {
                Some(self.name_now(g, o).trim_end_matches(" (ability)").to_string())
            }
            _ => None,
        };
        let resolving = if matches!(kind, DecisionKind::Pay { .. } | DecisionKind::ManaAbilities)
            || matches!(kind, DecisionKind::ChooseObject { reason: Reason::Cost, .. })
        {
            paying_for.or(resolving)
        } else {
            resolving
        };
        let reason = |r: &Reason| -> String {
            match r {
                Reason::StartingPlayer => "Who plays first?".into(),
                Reason::Mulligan => "Take a mulligan?".into(),
                Reason::MulliganBottom => "Put a card on the bottom of your library".into(),
                Reason::OpeningHand(o) => format!("Reveal {} from your opening hand?", self.name_now(g, *o)),
                Reason::DiscardToHandSize => "Discard down to seven cards".into(),
                Reason::CombatDamageTo(o) => format!("Combat damage to {}", self.name(*o)),
                Reason::Effect => resolving.as_ref().map_or_else(|| "Choose".into(), |n| format!("{n}: choose")),
                Reason::Cost => resolving
                    .as_ref()
                    .or(casting.as_ref())
                    .map_or_else(|| "Choose for the cost".into(), |n| format!("{n}: choose for its cost")),
                Reason::May => resolving.as_ref().map_or_else(|| "You may".into(), |n| format!("{n}: you may")),
                Reason::ManaColor { .. } => "Choose a color of mana".into(),
                Reason::Replacement { .. } => "Which replacement effect applies first?".into(),
                Reason::TriggerOrder { .. } => "Which triggered ability goes on the stack next?".into(),
                Reason::ChooseX => "Choose X".into(),
                Reason::ChooseColor => "Choose a color".into(),
                Reason::CardName { .. } => "Choose a card name".into(),
                Reason::CreatureType => "Choose a creature type".into(),
                Reason::PermanentType => "Choose a permanent type".into(),
                Reason::Mode => {
                    casting.as_ref().map_or_else(|| "Choose a mode".into(), |n| format!("{n}: choose a mode"))
                }
                Reason::CastingCost => {
                    casting.as_ref().map_or_else(|| "How to cast it".into(), |n| format!("How to cast {n}"))
                }
                Reason::LegendRule => "Legend rule: keep which one?".into(),
                Reason::Divide(t) => format!("Divide: how much to {}", self.target(t)),
            }
        };
        match kind {
            DecisionKind::ChoosePlayer { reason: r, .. } | DecisionKind::YesNo { reason: r } => reason(r),
            DecisionKind::ChooseObject { reason: r, remaining, .. } => format!("{} ({remaining} left)", reason(r)),
            DecisionKind::ChooseNumber { reason: r, .. } => reason(r),
            DecisionKind::ChooseTarget { slot, .. } => format!("Choose target {}", slot + 1),
            DecisionKind::ManaAbilities => "Activate mana abilities, then Done".into(),
            DecisionKind::Pay { generic, colored, parts } => {
                let mut mana = String::new();
                if *generic > 0 {
                    let _ = write!(mana, "{{{generic}}}");
                }
                for (i, n) in colored.iter().enumerate() {
                    for _ in 0..*n {
                        let _ = write!(mana, "{{{}}}", COLORS[i]);
                    }
                }
                let who = resolving.as_ref().map_or(String::new(), |n| format!("{n}: "));
                match (mana.is_empty(), *parts) {
                    (false, 0) => format!("{who}pay {mana}"),
                    (false, k) => format!("{who}pay {mana} and {k} more part{}", plural(k)),
                    (true, k) => format!("{who}pay the rest of the cost ({k} part{})", plural(k)),
                }
            }
            DecisionKind::Priority => "Priority".into(),
            DecisionKind::Declare(DeclareKind::Attackers) => "Declare attackers".into(),
            DecisionKind::Declare(DeclareKind::Blockers) => "Declare blockers".into(),
        }
    }

    fn event_text(&self, e: &Event) -> String {
        let n = |o: &ObjectId| self.name(*o);
        match e {
            Event::Draw { player, .. } => format!("Player {} draws", player.0 + 1),
            Event::Move { object, card, from, to, .. } => {
                let name = card.and_then(|c| self.pool.db.get(c)).map_or_else(|| n(object), |d| d.name.clone());
                format!("{name}: {from:?} -> {to:?}")
            }
            Event::Damage { source, to, amount, .. } => {
                let to = match to {
                    DamageTarget::Player(p) => format!("Player {}", p.0 + 1),
                    DamageTarget::Object(o) => n(o),
                };
                format!("{} deals {amount} damage to {to}", n(source))
            }
            Event::LifeLoss { player, amount } => format!("Player {} loses {amount} life", player.0 + 1),
            Event::LifeGain { player, amount } => format!("Player {} gains {amount} life", player.0 + 1),
            Event::Tap { object } => format!("{} taps", n(object)),
            Event::Untap { object } => format!("{} untaps", n(object)),
            Event::TurnBegan { player, number } => format!("— Turn {number}: Player {} —", player.0 + 1),
            Event::StepBegan { step } => format!("{step:?}"),
            Event::AttackerDeclared { attacker, .. } => format!("{} attacks", n(attacker)),
            Event::BlockerDeclared { blocker, attacker } => format!("{} blocks {}", n(blocker), n(attacker)),
            Event::AttackerBlocked { attacker } => format!("{} is blocked", n(attacker)),
            Event::Blocks { blocker } => format!("{} blocks", n(blocker)),
            Event::Cast { spell } => format!("{} is cast", n(spell)),
            Event::Activated { ability } => format!("{} is activated", n(ability)),
            Event::AbilityTriggered { source, .. } => format!("{} triggers", n(source)),
            Event::PutCounters { object, kind, amount } => format!("{amount} {kind} counter(s) on {}", n(object)),
            Event::RemoveCounters { object, kind, amount } => format!("{amount} {kind} counter(s) off {}", n(object)),
            Event::CreateTokens { card, count, .. } => {
                format!("{count} {} token(s)", self.pool.db.get(*card).map_or("?", |d| d.name.as_str()))
            }
            Event::LoseGame { player, reason } => format!("Player {} loses ({reason:?})", player.0 + 1),
            Event::GameOver { outcome } => format!("Game over: {outcome:?}"),
            Event::ChooserDetermined { player } => format!("Player {} chooses who plays first", player.0 + 1),
            Event::StartingPlayer { player } => format!("Player {} plays first", player.0 + 1),
            Event::Shuffle { player } => format!("Player {} shuffles", player.0 + 1),
            Event::Mulligan { player, count } => format!("Player {} mulligans ({count})", player.0 + 1),
            Event::AddMana { player, color, amount } => {
                format!(
                    "Player {} adds {}",
                    player.0 + 1,
                    format!("{{{}}}", COLORS[*color as usize]).repeat(*amount as usize)
                )
            }
            Event::AbilityOnStack { source, .. } => format!("{}: ability goes on the stack", n(source)),
            Event::BecameTarget { object, target, .. } => format!("{} targets {}", n(object), self.target(target)),
            // Bookkeeping the log doesn't need.
            Event::RolledBack => "(cancelled: rolled back)".into(),
            Event::PutPlayerCounters { player, kind, amount } => {
                format!("Player {} gets {amount} {kind} counter{}", player.0 + 1, if *amount == 1 { "" } else { "s" })
            }
            Event::Reveal { objects, .. } => {
                format!("Revealed: {}", objects.iter().map(|o| self.name(*o)).collect::<Vec<_>>().join(", "))
            }
            Event::CombatEnded => "Combat ends".into(),
            // 510.4: only a first-strike step is worth a line; the regular step has its own.
            Event::CombatDamageStep { first: true, .. } => "First-strike damage".into(),
            Event::CombatDamageStep { first: false, .. } => String::new(),
            Event::DamageRemoved { .. } => "Damage wears off".into(),
            Event::SpendMana { .. } | Event::PoolEmptied { .. } | Event::Bound { .. } => String::new(),
            other => {
                let s = format!("{other:?}");
                s.split_once(' ').map_or(s.clone(), |(h, _)| h.to_string())
            }
        }
    }

    /// The game log for an audience: one line per event worth reading, newest last. Each line
    /// has a kind (`turn`, `step`, `head`: an action; `detail`: what it did; `quiet`:
    /// bookkeeping the page folds away), its text, the rule it follows (or ""), and the objects
    /// it concerns. Mana tapped while casting is folded into the cast ("paid with …"), targets
    /// and X too.
    fn log_lines(&self, g: &Game, audience: Audience) -> Vec<String> {
        let entries = g.log();
        let events = g.events(audience);
        let start = events.len().saturating_sub(500);
        // Names of objects the session never saw in a public zone (a library looked at, then
        // moved on): each move records the card it moved.
        let mut moved: BTreeMap<ObjectId, String> = BTreeMap::new();
        for e in &events {
            if let Event::Move { object, card: Some(c), new, .. } = e
                && let Some(d) = self.pool.db.get(*c)
            {
                moved.insert(*object, d.name.clone());
                if let Some(n) = new {
                    moved.insert(*n, d.name.clone());
                }
            }
        }
        let n = |o: &ObjectId| match (self.names.get(o), moved.get(o)) {
            (Some(x), _) | (None, Some(x)) => x.clone(),
            _ => self.name_now(g, *o),
        };
        let who = |o: &ObjectId| {
            g.chars(*o)
                .map(|c| c.controller)
                .or_else(|| self.controllers.get(o).copied())
                .map_or(String::new(), |p| format!("Player {} ", p.0 + 1))
        };
        let player = |p: &PlayerId| format!("Player {}", p.0 + 1);
        // "Player 1's hand", or "its owner's hand" when the owner isn't known.
        let whose = |o: &ObjectId| {
            let w = who(o);
            if w.is_empty() { "its owner's ".to_string() } else { format!("{}'s ", w.trim_end()) }
        };
        let target = |t: &TargetChoice| match t {
            TargetChoice::Object(o) => (n(o), oid(*o)),
            TargetChoice::Player(p) => (player(p), format!("p{}", p.0)),
        };
        let mut out: Vec<(&'static str, String, &'static str, Vec<String>)> = Vec::new();
        // Mana sources tapped since the last action, targets and X chosen for objects not yet cast.
        let mut tapped: Vec<String> = Vec::new();
        let mut chosen: BTreeMap<ObjectId, Vec<(String, String)>> = BTreeMap::new();
        let mut x_of: BTreeMap<ObjectId, u32> = BTreeMap::new();
        // Objects whose line is out already (a trigger's targets come after it).
        let mut announced: Vec<ObjectId> = Vec::new();
        // The attack line being built: its index, the attackers, whom they attack.
        let mut attack: Option<(usize, Vec<String>, String)> = None;
        for (entry, e) in entries[start..].iter().zip(&events[start..]) {
            let cause = entry.env.cause;
            let line: Option<(&'static str, String, &'static str, Vec<String>)> = match e {
                Event::TurnBegan { player: p, number } => {
                    tapped.clear();
                    Some(("turn", format!("Turn {number}: {}", player(p)), "", vec![]))
                }
                Event::StepBegan { step } => Some(("step", format!("{step:?}"), "", vec![])),
                Event::CombatDamageStep { first: true, .. } => {
                    Some(("step", "First-strike damage".into(), "510.4", vec![]))
                }
                Event::StartingPlayer { player: p } => {
                    Some(("head", format!("{} plays first", player(p)), "103.1", vec![]))
                }
                Event::Mulligan { player: p, count } => {
                    Some(("head", format!("{} takes a mulligan ({count})", player(p)), "103.5", vec![]))
                }
                Event::Draw { player: p, .. } => {
                    Some(("detail", format!("{} draws a card", player(p)), "121.1", vec![]))
                }
                Event::Shuffle { player: p } => Some(("quiet", format!("{} shuffles", player(p)), "701.24", vec![])),
                Event::Move { object, card, from, to, controller, new, .. } => {
                    let name = card.and_then(|c| self.pool.db.get(c)).map_or_else(|| n(object), |d| d.name.clone());
                    let now = new.unwrap_or(*object);
                    let id = vec![oid(now)];
                    let creature = g.chars(now).is_some_and(|c| c.is(CardType::Creature));
                    use Zone::*;
                    match (from, to) {
                        (Hand, Battlefield) if cause == Cause::PlayLand => {
                            tapped.clear();
                            let p = controller.map_or_else(|| who(&now), |p| format!("{} ", player(&p)));
                            Some(("head", format!("{p}plays {name}"), "305.1", id))
                        }
                        (_, Stack) => Some(("quiet", format!("{name} goes on the stack"), "601.2a", id)),
                        (Stack, Battlefield) => Some(("head", format!("{name} resolves"), "608.3", id)),
                        (Stack, _) if cause == Cause::Fizzle => {
                            Some(("head", format!("{name} doesn't resolve: no legal targets left"), "608.2b", id))
                        }
                        (Stack, _) if cause == Cause::Counter => {
                            Some(("detail", format!("{name} is countered"), "701.6", id))
                        }
                        (Stack, Exile) => Some(("head", format!("{name} resolves and is exiled"), "702.34a", id)),
                        (Stack, _) => Some(("head", format!("{name} resolves"), "608.2n", id)),
                        (Battlefield, Graveyard) => Some(match cause {
                            Cause::Destroy | Cause::DestroyNoRegen => {
                                ("detail", format!("{name} is destroyed"), "701.8", id)
                            }
                            Cause::Sacrifice => ("detail", format!("{name} is sacrificed"), "701.21", id),
                            Cause::Cost => ("detail", format!("{name} is sacrificed as a cost"), "701.21", id),
                            Cause::Sba if creature => ("detail", format!("{name} dies"), "704.5", id),
                            Cause::Sba => ("detail", format!("{name} is put into the graveyard"), "704.5", id),
                            _ if creature => ("detail", format!("{name} dies"), "", id),
                            _ => ("detail", format!("{name} is put into the graveyard"), "", id),
                        }),
                        (Hand, Graveyard) => Some(match cause {
                            Cause::Cleanup => {
                                ("detail", format!("{}discards {name} (hand size)", who(&now)), "514.1", id)
                            }
                            Cause::Cost => ("detail", format!("{}discards {name} as a cost", who(&now)), "701.9", id),
                            _ => ("detail", format!("{}discards {name}", who(&now)), "701.9", id),
                        }),
                        (Library, Graveyard) => Some(("detail", format!("{name} is milled"), "701.17", id)),
                        (_, Exile) => Some(("detail", format!("{name} is exiled"), "701.13", id)),
                        (Battlefield, Hand) => Some(("detail", format!("{name} returns to its owner's hand"), "", id)),
                        (Graveyard, Hand) => Some(("detail", format!("{name} returns to {}hand", whose(&now)), "", id)),
                        (Library, Hand) => Some((
                            if card.is_some() { "detail" } else { "quiet" },
                            format!("{name} is put into {}hand", whose(&now)),
                            "",
                            id,
                        )),
                        (Graveyard | Exile, Battlefield) => {
                            Some(("detail", format!("{name} returns to the battlefield"), "", id))
                        }
                        (_, Battlefield) => Some(("detail", format!("{name} enters the battlefield"), "", id)),
                        (_, Library) => Some(("detail", format!("{name} is put into a library"), "", id)),
                        (_, Command) => Some(("detail", format!("{name} goes to the command zone"), "", id)),
                        (_, Graveyard) => Some(("detail", format!("{name} is put into the graveyard"), "", id)),
                        (_, Hand) => Some(("detail", format!("{name} is put into a hand"), "", id)),
                    }
                }
                Event::Tap { object } if cause == Cause::TapForMana => {
                    tapped.push(n(object));
                    Some(("quiet", format!("{} taps for mana", n(object)), "106.4", vec![oid(*object)]))
                }
                Event::Tap { object } if cause == Cause::Effect => {
                    Some(("detail", format!("{} becomes tapped", n(object)), "701.26", vec![oid(*object)]))
                }
                Event::Tap { object } => Some(("quiet", format!("{} taps", n(object)), "701.26", vec![oid(*object)])),
                Event::Untap { object } if cause == Cause::Effect => {
                    Some(("detail", format!("{} untaps", n(object)), "701.26", vec![oid(*object)]))
                }
                Event::Untap { object } => {
                    Some(("quiet", format!("{} untaps", n(object)), "502.3", vec![oid(*object)]))
                }
                Event::AddMana { player: p, color, amount }
                | Event::AddRestrictedMana { player: p, color, amount, .. } => {
                    let mana = format!("{{{}}}", COLORS[*color as usize]).repeat(*amount as usize);
                    let kind =
                        if matches!(cause, Cause::TapForMana | Cause::TriggeredMana) { "quiet" } else { "detail" };
                    Some((kind, format!("{} adds {mana}", player(p)), "106.4", vec![]))
                }
                Event::Damage { source, to, amount, combat, .. } => {
                    let (t, id) = match to {
                        DamageTarget::Player(p) => (player(p), format!("p{}", p.0)),
                        DamageTarget::Object(o) => (n(o), oid(*o)),
                    };
                    let what = if *combat { "combat damage" } else { "damage" };
                    Some((
                        "detail",
                        format!("{} deals {amount} {what} to {t}", n(source)),
                        if *combat { "510.2" } else { "120.3" },
                        vec![oid(*source), id],
                    ))
                }
                Event::LifeLoss { player: p, amount } => {
                    Some(("detail", format!("{} loses {amount} life", player(p)), "119.3", vec![format!("p{}", p.0)]))
                }
                Event::LifeGain { player: p, amount } => {
                    Some(("detail", format!("{} gains {amount} life", player(p)), "119.3", vec![format!("p{}", p.0)]))
                }
                Event::AttackerDeclared { attacker, defender, planeswalker } => {
                    let at = planeswalker.map_or_else(|| player(defender), |w| n(&w));
                    Some(("head", format!("{} attacks {at}", n(attacker)), "508.1", vec![oid(*attacker)]))
                }
                Event::BlockerDeclared { blocker, attacker } => Some((
                    "head",
                    format!("{} blocks {}", n(blocker), n(attacker)),
                    "509.1",
                    vec![oid(*blocker), oid(*attacker)],
                )),
                Event::AttackerBlocked { attacker } => {
                    Some(("quiet", format!("{} is blocked", n(attacker)), "509.1h", vec![oid(*attacker)]))
                }
                Event::RemovedFromCombat { object } => {
                    Some(("detail", format!("{} is removed from combat", n(object)), "506.4", vec![oid(*object)]))
                }
                Event::CombatEnded => Some(("quiet", "Combat ends".into(), "511.3", vec![])),
                Event::BecameTarget { object, target: t, .. } => {
                    if announced.contains(object) {
                        let (name, id) = target(t);
                        Some(("detail", format!("{} targets {name}", n(object)), "115.1", vec![oid(*object), id]))
                    } else {
                        chosen.entry(*object).or_default().push(target(t));
                        None
                    }
                }
                Event::ChooseX { object, x } => {
                    x_of.insert(*object, *x);
                    None
                }
                Event::Cast { spell: o } | Event::Activated { ability: o } => {
                    let cast = matches!(e, Event::Cast { .. });
                    let mut text = format!("{}{} {}", who(o), if cast { "casts" } else { "activates" }, n(o));
                    let mut ids = vec![oid(*o)];
                    if let Some(x) = x_of.remove(o) {
                        let _ = write!(text, " with X = {x}");
                    }
                    if let Some(t) = chosen.remove(o) {
                        let names: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
                        let _ = write!(text, " targeting {}", names.join(", "));
                        ids.extend(t.into_iter().map(|x| x.1));
                    }
                    if !tapped.is_empty() {
                        let _ = write!(text, " (paid with {})", fold_names(&tapped));
                        tapped.clear();
                    }
                    announced.push(*o);
                    Some(("head", text, if cast { "601.2i" } else { "602.2" }, ids))
                }
                Event::Flashback { object } => {
                    Some(("detail", format!("{} is cast with flashback", n(object)), "702.34a", vec![oid(*object)]))
                }
                Event::AbilityTriggered { source, .. } => {
                    Some(("head", format!("{} triggers", n(source)), "603.2", vec![oid(*source)]))
                }
                Event::AbilityOnStack { source, object, .. } => {
                    if let Some(o) = object {
                        announced.push(*o);
                    }
                    Some(("quiet", format!("{}'s ability goes on the stack", n(source)), "603.3", vec![]))
                }
                Event::AbilityRemoved { object } => Some(match cause {
                    Cause::Fizzle => {
                        ("head", format!("{} doesn't resolve: no legal targets left", n(object)), "608.2b", vec![])
                    }
                    _ => ("head", format!("{} resolves", n(object)), "608.2n", vec![]),
                }),
                Event::PutCounters { object, kind, amount } => Some((
                    "detail",
                    format!("{amount} {kind} counter{} on {}", plural(*amount), n(object)),
                    "122.1",
                    vec![oid(*object)],
                )),
                Event::RemoveCounters { object, kind, amount } => Some((
                    "detail",
                    format!("{amount} {kind} counter{} removed from {}", plural(*amount), n(object)),
                    "122.1",
                    vec![oid(*object)],
                )),
                Event::PutPlayerCounters { player: p, kind, amount } => Some((
                    "detail",
                    format!("{} gets {amount} {kind} counter{}", player(p), plural(*amount)),
                    "122.1",
                    vec![format!("p{}", p.0)],
                )),
                Event::CreateTokens { card, controller, count, created, .. } => Some((
                    "detail",
                    format!(
                        "{} creates {count} {} token{}",
                        player(controller),
                        self.pool.db.get(*card).map_or("?", |d| d.name.as_str()),
                        plural(*count)
                    ),
                    "111.1",
                    created.iter().map(|o| oid(*o)).collect(),
                )),
                Event::CreateEmblem { controller, .. } => {
                    Some(("detail", format!("{} gets an emblem", player(controller)), "114.1", vec![]))
                }
                Event::Transform { object } => {
                    let now = n(object);
                    let text = match self.pool.faces.get(&now) {
                        Some(other) => format!("{other} transforms into {now}"),
                        None => format!("{now} transforms"),
                    };
                    Some(("head", text, "701.27", vec![oid(*object)]))
                }
                Event::ShieldUsed { amount, .. } => {
                    Some(("detail", format!("{amount} damage is prevented"), "615.1", vec![]))
                }
                Event::Attach { object, to, .. } => Some((
                    "detail",
                    format!("{} is attached to {}", n(object), n(to)),
                    "701.3",
                    vec![oid(*object), oid(*to)],
                )),
                Event::AttachPlayer { object, to } => {
                    Some(("detail", format!("{} enchants {}", n(object), player(to)), "303.4", vec![oid(*object)]))
                }
                Event::Unattach { object, from } => Some((
                    "detail",
                    format!("{} becomes unattached from {}", n(object), n(from)),
                    "701.3d",
                    vec![oid(*object)],
                )),
                Event::TurnFace { object, down, .. } => Some((
                    "detail",
                    if *down {
                        format!("{} is turned face down", n(object))
                    } else {
                        format!("{} is turned face up", n(object))
                    },
                    "708",
                    vec![oid(*object)],
                )),
                Event::CoinFlip { player: p, won } => Some((
                    "detail",
                    match won {
                        Some(true) => format!("{} wins a coin flip", player(p)),
                        Some(false) => format!("{} loses a coin flip", player(p)),
                        None => format!("{} flips a coin", player(p)),
                    },
                    "705.1",
                    vec![],
                )),
                Event::RandomObjects { chosen: c, .. } if !c.is_empty() => Some((
                    "detail",
                    format!("Chosen at random: {}", c.iter().map(&n).collect::<Vec<_>>().join(", ")),
                    "701.9b",
                    c.iter().map(|o| oid(*o)).collect(),
                )),
                Event::RandomPlayer { chosen: Some(p), .. } => {
                    Some(("detail", format!("{} is chosen at random", player(p)), "705", vec![]))
                }
                Event::Reveal { objects, .. } => Some((
                    "detail",
                    format!("Revealed: {}", objects.iter().map(&n).collect::<Vec<_>>().join(", ")),
                    "701.20",
                    objects.iter().map(|o| oid(*o)).collect(),
                )),
                Event::SkipCombat { player: p } => {
                    Some(("detail", format!("{} skips their next combat phase", player(p)), "500.11", vec![]))
                }
                Event::ControlPlayer { player: p, controller } => Some((
                    "detail",
                    format!("{} will control {} during their next turn", player(controller), player(p)),
                    "724.1",
                    vec![],
                )),
                Event::EndTurn => Some(("detail", "The turn ends".into(), "725.1", vec![])),
                Event::CopySpell { original, .. } => {
                    Some(("detail", format!("{} is copied", n(original)), "707.10", vec![oid(*original)]))
                }
                Event::PhaseOut { object } => {
                    Some(("detail", format!("{} phases out", n(object)), "702.26a", vec![oid(*object)]))
                }
                Event::PhaseIn { object } => {
                    Some(("detail", format!("{} phases in", n(object)), "702.26a", vec![oid(*object)]))
                }
                Event::ControlChanged { object, to, .. } => Some((
                    "detail",
                    format!("{} gains control of {}", player(to), n(object)),
                    "613.1b",
                    vec![oid(*object)],
                )),
                Event::Ignore { player: p, source, .. } => {
                    Some(("detail", format!("{} ignores {} this turn", player(p), n(source)), "116.2d", vec![]))
                }
                Event::LoseGame { player: p, reason } => {
                    let (why, rule) = match reason {
                        LossReason::Concession => ("concedes", "104.3a"),
                        LossReason::Life => ("has 0 or less life", "704.5a"),
                        LossReason::EmptyLibrary => ("drew from an empty library", "704.5b"),
                        LossReason::Poison => ("has 10 or more poison counters", "704.5c"),
                        LossReason::OpponentWon => ("lost: an opponent won", "104.2b"),
                    };
                    Some(("head", format!("{} loses the game: {why}", player(p)), rule, vec![format!("p{}", p.0)]))
                }
                Event::GameOver { outcome } => Some(("head", format!("Game over: {outcome:?}"), "104", vec![])),
                Event::RolledBack => {
                    tapped.clear();
                    Some(("detail", "Cancelled (rolled back)".into(), "734", vec![]))
                }
                Event::DamageRemoved { object } => {
                    Some(("quiet", format!("Damage wears off {}", n(object)), "514.2", vec![]))
                }
                // Bookkeeping: shown only when a group is opened, if at all.
                _ => None,
            };
            if let Some((kind, text, rule, ids)) = line {
                // Several attackers declared together: one line ("A, B attack Player 2").
                if let Event::AttackerDeclared { attacker, .. } = e {
                    let at = text.split_once(" attacks ").map_or(String::new(), |x| x.1.to_string());
                    if let Some((i, names, prev)) = &mut attack
                        && *i + 1 == out.len()
                        && *prev == at
                    {
                        names.push(n(attacker));
                        out[*i].1 = format!("{} attack {at}", names.join(", "));
                        out[*i].3.extend(ids);
                        continue;
                    }
                    attack = Some((out.len(), vec![n(attacker)], at));
                }
                if kind == "head" && !matches!(e, Event::Cast { .. } | Event::Activated { .. }) {
                    tapped.clear();
                }
                out.push((kind, text, rule, ids));
            }
        }
        out.iter()
            .map(|(k, t, r, ids)| {
                format!(
                    "{{\"k\":\"{k}\",\"t\":{},\"r\":\"{r}\",\"ids\":[{}]}}",
                    esc(t),
                    ids.iter().map(|i| esc(i)).collect::<Vec<_>>().join(",")
                )
            })
            .collect()
    }

    /// The notable public actions since the mark, newest last: text and the objects involved.
    fn recent(&self, g: &Game, events: &[Event]) -> Vec<String> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        // 601.2c: targets are chosen before the spell becomes cast; joined to it when it is.
        let mut chosen: BTreeMap<ObjectId, Vec<(String, String)>> = BTreeMap::new();
        let with_targets = |text: String, ids: Vec<String>, t: Option<Vec<(String, String)>>| {
            let t = t.unwrap_or_default();
            if t.is_empty() {
                return (text, ids);
            }
            let names: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
            let mut ids = ids;
            ids.extend(t.iter().map(|x| x.1.clone()));
            (format!("{text} → {}", names.join(", ")), ids)
        };
        let who = |o: &ObjectId| {
            g.chars(*o)
                .map(|c| c.controller)
                .or_else(|| self.controllers.get(o).copied())
                .map_or(String::new(), |p| format!("Player {} ", p.0 + 1))
        };
        for e in events.iter().skip(self.mark.min(events.len())) {
            let n = |o: &ObjectId| self.name(*o);
            let entry = match e {
                Event::Cast { spell } => Some(with_targets(
                    format!("{}casts {}", who(spell), n(spell)),
                    vec![oid(*spell)],
                    chosen.remove(spell),
                )),
                Event::Activated { ability } => Some(with_targets(
                    format!("{}activates {}", who(ability), n(ability)),
                    vec![oid(*ability)],
                    chosen.remove(ability),
                )),
                Event::AbilityTriggered { source, .. } => Some((format!("{} triggers", n(source)), vec![oid(*source)])),
                Event::Move { object, from: Zone::Hand, to: Zone::Battlefield, controller, new, .. } => {
                    let player =
                        controller.map_or_else(|| who(&new.unwrap_or(*object)), |p| format!("Player {} ", p.0 + 1));
                    Some((format!("{player}plays {}", n(object)), vec![oid(new.unwrap_or(*object))]))
                }
                Event::Move { object, from: Zone::Stack, to, .. } => Some((
                    // The cause (resolved or countered) isn't in the event itself.
                    if *to == Zone::Battlefield {
                        format!("{} resolves", n(object))
                    } else {
                        format!("{} leaves the stack", n(object))
                    },
                    vec![oid(*object)],
                )),
                Event::Move { object, from: Zone::Battlefield, to: Zone::Graveyard, .. } => {
                    Some((format!("{} goes to the graveyard", n(object)), vec![]))
                }
                Event::AttackerDeclared { attacker, defender, .. } => {
                    Some((format!("{} attacks Player {}", n(attacker), defender.0 + 1), vec![oid(*attacker)]))
                }
                Event::BlockerDeclared { blocker, attacker } => {
                    Some((format!("{} blocks {}", n(blocker), n(attacker)), vec![oid(*blocker), oid(*attacker)]))
                }
                Event::Damage { source, to, amount, .. } => {
                    let (t, id) = match to {
                        DamageTarget::Player(p) => (format!("Player {}", p.0 + 1), format!("p{}", p.0)),
                        DamageTarget::Object(o) => (n(o), oid(*o)),
                    };
                    Some((format!("{} deals {amount} to {t}", n(source)), vec![oid(*source), id]))
                }
                Event::BecameTarget { object, target, .. } => {
                    let t = match target {
                        TargetChoice::Object(o) => (self.name(*o), oid(*o)),
                        TargetChoice::Player(p) => (format!("Player {}", p.0 + 1), format!("p{}", p.0)),
                    };
                    chosen.entry(*object).or_default().push(t);
                    None
                }
                Event::RolledBack => Some(("(cancelled)".into(), vec![])),
                Event::Draw { player, .. } => Some((format!("Player {} draws a card", player.0 + 1), vec![])),
                _ => None,
            };
            if let Some(x) = entry {
                out.push(x);
            }
        }
        let start = out.len().saturating_sub(5);
        out[start..]
            .iter()
            .map(|(t, ids)| {
                format!(
                    "{{\"text\":{},\"ids\":[{}]}}",
                    esc(t),
                    ids.iter().map(|i| esc(i)).collect::<Vec<_>>().join(",")
                )
            })
            .collect()
    }

    fn obj_json(&self, g: &Game, o: &ObjectView, targets: &BTreeMap<ObjectId, Vec<String>>) -> String {
        let name = self.obj_name(g, o);
        let card_name = o.card.and_then(|c| self.pool.db.get(c)).map(|d| d.name.clone());
        // The face shown now (a transformed permanent has its back face's name, 712.6d), else the
        // card's own image.
        let img = g
            .chars(o.id)
            .filter(|_| o.card.is_some())
            .and_then(|c| self.pool.image.get(&c.name))
            .or_else(|| card_name.as_ref().and_then(|n| self.pool.image.get(n)))
            .cloned()
            .unwrap_or_default();
        let text = card_name.as_ref().and_then(|n| self.pool.text.get(n)).cloned().unwrap_or_default();
        let types = g
            .chars(o.id)
            .filter(|_| o.card.is_some())
            .map(|c| {
                let mut t: Vec<String> = c.types.iter().map(|t| t.name().to_string()).collect();
                t.extend(c.subtypes.iter().cloned());
                t.join(" ")
            })
            .unwrap_or_default();
        let counters: Vec<String> = o.counters.iter().map(|(k, n)| format!("[{},{n}]", esc(k))).collect();
        format!(
            "{{\"id\":{},\"key\":{},\"name\":{},\"img\":{},\"text\":{},\"types\":{},\"tapped\":{},\"damage\":{},\"power\":{},\"toughness\":{},\"controller\":{},\"counters\":[{}],\"attached\":{},\"token\":{},\"ability\":{},\"attacking\":{},\"blocking\":[{}],\"targets\":[{}]}}",
            esc(&oid(o.id)),
            // A stable key: the card's instance; an ability's (none) falls back to its id.
            if o.ability { esc(&format!("a{}", oid(o.id))) } else { o.key.to_string() },
            name.map_or("null".into(), |n| esc(&n)),
            esc(&img),
            esc(&text),
            esc(&types),
            o.tapped,
            o.damage,
            o.power.map_or("null".into(), |p| p.to_string()),
            o.toughness.map_or("null".into(), |t| t.to_string()),
            o.controller.0,
            counters.join(","),
            // An Aura on a player: "p0"/"p1" (the page shows it as a permanent of its own).
            o.attached
                .map(|a| esc(&oid(a)))
                .or_else(|| o.attached_player.map(|p| esc(&format!("p{}", p.0))))
                .unwrap_or_else(|| "null".into()),
            o.token,
            o.ability,
            o.attacking,
            o.blocking.iter().map(|b| esc(&oid(*b))).collect::<Vec<_>>().join(","),
            targets.get(&o.id).map_or(String::new(), |t| t.iter().map(|x| esc(x)).collect::<Vec<_>>().join(",")),
        )
    }

    /// A card the board doesn't show, for a choice among cards: what it is now (its current
    /// characteristics), with its image and Oracle text.
    fn card_json(&self, g: &Game, id: ObjectId) -> String {
        let c = g.chars(id);
        let name = c.as_ref().map_or_else(|| self.name(id), |c| c.name.clone());
        let printed =
            c.as_ref().and_then(|c| self.pool.db.get(c.card)).map(|d| d.name.clone()).unwrap_or_else(|| name.clone());
        let img = self.pool.image.get(&name).or_else(|| self.pool.image.get(&printed)).cloned().unwrap_or_default();
        let text = self.pool.text.get(&printed).cloned().unwrap_or_default();
        let types = c.as_ref().map_or(String::new(), |c| {
            let mut t: Vec<String> = c.types.iter().map(|t| t.name().to_string()).collect();
            t.extend(c.subtypes.iter().cloned());
            t.join(" ")
        });
        format!(
            "{{\"id\":{},\"name\":{},\"img\":{},\"text\":{},\"types\":{},\"power\":{},\"toughness\":{}}}",
            esc(&oid(id)),
            esc(&name),
            esc(&img),
            esc(&text),
            esc(&types),
            c.as_ref().and_then(|c| c.power).map_or("null".into(), |p| p.to_string()),
            c.as_ref().and_then(|c| c.toughness).map_or("null".into(), |t| t.to_string()),
        )
    }

    /// The state as an audience sees it: `all`, `p1`/`p2`, or (default) whoever decides now.
    pub fn state(&self, view: &str) -> Result<String, String> {
        trace::doing(|| {
            let g = self.game().ok();
            format!(
                "state: turn {:?} step {:?}, pending {}",
                g.map(|g| g.turn_number()),
                g.and_then(|g| g.step()),
                g.and_then(|g| g.pending())
                    .map_or(String::new(), |p| format!("{:?}", p.kind).chars().take(400).collect())
            )
        });
        let g = self.game()?;
        let audience = match view {
            "all" => Audience::Omniscient,
            "p1" => Audience::Player(PlayerId(0)),
            "p2" => Audience::Player(PlayerId(1)),
            _ => g.pending().map_or(Audience::Omniscient, |p| Audience::Player(p.decider)),
        };
        let v = g.view(audience);
        let all_events = g.events(Audience::Omniscient);
        // 115.1: what each spell or ability targets (stack objects get new ids when they move).
        let mut targets: BTreeMap<ObjectId, Vec<String>> = BTreeMap::new();
        for e in &all_events {
            if let Event::BecameTarget { object, target, .. } = e {
                let t = match target {
                    TargetChoice::Object(o) => oid(*o),
                    TargetChoice::Player(p) => format!("p{}", p.0),
                };
                targets.entry(*object).or_default().push(t);
            }
        }
        let objs =
            |list: &[ObjectView]| list.iter().map(|o| self.obj_json(g, o, &targets)).collect::<Vec<_>>().join(",");
        let mut o = String::new();
        let _ = write!(
            o,
            "{{\"turn\":{},\"active\":{},\"step\":{},\"outcome\":{},\"players\":[",
            v.turn,
            v.active.0,
            esc(&v.step.map_or(String::new(), |s| format!("{s:?}"))),
            v.outcome.map_or("null".into(), |x| esc(&format!("{x:?}")))
        );
        for (i, p) in v.players.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            let pool: Vec<String> = g.pool(PlayerId(i as u8)).iter().map(u32::to_string).collect();
            let _ = write!(
                o,
                "{{\"life\":{},\"library\":{},\"lost\":{},\"pool\":[{}],\"counters\":[{}],\"hand\":[{}],\"graveyard\":[{}]}}",
                p.life,
                p.library,
                p.lost,
                pool.join(","),
                p.counters.iter().map(|(k, n)| format!("[{},{n}]", esc(k))).collect::<Vec<_>>().join(","),
                objs(&p.hand),
                objs(&p.graveyard)
            );
        }
        let _ = write!(
            o,
            "],\"battlefield\":[{}],\"stack\":[{}],\"exile\":[{}],",
            objs(&v.battlefield),
            objs(&v.stack),
            objs(&v.exile)
        );
        // Why each known card in a hand couldn't be played by its owner now: [text, rule].
        let why: Vec<String> = v
            .players
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.hand.iter().filter(|x| x.card.is_some()).map(move |x| (PlayerId(i as u8), x.id)))
            .filter_map(|(p, id)| {
                g.unplayable(p, id).map(|u| format!("{}:[{},\"{}\"]", esc(&oid(id)), esc(unplayable_text(u)), u.rule()))
            })
            .collect();
        // 601.2h: the mana still owed for the cost being paid.
        let owed = g.paying().map_or(String::new(), |(generic, colored)| {
            let mut c = if generic > 0 { format!("{{{generic}}}") } else { String::new() };
            for (k, n) in colored.iter().enumerate() {
                c.push_str(&format!("{{{}}}", COLORS[k]).repeat(*n as usize));
            }
            c
        });
        let _ = write!(o, "\"why\":{{{}}},\"owed\":{},", why.join(","), esc(&owed));
        match g.pending() {
            None => o.push_str("\"pending\":null,"),
            Some(p) => {
                let mut legal = Vec::new();
                g.legal(&mut legal);
                let opts: Vec<String> = legal
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        let (cat, obj) = Self::option_meta(r);
                        format!(
                            "{{\"i\":{i},\"label\":{},\"cat\":\"{cat}\",\"obj\":{obj}}}",
                            esc(&self.label(g, &p.kind, r))
                        )
                    })
                    .collect();
                // Cards the options refer to that the board doesn't show (in a library, a
                // graveyard, exile, a hidden hand): the page offers them in a picker. The
                // decider may see them (they're choosing among them).
                let shown: Vec<ObjectId> = v
                    .battlefield
                    .iter()
                    .chain(&v.stack)
                    .chain(v.players.iter().flat_map(|pl| pl.hand.iter().filter(|x| x.card.is_some())))
                    .map(|x| x.id)
                    .collect();
                let mut cards: Vec<String> = Vec::new();
                for r in &legal {
                    let id = match r {
                        Response::Object(id)
                        | Response::Target(TargetChoice::Object(id))
                        | Response::Cast(id)
                        | Response::PlayLand(id) => Some(id),
                        Response::Activate { source, .. } | Response::ActivateMana { source, .. } => Some(source),
                        _ => None,
                    };
                    if let Some(id) = id
                        && !shown.contains(id)
                        && !cards.iter().any(|c| c.contains(&format!("\"id\":{}", esc(&oid(*id)))))
                    {
                        cards.push(self.card_json(g, *id));
                    }
                }
                let _ = write!(
                    o,
                    "\"pending\":{{\"decider\":{},\"for\":{},\"kind\":{},\"type\":\"{}\",\"cards\":[{}],\"options\":[{}]}},",
                    p.decider.0,
                    p.for_player.0,
                    esc(&self.kind_text(g, &p.kind)),
                    match p.kind {
                        DecisionKind::Priority => "priority",
                        DecisionKind::Declare(DeclareKind::Attackers) => "attackers",
                        DecisionKind::Declare(DeclareKind::Blockers) => "blockers",
                        DecisionKind::ManaAbilities => "mana",
                        DecisionKind::Pay { .. } => "pay",
                        DecisionKind::ChooseTarget { .. } => "target",
                        _ => "choose",
                    },
                    cards.join(","),
                    opts.join(",")
                );
            }
        }
        let log = self.log_lines(g, audience);
        let _ = write!(
            o,
            "\"log\":[{}],\"recent\":[{}],\"steps\":[{}],\"answers\":{},\"paying\":{}}}",
            log.join(","),
            self.recent(g, &all_events).join(","),
            // The steps begun since the mark, for the page to show what auto-pass went through.
            all_events
                .iter()
                .skip(self.mark.min(all_events.len()))
                .filter_map(|e| match e {
                    Event::StepBegan { step } => Some(format!("\"{step:?}\"")),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(","),
            self.answers.len(),
            g.paying().is_some()
        );
        Ok(o)
    }
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

fn g_snapshot(g: &Option<Game>) -> Game {
    g.clone().expect("a game")
}

fn cmd_view(rest: &str) -> &str {
    rest.split_whitespace().nth(1).unwrap_or("")
}

#[cfg(not(target_arch = "wasm32"))]
/// The simulator's card pool: prelude, card sources, raw card data (Oracle text, vanilla cards)
/// and image URLs, as one file.
pub fn bundle(root: &std::path::Path) -> String {
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).expect("readable");
    let files = |dir: &str, ext: &str| {
        let mut v: Vec<std::path::PathBuf> = std::fs::read_dir(root.join(dir))
            .expect("dir")
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == ext))
            .collect();
        v.sort();
        v
    };
    let mut out = String::from("%%PRELUDE\n");
    out.push_str(&read(root.join("cards/prelude.card")));
    for f in files("cards/oracle", "card") {
        out.push_str("%%CARD\n");
        out.push_str(&read(f));
    }
    for f in files("cards/raw", "txt") {
        out.push_str("%%RAW\n");
        out.push_str(&read(f));
    }
    out.push_str("%%IMAGES\n");
    out.push_str(&read(root.join("cards/images.tsv")));
    out
}

// -------------------------------------------------------------------------------------------
// A dependency-free wasm interface: the page writes a command into memory from `alloc`, calls
// `call`, and reads the answer at the returned pointer (a little-endian u32 length, then UTF-8).

#[cfg(target_arch = "wasm32")]
mod wasm {
    use std::cell::RefCell;

    use super::{Pool, Session};

    thread_local! {
        static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
        static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        let mut v = Vec::<u8>::with_capacity(len);
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn dealloc(ptr: *mut u8, len: usize) {
        // SAFETY: `ptr` came from `alloc(len)` and the page doesn't use it after this call.
        unsafe { drop(Vec::from_raw_parts(ptr, 0, len)) }
    }

    /// `init` with the bundle, then commands (see `Session::command`).
    #[unsafe(no_mangle)]
    pub extern "C" fn call(ptr: *const u8, len: usize) -> *const u8 {
        // SAFETY: the page wrote `len` bytes of UTF-8 at `ptr` (from `alloc`).
        let input = unsafe { std::slice::from_raw_parts(ptr, len) };
        let input = String::from_utf8_lossy(input);
        let answer = match input.strip_prefix("init\n") {
            Some(bundle) => match Pool::from_bundle(bundle) {
                Ok(p) => {
                    SESSION.with(|s| *s.borrow_mut() = Some(Session::new(p)));
                    "{\"ok\":true}".to_string()
                }
                Err(e) => format!("{{\"error\":{}}}", super::esc(&e)),
            },
            None => SESSION.with(|s| match s.borrow_mut().as_mut() {
                Some(s) => s.command(&input),
                None => "{\"error\":\"not initialized\"}".into(),
            }),
        };
        OUT.with(|o| {
            let mut o = o.borrow_mut();
            o.clear();
            o.extend_from_slice(&(answer.len() as u32).to_le_bytes());
            o.extend_from_slice(answer.as_bytes());
            o.as_ptr()
        })
    }
}

/// One auto-pay step: the index of the legal response to make, or `None` when it doesn't know
/// what to do. With `lookahead`, a mana ability is preferred when finishing the payment
/// greedily after it (on a copy of the game) succeeds.
fn pay_pick(g: &Game, lookahead: bool) -> Option<usize> {
    trace::PAY_PICK.bump();
    let p = g.pending()?;
    let (generic, colored) = g.paying()?;
    let pool = g.pool(p.decider);
    // 107.4f: Phyrexian symbols still owed, by color: paid with mana when a source makes it;
    // paying 2 life instead is the player's decision, never auto-pay's.
    let parts: Vec<(u32, tcg_ir::CostPart)> = match g.decision_context() {
        Some(DecisionContext::Pay { parts, .. }) => parts.to_vec(),
        _ => Vec::new(),
    };
    let phyrexian: Vec<u32> =
        (0..5u8).map(|c| parts.iter().filter(|(_, x)| *x == tcg_ir::CostPart::Phyrexian(c)).count() as u32).collect();
    // Colors still missing after the pool, and whether anything is missing at all.
    let need: Vec<bool> = (0..5).map(|c| colored[c] > pool[c]).collect();
    let missing_colored: u32 = (0..5).map(|c| colored[c].saturating_sub(pool[c])).sum();
    let spare: u32 = (0..6).map(|c| pool[c].saturating_sub(if c < 5 { colored[c] } else { 0 })).sum();
    let short = missing_colored > 0 || spare < generic;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    let is_creature = |o: &ObjectId| g.chars(*o).is_some_and(|c| c.types.contains(&tcg_ir::CardType::Creature));
    match &p.kind {
        DecisionKind::ManaAbilities => {
            // What each mana ability can make, found by trying it on a copy (a snapshot
            // is cheap, P3): the pool difference, or the colors it lets the player choose.
            let produces = |r: &Response| -> Vec<usize> {
                trace::COPY.bump();
                let mut h = g.clone();
                if h.respond(p.id, r.clone()).is_err() {
                    return Vec::new();
                }
                if let Some(DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. }) =
                    h.pending().map(|q| &q.kind)
                {
                    return colors.iter().map(|&c| c as usize).collect();
                }
                // An ability with a cost of its own (a filter: "{1}, {T}: Add one mana of
                // any color") asks for that payment first: count it as any color; it's
                // tried last (sorted by the number of colors).
                if matches!(h.pending().map(|q| &q.kind), Some(DecisionKind::ManaAbilities | DecisionKind::Pay { .. }))
                {
                    return (0..6).collect();
                }
                let after = h.pool(p.decider);
                (0..6).filter(|&c| after[c] > pool[c]).collect()
            };
            // Candidates: (index, colors, from a creature). Lands first, then sources
            // making fewer colors (keep flexible ones for later).
            let mut cands: Vec<(usize, Vec<usize>, bool)> = legal
                .iter()
                .enumerate()
                .filter_map(|(i, r)| match r {
                    Response::ActivateMana { source, .. } => Some((i, produces(r), is_creature(source))),
                    _ => None,
                })
                .filter(|c| !c.1.is_empty())
                .collect();
            cands.sort_by_key(|c| (c.2, c.1.len()));
            let choice = if missing_colored > 0 {
                cands.iter().find(|c| c.1.iter().any(|&x| x < 5 && need[x])).map(|c| c.0)
            } else if short {
                cands.first().map(|c| c.0)
            } else {
                // A Phyrexian symbol whose color a source can make (and the pool lacks).
                cands
                    .iter()
                    .find(|c| c.1.iter().any(|&x| x < 5 && phyrexian[x] > pool[x].saturating_sub(colored[x])))
                    .map(|c| c.0)
            };
            // Lookahead: the greedy choice first, then the other sources; the first after
            // which a greedy finish completes the payment (on a copy) is taken.
            let finishes = |i: usize| {
                trace::COPY.bump();
                let mut h = g.clone();
                if h.respond(p.id, legal[i].clone()).is_err() {
                    return false;
                }
                for _ in 0..100 {
                    if h.paying().is_none() {
                        return true;
                    }
                    let Some(q) = h.pending() else { return false };
                    let Some(j) = pay_pick(&h, false) else { return false };
                    let mut l = Vec::new();
                    h.legal(&mut l);
                    if h.respond(q.id, l[j].clone()).is_err() {
                        return false;
                    }
                }
                false
            };
            let choice = if lookahead && short && choice.is_none_or(|c| !finishes(c)) {
                cands.iter().map(|c| c.0).find(|&i| finishes(i)).or(choice)
            } else {
                choice
            };
            choice.or_else(|| (!short).then(|| legal.iter().position(|r| *r == Response::Done)).flatten())
        }
        DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. } => {
            let i = colors.iter().position(|&c| (c as usize) < 5 && need[c as usize]).unwrap_or(0);
            legal.iter().position(|r| *r == Response::Number(i as u32))
        }
        DecisionKind::Pay { colored: owed, .. } => legal
            .iter()
            .position(|r| matches!(r, Response::Spend(c) if (*c as usize) < 5 && owed[*c as usize] > 0))
            .or_else(|| legal.iter().position(|r| matches!(r, Response::Spend(_))))
            // Other parts (tapping, sacrificing, …) start their own choices; a Phyrexian symbol
            // left over would be paid with life, which is the player's choice.
            .or_else(|| {
                legal.iter().position(|r| {
                    matches!(r, Response::PayPart(i)
                        if !parts.iter().any(|(j, x)| j == i && matches!(x, tcg_ir::CostPart::Phyrexian(_))))
                })
            }),
        _ => None,
    }
}
