//! Runs games: the card pool (vanilla cards from `cards/raw/`, everything else compiled from
//! `cards/oracle/` with the prelude), a deterministic random agent, random setups, and a scripted
//! driver for scenarios.

pub mod xmage;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tcg_base::Pcg64;
use tcg_ir::{CardDef, CardType, ManaCost, Supertype};
use tcg_kernel::{
    CardDb, CardId, DecisionKind, Game, Limits, ManaAbility, ObjectId, Options, PlayerId, PlayerSetup, Response, Setup,
    Step, TargetChoice,
};

/// The repository root: the nearest ancestor of the current directory with `cards/raw`.
pub fn repo_root() -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    here.ancestors()
        .chain(Path::new(env!("CARGO_MANIFEST_DIR")).ancestors())
        .find(|p| p.join("cards/raw").is_dir())
        .map(Path::to_path_buf)
        .unwrap_or(here)
}

/// Why a raw card isn't derived directly from its Oracle data.
#[derive(Debug, PartialEq, Eq)]
pub enum Skip {
    NotNormalLayout,
    HasRulesText,
    UnparsableTypes,
    UnparsableCost,
}

/// Parse one `cards/raw/*.txt` description into a card definition if it has no rules text,
/// except a basic land's mana reminder (305.6 gives that ability). Cards with rules text are
/// written in the card language instead (`cards/oracle/`).
pub fn parse_raw(text: &str) -> Result<CardDef, Skip> {
    let field = |key: &str| text.lines().find_map(|l| l.strip_prefix(key).map(str::trim));
    if field("layout:") != Some("normal") {
        return Err(Skip::NotNormalLayout);
    }
    let name = field("name:").unwrap_or_default().to_string();
    let oracle_id = field("oracle_id:").map(String::from);
    let mana_cost = match field("mana_cost:") {
        None | Some("") => None,
        Some(c) => Some(ManaCost::parse(c).ok_or(Skip::UnparsableCost)?),
    };
    let type_line = field("type_line:").ok_or(Skip::UnparsableTypes)?;
    let (left, right) = type_line.split_once(" — ").unwrap_or((type_line, ""));
    let (mut supertypes, mut types) = (Vec::new(), Vec::new());
    for w in left.split_whitespace() {
        if let Some(t) = CardType::parse(w) {
            types.push(t);
        } else if let Some(s) = Supertype::parse(w) {
            supertypes.push(s);
        } else {
            return Err(Skip::UnparsableTypes);
        }
    }
    let subtypes: Vec<String> = right.split_whitespace().map(str::to_lowercase).collect();
    // 204: a color indicator (Kobolds of Kher Keep is red).
    let colors =
        field("color_indicator:").unwrap_or("").chars().filter_map(|c| "WUBRG".find(c)).map(|i| i as u8).collect();
    let (power, toughness) = match field("power/toughness:").and_then(|pt| pt.split_once('/')) {
        Some((p, t)) => {
            (Some(p.parse().map_err(|_| Skip::UnparsableTypes)?), Some(t.parse().map_err(|_| Skip::UnparsableTypes)?))
        }
        None => (None, None),
    };
    let mut rules = Vec::new();
    let mut lines = text.lines().skip_while(|l| !l.starts_with("oracle_text:"));
    if let Some(first) = lines.next() {
        let inline = first.trim_start_matches("oracle_text:").trim();
        if !inline.is_empty() && inline != "(none)" {
            rules.push(inline.to_string());
        }
        rules.extend(lines.take_while(|l| l.starts_with("  ")).map(|l| l.trim().to_string()));
    }
    let basic_reminder = |r: &str| r.starts_with("({T}: Add {") && r.ends_with("}.)");
    let is_basic_land = supertypes.contains(&Supertype::Basic) && types == [CardType::Land];
    if !(rules.is_empty() || (is_basic_land && rules.len() == 1 && basic_reminder(&rules[0]))) {
        return Err(Skip::HasRulesText);
    }
    let mut def = CardDef {
        name,
        oracle_id,
        mana_cost,
        supertypes,
        types,
        subtypes,
        power,
        toughness,
        colors,
        loyalty: None,
        abilities: Vec::new(),
        back: None,
        adventure: None,
        prototype: None,
        bestow: None,
        prepare: None,
        modal: false,
        halves: Vec::new(),
    };
    def.normalize();
    Ok(def)
}

/// Every card of `cards/raw/` without rules text, sorted by name.
pub fn vanilla_pool(root: &Path) -> Vec<CardDef> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("cards/raw"))
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect())
        .unwrap_or_default();
    files.sort();
    let mut cards: Vec<CardDef> =
        files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).filter_map(|t| parse_raw(&t).ok()).collect();
    cards.sort_by(|a, b| a.name.cmp(&b.name));
    cards.dedup_by(|a, b| a.name == b.name);
    cards
}

/// Every card in `cards/oracle/`, compiled with `cards/prelude.card`. Panics on a compile error:
/// a checked-in card that doesn't compile is a bug.
pub fn oracle_pool(root: &Path) -> Vec<CardDef> {
    let (cards, errors) = oracle_pool_skipping(root);
    if let Some(e) = errors.first() {
        panic!("{e}");
    }
    cards
}

/// `oracle_pool`, skipping the files that don't compile, each reported as "FILE: error": for
/// tools that should run on the rest (`tcg xmage` while cards are being written).
pub fn oracle_pool_skipping(root: &Path) -> (Vec<CardDef>, Vec<String>) {
    let prelude_src = std::fs::read_to_string(root.join("cards/prelude.card")).expect("cards/prelude.card");
    let prelude = tcg_lang::load_prelude(&prelude_src).expect("prelude compiles");
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("cards/oracle"))
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "card")).collect())
        .unwrap_or_default();
    files.sort();
    let (mut out, mut errors) = (Vec::new(), Vec::new());
    for f in files {
        let src = std::fs::read_to_string(&f).expect("card file");
        match tcg_lang::compile_source(&src, &prelude) {
            Ok(cards) => out.extend(cards),
            Err(e) => errors.push(format!("{}: {e:?}", f.display())),
        }
    }
    (out, errors)
}

/// The whole pool, sorted by name (deterministic ids).
pub fn pool(root: &Path) -> Vec<CardDef> {
    let mut cards = vanilla_pool(root);
    cards.extend(oracle_pool(root));
    cards.sort_by(|a, b| a.name.cmp(&b.name));
    cards.dedup_by(|a, b| a.name == b.name);
    cards
}

/// The file name part of a card name (`scripts/scryfall-import.py` names the files so).
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Only the cards with these names (a face's too) and the basic lands, sorted by name: compiling the
/// whole pool takes most of a second, and every test is a process. `None` if one isn't there.
fn named_pool(root: &Path, names: &[&str]) -> Option<Vec<CardDef>> {
    const ALWAYS: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    let list = |dir: &str| -> Vec<PathBuf> {
        std::fs::read_dir(root.join(dir)).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
    };
    let files: Vec<PathBuf> = list("cards/oracle").into_iter().chain(list("cards/raw")).collect();
    let prelude_src = std::fs::read_to_string(root.join("cards/prelude.card")).expect("cards/prelude.card");
    let prelude = tcg_lang::load_prelude(&prelude_src).expect("prelude compiles");
    let mut want: Vec<&str> = names.iter().copied().chain(ALWAYS).collect();
    want.sort_unstable();
    want.dedup();
    let mut cards: Vec<CardDef> = Vec::new();
    for name in want {
        // "slug--id", or "slug-back--id" for a double-faced card named by its front.
        let start = format!("{}-", slug(name));
        let mut mine: Vec<&PathBuf> = files
            .iter()
            .filter(|f| f.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with(&start)))
            .collect();
        mine.sort();
        let found = mine.into_iter().find_map(|f| {
            let src = std::fs::read_to_string(f).ok()?;
            let defs = if f.extension().is_some_and(|x| x == "card") {
                tcg_lang::compile_source(&src, &prelude).expect("card file compiles")
            } else {
                parse_raw(&src).into_iter().collect()
            };
            defs.into_iter().find(|d| d.name == name)
        })?;
        cards.push(found);
    }
    cards.sort_by(|a, b| a.name.cmp(&b.name));
    cards.dedup_by(|a, b| a.name == b.name);
    Some(cards)
}

/// The cards a scenario needs: those it names (but `extra`'s); the whole pool if one of them has no file.
fn scenario_pool(sides: &[Spec], extra: &[CardDef]) -> Vec<CardDef> {
    let root = repo_root();
    let names: Vec<&str> = sides
        .iter()
        .flat_map(|s| {
            let library = s.library.iter().flatten();
            s.battlefield.iter().chain(&s.hand).chain(&s.graveyard).chain(&s.commanders).chain(library).copied()
        })
        .filter(|n| !extra.iter().any(|d| d.name == *n))
        .collect();
    let mut cards = named_pool(&root, &names).unwrap_or_else(|| pool(&root));
    cards.extend(extra.iter().cloned());
    cards
}

/// The prelude's keyword definitions (arch: language.prelude.keywords).
pub fn keywords(root: &Path) -> Vec<(String, Vec<tcg_ir::Ability>)> {
    let src = std::fs::read_to_string(root.join("cards/prelude.card")).expect("cards/prelude.card");
    tcg_lang::load_prelude(&src).expect("prelude compiles").keywords().expect("keywords compile")
}

/// `db`, skipping card files that don't compile (each reported on stderr).
pub fn db_skipping() -> Arc<CardDb> {
    let root = repo_root();
    let mut cards = vanilla_pool(&root);
    let (oracle, errors) = oracle_pool_skipping(&root);
    for e in &errors {
        eprintln!("skipped (doesn't compile): {e}");
    }
    cards.extend(oracle);
    cards.sort_by(|a, b| a.name.cmp(&b.name));
    cards.dedup_by(|a, b| a.name == b.name);
    Arc::new(CardDb::with_keywords(cards, keywords(&root)).expect("card pool fits"))
}

pub fn db() -> Arc<CardDb> {
    let root = repo_root();
    Arc::new(CardDb::with_keywords(pool(&root), keywords(&root)).expect("card pool fits"))
}

/// A random two-player game setup: 40-card decks of 17 basic lands and 23 other playable cards.
pub fn random_setup(db: &CardDb, seed: u64, limits: Limits) -> Setup {
    random_setup_n(db, seed, limits, 2, Options::default())
}

/// A random game setup for `players` players (800.1) with these multiplayer options.
pub fn random_setup_n(db: &CardDb, seed: u64, limits: Limits, players: usize, options: Options) -> Setup {
    let all: Vec<CardId> = (0..db.len())
        .map(CardId)
        .filter(|&c| db.support(c).is_some_and(|s| s.is_ok()) && !db.is_generated(c))
        .collect();
    random_setup_among(db, &all, seed, limits, players, options)
}

/// A random Commander game (903) for `players` players: each with a random legendary creature as
/// commander and 99 random cards (37 lands, 62 others) from the pool. Deck construction isn't
/// checked: the pool can't build singleton decks of every identity yet.
pub fn random_commander_setup(db: &CardDb, seed: u64, limits: Limits, players: usize) -> Setup {
    let mut setup = random_setup_n(db, seed, limits, players, Options::default());
    let legends: Vec<CardId> = (0..db.len())
        .map(CardId)
        .filter(|&c| db.support(c).is_some_and(|s| s.is_ok()) && !db.is_generated(c))
        .filter(|&c| {
            db.get(c)
                .is_some_and(|d| d.has_type(CardType::Creature) && d.supertypes.contains(&tcg_ir::Supertype::Legendary))
        })
        .collect();
    assert!(!legends.is_empty(), "the pool needs legendary creatures");
    let mut rng = Pcg64::new(u128::from(seed), 0xc0);
    let base = setup.players.clone();
    for (p, b) in setup.players.iter_mut().zip(base) {
        let mut deck = Vec::new();
        for i in 0..99 {
            deck.push(b.deck[i % b.deck.len()]);
        }
        // Lands and spells in the 40-card deck's proportion, reshuffled at 103.3.
        p.deck = deck;
        p.commanders = vec![legends[rng.below(legends.len() as u64) as usize]];
    }
    setup.options.commander =
        Some(tcg_kernel::CommanderOptions { check_decks: false, ..tcg_kernel::CommanderOptions::default() });
    setup
}

/// The playable cards with these names, in database order: a frozen pool (the bench's, so that
/// adding cards doesn't change the games it measures). Names not found or not playable are errors.
pub fn pool_of(db: &CardDb, names: &[&str]) -> Result<Vec<CardId>, String> {
    let mut out = Vec::new();
    for n in names {
        let id = db.find(n).ok_or_else(|| format!("{n}: not in the card pool"))?;
        if !db.support(id).is_some_and(|s| s.is_ok()) {
            return Err(format!("{n}: no longer playable"));
        }
        out.push(id);
    }
    out.sort_by_key(|c| c.0);
    out.dedup();
    Ok(out)
}

/// `random_setup_n` drawing from these cards only.
pub fn random_setup_among(
    db: &CardDb,
    cards: &[CardId],
    seed: u64,
    limits: Limits,
    players: usize,
    options: Options,
) -> Setup {
    let (lands, spells): (Vec<CardId>, Vec<CardId>) =
        cards.iter().copied().partition(|&c| db.get(c).is_some_and(|d| d.has_type(CardType::Land)));
    assert!(!lands.is_empty() && !spells.is_empty(), "the pool needs lands and spells");
    let mut rng = Pcg64::new(u128::from(seed), 0x5e7);
    let mut pick = |from: &[CardId]| from[rng.below(from.len() as u64) as usize];
    let mut player = || PlayerSetup::deck((0..40).map(|i| if i < 17 { pick(&lands) } else { pick(&spells) }).collect());
    Setup { players: (0..players).map(|_| player()).collect(), seed, limits, options }
}

/// One random legal response; `None` if no decision is pending.
///
/// When passing priority is legal, the agent passes half the time and otherwise picks uniformly
/// among the other responses. A player eventually stops acting: an agent choosing uniformly
/// would activate a free repeatable ability ("{0}: …", Hyalopterous Lemure) forever, a loop the
/// rules leave to the players (no loop detection, arch: engine.api.limits).
pub fn random_response(g: &Game, rng: &mut Pcg64, buf: &mut Vec<Response>) -> Option<Response> {
    g.pending()?;
    g.legal(buf);
    assert!(!buf.is_empty(), "a pending decision has at least one legal response");
    if buf.len() > 1 && buf.contains(&Response::Pass) {
        // With something on the stack, pass 3 times in 4: at 1 in 2, a free repeatable ability
        // ("{0}: …") grows the stack faster than both players' passes resolve it, and the turn
        // never ends (census r1: Hyalopterous Lemure). Both passing (9/16) now outpaces adding.
        let pass = if g.stack_len() > 0 { rng.below(4) != 0 } else { rng.below(2) == 0 };
        if pass {
            return Some(Response::Pass);
        }
        buf.retain(|r| *r != Response::Pass);
    }
    // Cancel (rewinding a cast, an activation or a payment) only now and then when something else
    // can be done: picked uniformly, it makes a random walk of nested payments ("{1}, {T}: Add
    // {R}{G}" lands paying for each other) that almost never finishes (census r1: Mossfire Valley).
    if buf.len() > 1 && buf.contains(&Response::Cancel) {
        if rng.below(16) == 0 {
            return Some(Response::Cancel);
        }
        buf.retain(|r| *r != Response::Cancel);
    }
    // Done (stop activating mana abilities, go on paying) half the time when it's legal: picked
    // uniformly among many mana abilities, a mana-neutral one ("{1}: Add one mana of any color",
    // Shire Scarecrow) is activated inside its own payment again and again and the game never
    // ends (firing coverage, seed 2097).
    if buf.len() > 1
        && buf.contains(&Response::Done)
        && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ManaAbilities))
    {
        // Only once the pool covers what's owed: stopping earlier abandons payments that could
        // be finished (the random games then cast far less).
        let p = g.pending().map(|p| p.decider);
        let owed = g.paying().map_or(0, |(gen_, c)| gen_ + c.iter().sum::<u32>());
        let pool: u32 = p.map_or(0, |p| g.paying_pool(p).iter().sum());
        if pool >= owed {
            return Some(Response::Done);
        }
    }
    Some(buf[rng.below(buf.len() as u64) as usize].clone())
}

/// Run `f` for each seed on all cores (scoped threads), results in seed order. Each game is its
/// own deterministic computation, so the results are the same as a sequential loop; a panic in
/// any seed's run fails the caller with that seed's message.
pub fn par_seeds<T: Send>(seeds: std::ops::Range<u64>, f: impl Fn(u64) -> T + Sync) -> Vec<T> {
    par_seeds_on(std::thread::available_parallelism().map_or(4, |n| n.get()), seeds, f)
}

/// [`par_seeds`] on `jobs` threads.
pub fn par_seeds_on<T: Send>(jobs: usize, seeds: std::ops::Range<u64>, f: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let all: Vec<u64> = seeds.collect();
    let n = jobs.max(1).min(all.len().max(1));
    let chunks: Vec<Vec<u64>> = (0..n).map(|i| all.iter().copied().skip(i).step_by(n).collect()).collect();
    let mut out: Vec<(u64, T)> = std::thread::scope(|s| {
        let handles: Vec<_> = chunks
            .iter()
            .map(|c| {
                let f = &f;
                s.spawn(move || {
                    c.iter()
                        .map(|&seed| {
                            // A panic names its seed (a kernel invariant's message doesn't know it).
                            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(seed))) {
                                Ok(t) => (seed, t),
                                Err(e) => {
                                    let msg = e
                                        .downcast_ref::<String>()
                                        .cloned()
                                        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                                        .unwrap_or_default();
                                    if msg.starts_with("seed ") {
                                        std::panic::resume_unwind(e)
                                    }
                                    panic!("seed {seed}: {msg}")
                                }
                            }
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    out.sort_by_key(|(seed, _)| *seed);
    out.into_iter().map(|(_, t)| t).collect()
}

/// More decisions than any real random game takes (a few hundred to a few thousand): past this, a
/// random game is taken to be looping, and the tests fail at once instead of hanging.
pub const MAX_DECISIONS: u64 = 100_000;

/// Play to the end with the random agent; returns the number of decisions answered. Panics past
/// `MAX_DECISIONS` (a loop).
pub fn play_out(g: &mut Game, rng: &mut Pcg64) -> u64 {
    let mut buf = Vec::new();
    let mut n = 0;
    while let Some(r) = random_response(g, rng, &mut buf) {
        assert!(n < MAX_DECISIONS, "no end after {n} decisions (a loop?)");
        let id = g.pending().expect("pending").id;
        g.respond(id, r).expect("every legal response is accepted");
        n += 1;
    }
    n
}

// ---------------------------------------------------------------------------------------------
// Scripted driver for scenarios

/// Drives a game through the public protocol only, the way a player would.
pub struct Driver {
    pub game: Game,
}

impl Driver {
    /// Start a scenario: P0 plays first, both keep their hands.
    pub fn start(db: Arc<CardDb>, setup: Setup) -> Driver {
        let mut d = Driver { game: Game::new(db, setup).expect("scenario setup") };
        // The runtime invariants after every action (master plan step 6).
        d.game.set_checked(true);
        while let Some(p) = d.game.pending().cloned() {
            match p.kind {
                DecisionKind::ChoosePlayer { .. } => d.answer(Response::Player(PlayerId(0))),
                // Keep the hands; an opening-hand action (103.6) is the test's to answer.
                DecisionKind::YesNo { reason: tcg_kernel::Reason::Mulligan } => d.answer(Response::Bool(false)),
                _ => break,
            }
        }
        d
    }

    pub fn pending(&self) -> DecisionKind {
        self.game.pending().expect("a pending decision").kind.clone()
    }

    pub fn decider(&self) -> PlayerId {
        self.game.pending().expect("a pending decision").decider
    }

    /// Answer the pending decision; panics if the response isn't legal.
    pub fn answer(&mut self, r: Response) {
        let id = self.game.pending().expect("a pending decision").id;
        let mut legal = Vec::new();
        self.game.legal(&mut legal);
        assert!(legal.contains(&r), "{r:?} isn't legal now; legal: {legal:?}");
        self.game.respond(id, r).expect("legal response");
    }

    /// Pass priority until `stop` holds (or the game ends). Declarations are closed empty.
    pub fn pass_until(&mut self, mut stop: impl FnMut(&Game) -> bool) {
        for _ in 0..10_000 {
            if self.game.pending().is_none() || stop(&self.game) {
                return;
            }
            let r = match self.pending() {
                DecisionKind::Priority => Response::Pass,
                // An attack required "if able" (508.1d) when the declaration can't be left empty.
                DecisionKind::Declare(_) => {
                    let mut legal = Vec::new();
                    self.game.legal(&mut legal);
                    if legal.contains(&Response::Done) { Response::Done } else { legal[0].clone() }
                }
                DecisionKind::YesNo { .. } => Response::Bool(false),
                // 514.1: discard the first card offered.
                DecisionKind::ChooseObject { reason: tcg_kernel::Reason::DiscardToHandSize, from, .. } => {
                    Response::Object(from[0])
                }
                // 603.3b: the first trigger offered.
                DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::TriggerOrder { .. }, min, .. } => {
                    Response::Number(min)
                }
                // 616.1: the first replacement offered.
                DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::Replacement { .. }, min, .. } => {
                    Response::Number(min)
                }
                other => panic!("pass_until met a decision it can't pass: {other:?}"),
            };
            self.answer(r);
        }
        panic!("pass_until never stopped");
    }

    /// The first object of the player's hand (or battlefield) with this card name.
    pub fn find(&self, p: PlayerId, name: &str, battlefield: bool) -> ObjectId {
        let v = self.game.view(tcg_kernel::Audience::Omniscient);
        let list = if battlefield {
            v.battlefield.iter().filter(|o| o.controller == p).cloned().collect::<Vec<_>>()
        } else {
            v.players[p.0 as usize].hand.clone()
        };
        list.iter()
            .find(|o| o.card.and_then(|c| self.game.db().get(c)).is_some_and(|d| d.name == name))
            .unwrap_or_else(|| panic!("no {name} for player {}", p.0))
            .id
    }

    /// Pay the pending cost: activate mana abilities while the pool can't cover what's left, then
    /// spend mana; non-mana components are paid with `parts` answers in order.
    pub fn pay(&mut self, mut parts: Vec<Response>) {
        loop {
            match self.pending() {
                DecisionKind::ManaAbilities => {
                    let mut legal = Vec::new();
                    self.game.legal(&mut legal);
                    let p = self.decider();
                    let owed = self.owed();
                    let pool: u32 = self.game.paying_pool(p).iter().sum();
                    let next = legal.iter().find(|r| matches!(r, Response::ActivateMana { .. })).cloned();
                    match next {
                        Some(r) if pool < owed => self.answer(r),
                        _ => self.answer(Response::Done),
                    }
                }
                DecisionKind::Pay { .. } => {
                    let mut legal = Vec::new();
                    self.game.legal(&mut legal);
                    let r = legal
                        .iter()
                        .find(|r| matches!(r, Response::PayPart(_)))
                        .or_else(|| legal.iter().find(|r| matches!(r, Response::Spend(_))))
                        .cloned()
                        .expect("the cost can be paid");
                    self.answer(r);
                }
                DecisionKind::ChooseObject {
                    reason: tcg_kernel::Reason::Cost | tcg_kernel::Reason::CounterCost { .. },
                    ..
                } => self.answer(parts.remove(0)),
                _ => return,
            }
        }
    }

    /// How much mana the cost being paid still needs (an upper bound before 601.2h).
    fn owed(&self) -> u32 {
        self.game.paying().map_or(0, |(g, c)| g + c.iter().sum::<u32>())
    }

    /// Cast a card from P's hand with these targets and cost choices, paying with lands.
    pub fn cast(&mut self, p: PlayerId, name: &str, targets: &[TargetChoice], cost_choices: Vec<Response>) {
        let card = self.find(p, name, false);
        self.answer(Response::Cast(card));
        for &t in targets {
            self.answer(Response::Target(t));
        }
        self.pay(cost_choices);
    }

    /// Activate the first non-mana ability of `source` the pending priority decision offers.
    pub fn activate(&mut self, source: ObjectId) {
        let mut legal = Vec::new();
        self.game.legal(&mut legal);
        let r = legal
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source: s, .. } if *s == source))
            .unwrap_or_else(|| panic!("{source:?} has no ability to activate now"));
        self.answer(r);
    }

    /// Tap one of P's lands for mana (605).
    pub fn tap_for_mana(&mut self, land: ObjectId, color: u8) {
        self.answer(Response::ActivateMana { source: land, ability: ManaAbility::Intrinsic(color) });
    }
}

// ---------------------------------------------------------------------------------------------
// Scenarios

/// One player's side of a scenario, by card name.
#[derive(Default)]
pub struct Spec<'a> {
    pub battlefield: Vec<&'a str>,
    pub hand: Vec<&'a str>,
    pub graveyard: Vec<&'a str>,
    /// The library's cards (shuffled at 103.3); `None`: 30 Plains.
    pub library: Option<Vec<&'a str>>,
    /// 903.3: commanders (a Commander game: `Options.commander`).
    pub commanders: Vec<&'a str>,
}

pub const P0: PlayerId = PlayerId(0);
pub const P1: PlayerId = PlayerId(1);
pub const P2: PlayerId = PlayerId(2);

/// Start a two-player scenario with the real card pool, at its first decision (the start of
/// the game, 103). Every named card must be supported.
pub fn scenario_start(p0: Spec, p1: Spec) -> Driver {
    scenario_start_n(vec![p0, p1], Options::default())
}

/// Start a scenario for any number of players (seated in turn order, P0 first), with these
/// multiplayer options.
pub fn scenario_start_n(sides: Vec<Spec>, options: Options) -> Driver {
    let cards = scenario_pool(&sides, &[]);
    let db = Arc::new(CardDb::with_keywords(cards, keywords(&repo_root())).expect("card pool fits"));
    scenario_start_db(db, sides, options)
}

/// `scenario` with the real card pool plus these cards (rules tests that need a card shape no
/// printed card has).
pub fn scenario_with(extra: Vec<tcg_ir::CardDef>, p0: Spec, p1: Spec) -> Driver {
    scenario_with_n(extra, vec![p0, p1], Options::default())
}

/// `scenario_with` for any number of players, with these options.
pub fn scenario_with_n(extra: Vec<tcg_ir::CardDef>, sides: Vec<Spec>, options: Options) -> Driver {
    let cards = scenario_pool(&sides, &extra);
    let db = Arc::new(CardDb::with_keywords(cards, keywords(&repo_root())).expect("card pool fits"));
    let mut d = scenario_start_db(db, sides, options);
    d.pass_until(|g| {
        g.step() == Some(Step::PrecombatMain) && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
    d
}

fn scenario_start_db(db: Arc<CardDb>, sides: Vec<Spec>, options: Options) -> Driver {
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n} not in the pool"));
    for s in &sides {
        for n in s.battlefield.iter().chain(&s.hand).chain(&s.graveyard).chain(&s.commanders) {
            assert!(db.support(id(n)).unwrap().is_ok(), "{n} is gated: {:?}", db.support(id(n)));
        }
    }
    let side = |s: &Spec| PlayerSetup {
        deck: match &s.library {
            Some(l) => l.iter().map(|n| id(n)).collect(),
            None => (0..30).map(|_| id("Plains")).collect(),
        },
        battlefield: s.battlefield.iter().map(|n| id(n)).collect(),
        hand: s.hand.iter().map(|n| id(n)).collect(),
        graveyard: s.graveyard.iter().map(|n| id(n)).collect(),
        exile: Vec::new(),
        commanders: s.commanders.iter().map(|n| id(n)).collect(),
    };
    let setup = Setup { players: sides.iter().map(side).collect(), seed: 1, limits: Limits::default(), options };
    Driver::start(db, setup)
}

/// A scenario from its first decision played to the first player's main phase with priority
/// (opening-hand actions declined).
pub fn scenario(p0: Spec, p1: Spec) -> Driver {
    scenario_n(vec![p0, p1], Options::default())
}

/// `scenario` for any number of players.
pub fn scenario_n(sides: Vec<Spec>, options: Options) -> Driver {
    let mut d = scenario_start_n(sides, options);
    d.pass_until(|g| {
        g.step() == Some(Step::PrecombatMain) && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
    d
}

// ---------------------------------------------------------------------------------------------
// Set status

/// One card of a set and where it stands.
pub struct SetCard {
    pub number: String,
    pub oracle_id: String,
    pub name: String,
    /// `Ok`: playable; `Err`: why not (the gate's reason, or the named vocabulary gap).
    pub status: Result<(), String>,
}

/// The cards of `cards/sets/<set>.tsv` with their status: playable in the pool, or rejected with
/// the gate's reason or the gap named in `cards/sets/<set>-gaps.tsv` (or "not converted").
pub fn set_status(root: &Path, set: &str) -> Vec<SetCard> {
    let db = db();
    let gaps: Vec<(String, String)> = std::fs::read_to_string(root.join(format!("cards/sets/{set}-gaps.tsv")))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 3).then(|| (f[0].to_string(), f[2].to_string()))
        })
        .collect();
    let list = std::fs::read_to_string(root.join(format!("cards/sets/{set}.tsv"))).expect("set list");
    list.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let (number, oracle_id, name) = (f[0].to_string(), f[1].to_string(), f[2].to_string());
            let id = (0..db.len())
                .map(CardId)
                .find(|&c| db.get(c).is_some_and(|d| d.oracle_id.as_deref() == Some(&oracle_id)));
            let gap = gaps.iter().find(|g| g.0 == oracle_id).map(|g| g.1.clone());
            let status = match (id.and_then(|c| db.support(c)), gap) {
                (Some(Ok(())), _) => Ok(()),
                (Some(Err(why)), _) => Err(format!("gated: {why}")),
                (None, Some(g)) => Err(format!("gap: {g}")),
                (None, None) => Err("not converted".into()),
            };
            SetCard { number, oracle_id, name, status }
        })
        .collect()
}
