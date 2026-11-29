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

mod auto;
#[cfg(test)]
mod auto_audit;
mod labels;
mod log;
mod play;
mod replay;
mod view;

use labels::*;

pub mod trace;

/// A pool of cards with what the UI shows about them.
pub struct Pool {
    pub db: Arc<CardDb>,
    /// By card name: Oracle text and image URL.
    text: BTreeMap<String, String>,
    image: BTreeMap<String, String>,
    /// A double-faced card's other face, both ways (for "transforms into").
    faces: BTreeMap<String, String>,
    /// Token art by `labels::token_key` (cards/token-images.tsv).
    tokens: BTreeMap<String, String>,
}

impl Pool {
    /// Build from a bundle written by `tcg bundle`: `%%PRELUDE`, `%%CARD`, `%%RAW`, `%%IMAGES` and
    /// `%%TOKENS` sections.
    pub fn from_bundle(bundle: &str) -> Result<Pool, String> {
        let mut prelude = String::new();
        let mut cards: Vec<String> = Vec::new();
        let mut raws: Vec<String> = Vec::new();
        let mut images = String::new();
        let mut tokens = String::new();
        let mut cur: Option<(&str, String)> = None;
        let flush = |cur: &mut Option<(&str, String)>,
                     prelude: &mut String,
                     cards: &mut Vec<String>,
                     raws: &mut Vec<String>,
                     images: &mut String,
                     tokens: &mut String| {
            if let Some((k, t)) = cur.take() {
                match k {
                    "PRELUDE" => *prelude = t,
                    "CARD" => cards.push(t),
                    "RAW" => raws.push(t),
                    "TOKENS" => *tokens = t,
                    _ => *images = t,
                }
            }
        };
        for line in bundle.lines() {
            if let Some(k) = line.strip_prefix("%%") {
                flush(&mut cur, &mut prelude, &mut cards, &mut raws, &mut images, &mut tokens);
                let k = match k.trim() {
                    "PRELUDE" => "PRELUDE",
                    "CARD" => "CARD",
                    "RAW" => "RAW",
                    "TOKENS" => "TOKENS",
                    _ => "IMAGES",
                };
                cur = Some((k, String::new()));
            } else if let Some((_, t)) = cur.as_mut() {
                t.push_str(line);
                t.push('\n');
            }
        }
        flush(&mut cur, &mut prelude, &mut cards, &mut raws, &mut images, &mut tokens);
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
        // The cards with a back face (712): only theirs is served under `back/`; an Adventure's
        // or a split card's second name is printed on the front ("Spellbook Seeker // Careful
        // Study").
        let two_faced: std::collections::BTreeSet<&str> =
            defs.iter().filter(|d| d.back.is_some()).map(|d| d.name.as_str()).collect();
        let mut by_face: Vec<(String, String)> = Vec::new();
        for l in images.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() >= 3 {
                image.insert(f[1].to_string(), f[2].to_string());
                // A card's faces, by their own names: a back face at the same path under `back/`.
                if let Some((front, back)) = f[1].split_once(" // ") {
                    by_face.push((front.to_string(), f[2].to_string()));
                    let back_img = if two_faced.contains(front) {
                        f[2].replacen("/front/", "/back/", 1)
                    } else {
                        f[2].to_string()
                    };
                    by_face.push((back.to_string(), back_img));
                    faces.insert(front.to_string(), back.to_string());
                    faces.insert(back.to_string(), front.to_string());
                }
            }
        }
        // A card of that very name keeps its own image (Careful Study, not Spellbook Seeker's
        // Adventure of that name).
        for (name, img) in by_face {
            image.entry(name).or_insert(img);
        }
        let tokens = tokens
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, u)| (k.to_string(), u.to_string()))
            .collect();
        let db = CardDb::with_keywords(defs, keywords).map_err(|e| format!("{e:?}"))?;
        Ok(Pool { db: Arc::new(db), text, image, faces, tokens })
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

/// A deck list: lines of `N Name` (or `Name`); `#` comments. `Commander: Name` designates a commander
/// (903.3; two for partners), as does a line under a `Commander` heading (ended by a blank line or another
/// heading), as deck sites export it. Lines under a `Battlefield` heading start the game on the battlefield
/// (a position to try something in).
pub struct DeckList {
    pub deck: Vec<CardId>,
    pub commanders: Vec<CardId>,
    pub battlefield: Vec<CardId>,
}

pub fn parse_deck(pool: &Pool, text: &str) -> Result<DeckList, String> {
    let mut out = DeckList { deck: Vec::new(), commanders: Vec::new(), battlefield: Vec::new() };
    let mut heading = false;
    let mut in_play = false;
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        if line.is_empty() {
            heading = false;
            in_play = false;
            continue;
        }
        let word = line.trim_end_matches(':').to_ascii_lowercase();
        match word.as_str() {
            "commander" | "commanders" => {
                (heading, in_play) = (true, false);
                continue;
            }
            "battlefield" => {
                (heading, in_play) = (false, true);
                continue;
            }
            "deck" | "main" | "mainboard" | "maindeck" => {
                (heading, in_play) = (false, false);
                continue;
            }
            _ => {}
        }
        let named = line.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("commander"));
        let (commander, entry) = match named {
            Some((_, name)) => (true, name.trim()),
            None => (heading, line),
        };
        let (n, name) = match entry.split_once(' ') {
            Some((n, rest)) if n.parse::<u32>().is_ok() => (n.parse::<u32>().unwrap(), rest.trim()),
            _ => (1, entry),
        };
        let id = pool.find(name).ok_or_else(|| format!("not a playable card: {name}"))?;
        let to = if commander {
            &mut out.commanders
        } else if in_play {
            &mut out.battlefield
        } else {
            &mut out.deck
        };
        to.extend((0..n).map(|_| id));
    }
    // A commander also listed with the others is one card (903.5b).
    for c in out.commanders.clone() {
        if let Some(i) = out.deck.iter().position(|d| *d == c) {
            out.deck.remove(i);
        }
    }
    if out.deck.is_empty() {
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
    /// The deck lists, in seat order (two to eight).
    decks: Vec<String>,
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
            decks: Vec::new(),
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
            // `random-deck SEED [commander]`
            "random-deck" => {
                let mut f = rest.split_whitespace();
                let seed = f.next().and_then(|x| x.parse().ok()).unwrap_or(1);
                match f.next() {
                    Some("commander") => self.random_commander_deck(seed),
                    _ => Ok(self.random_deck(seed)),
                }
            }
            "new" => self.new_game(rest),
            "state" => self.state(rest.trim()),
            // `marks`: for the pending decision's options, whether auto-pay does it (`auto`): a cast
            // or activation it can pay for all of, at priority (auto_castable: started on a copy and
            // planned); a mana source it would use, while a cost is paid (auto_uses). `{"answers":N,
            // "marks":[[i,bool],…]}`, N the answers so far (a page drops marks of a position it left).
            // Not in the view: each costs a cast on a copy; the page asks once the answer is drawn.
            // `marks [I,J,…]`: only those options.
            "marks" => {
                let only: Vec<usize> = rest.split([',', ' ']).filter_map(|x| x.trim().parse().ok()).collect();
                self.marks(&only)
            }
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
            // Online play (docs/architectures/multiplayer.md): apply an answer without drawing
            // the state (`1`: a person's, for undo), the answers so far from index N, the state hash.
            "answer" => {
                let mut f = rest.split_whitespace();
                match f.next().and_then(|x| x.parse::<u32>().ok()) {
                    Some(i) => {
                        self.human = f.next() == Some("1");
                        let r = self.respond(i);
                        self.human = false;
                        r.and_then(|_| self.hash_json())
                    }
                    None => Err("answer N [1]".into()),
                }
            }
            "answers" => {
                let from = rest.trim().parse::<usize>().unwrap_or(0);
                let list: Vec<String> = self
                    .path
                    .iter()
                    .skip(1 + from)
                    .map(|&n| format!("[{},{},{}]", self.nodes[n].answer, self.nodes[n].decider, self.nodes[n].human))
                    .collect();
                Ok(format!("{{\"answers\":[{}]}}", list.join(",")))
            }
            "hash" => self.hash_json(),
            // `auto PAY PASS` (1/0 each): pay pending costs, and pass priority while the player can
            // do nothing but pass or activate mana abilities.
            "auto" => {
                // `auto PAY PASS [STEP,STEP… [SEAT]]`: extra stops by step name (`Upkeep`, `End`, …);
                // with SEAT, only that player's decisions are made.
                let mut f = rest.split_whitespace();
                let pay = f.next().is_none_or(|x| x == "1");
                let pass = f.next().is_none_or(|x| x == "1");
                let stops: Vec<Step> = f
                    .next()
                    .unwrap_or("")
                    .split(',')
                    .filter_map(|n| Step::TURN.iter().copied().find(|s| format!("{s:?}") == n))
                    .collect();
                let seat = f.next().and_then(|x| x.parse::<u8>().ok()).map(PlayerId);
                self.auto(pay, pass, &stops, seat).and_then(|_| self.state(""))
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

    /// The state hash, the number of answers and who decides now (-1: the game is over).
    fn hash_json(&self) -> Result<String, String> {
        let g = self.game()?;
        let decider = g.pending().map_or(-1, |p| i32::from(p.decider.0));
        Ok(format!("{{\"hash\":\"{}\",\"answers\":{},\"decider\":{decider}}}", g.state_hash(), self.answers.len()))
    }

    fn game(&self) -> Result<&Game, String> {
        self.game.as_ref().ok_or_else(|| "no game: start one".into())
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
    out.push_str("%%TOKENS\n");
    out.push_str(&read(root.join("cards/token-images.tsv")));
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
