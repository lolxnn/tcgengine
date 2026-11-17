//! Runs games: card pools from `cards/raw/`, a deterministic random agent, K1 setups.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tcg_base::Pcg64;
use tcg_ir::{CardDef, CardType, ManaCost, Supertype};
use tcg_kernel::{CardDb, CardId, Game, Limits, PlayerSetup, Response, Setup};

/// The repository root: the nearest ancestor of the current directory with `cards/raw`.
pub fn repo_root() -> PathBuf {
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    here.ancestors()
        .chain(Path::new(env!("CARGO_MANIFEST_DIR")).ancestors())
        .find(|p| p.join("cards/raw").is_dir())
        .map(Path::to_path_buf)
        .unwrap_or(here)
}

/// Why a raw card isn't in the K1 pool.
#[derive(Debug, PartialEq, Eq)]
pub enum Skip {
    NotNormalLayout,
    HasRulesText,
    UnparsableTypes,
    UnparsableCost,
}

/// Parse one `cards/raw/*.txt` description into a card definition, if K1 can represent it:
/// no rules text, except a basic land's mana reminder (305.6 gives that ability).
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
    let (power, toughness) = match field("power/toughness:").and_then(|pt| pt.split_once('/')) {
        Some((p, t)) => {
            (Some(p.parse().map_err(|_| Skip::UnparsableTypes)?), Some(t.parse().map_err(|_| Skip::UnparsableTypes)?))
        }
        None => (None, None),
    };
    // Rules text: "oracle_text: (none)" or indented lines after "oracle_text:".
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
    let mut def =
        CardDef { name, oracle_id, mana_cost, supertypes, types, subtypes, power, toughness, abilities: Vec::new() };
    def.normalize();
    Ok(def)
}

/// Every card of `cards/raw/` that K1 can represent, sorted by name (deterministic ids).
pub fn k1_pool(root: &Path) -> Vec<CardDef> {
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

pub fn k1_db() -> Arc<CardDb> {
    Arc::new(CardDb::new(k1_pool(&repo_root())).expect("card pool fits"))
}

/// A K1 setup: 40-card decks of basic lands and vanilla creatures, three random vanilla creatures
/// on each battlefield (v0.5 Q17: no casting in K1).
pub fn k1_setup(db: &CardDb, seed: u64, limits: Limits) -> Setup {
    let (lands, creatures): (Vec<CardId>, Vec<CardId>) = (0..db.len())
        .map(CardId)
        .filter(|&c| db.support(c).is_some_and(|s| s.is_ok()))
        .partition(|&c| db.get(c).is_some_and(|d| d.has_type(CardType::Land)));
    assert!(!lands.is_empty() && !creatures.is_empty(), "K1 pool needs lands and creatures");
    let mut rng = Pcg64::new(u128::from(seed), 0x5e7);
    let mut pick = |from: &[CardId]| from[rng.below(from.len() as u64) as usize];
    let mut player = || PlayerSetup {
        deck: (0..40).map(|i| if i < 17 { pick(&lands) } else { pick(&creatures) }).collect(),
        battlefield: (0..3).map(|_| pick(&creatures)).collect(),
    };
    Setup { players: vec![player(), player()], seed, limits }
}

/// One random legal response; `None` if no decision is pending.
pub fn random_response(g: &Game, rng: &mut Pcg64, buf: &mut Vec<Response>) -> Option<Response> {
    g.pending()?;
    g.legal(buf);
    assert!(!buf.is_empty(), "a pending decision has at least one legal response");
    Some(buf[rng.below(buf.len() as u64) as usize].clone())
}

/// Play to the end with the random agent; returns the number of decisions answered.
pub fn play_out(g: &mut Game, rng: &mut Pcg64) -> u64 {
    let mut buf = Vec::new();
    let mut n = 0;
    while let Some(r) = random_response(g, rng, &mut buf) {
        let id = g.pending().expect("pending").id;
        g.respond(id, r).expect("every legal response is accepted");
        n += 1;
    }
    n
}
