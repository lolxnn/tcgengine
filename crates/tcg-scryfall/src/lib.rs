//! Scryfall → raw card descriptions.
//!
//! Two separate steps, so the network is touched once and everything after is reproducible:
//! 1. [`fetch`]: run a Scryfall search, follow pagination, and cache the raw card objects as JSON.
//! 2. [`extract`]: turn cached card objects into plain-text descriptions (one per card) with a
//!    heuristic triage of the engine features each card needs. The descriptions are the input for
//!    writing `.card` sources (by hand or with an LLM, see `docs/card-authoring.md`); the authority
//!    on what the engine supports is always `tcg check`, never the triage.

use std::fmt::Write as _;
use std::time::Duration;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------------
// Model: the subset of Scryfall's card object we use. Unknown fields are kept in the cache file
// (we store the raw JSON) but ignored here.

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Face {
    pub name: String,
    /// Present on faces of reversible cards, where the card itself has none.
    #[serde(default)]
    pub oracle_id: Option<String>,
    #[serde(default)]
    pub mana_cost: Option<String>,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub defense: Option<String>,
    #[serde(default)]
    pub color_indicator: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    /// Scryfall's Oracle ID: the identity of the card across all printings.
    #[serde(default)]
    pub oracle_id: Option<String>,
    pub layout: String,
    #[serde(default)]
    pub set: String,
    #[serde(default)]
    pub collector_number: String,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub mana_cost: Option<String>,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub defense: Option<String>,
    #[serde(default)]
    pub color_indicator: Option<Vec<String>>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub card_faces: Vec<Face>,
}

/// The cache file written by [`fetch`].
#[derive(Debug, Deserialize, Serialize)]
pub struct Cache {
    pub query: String,
    pub source: String,
    /// Raw Scryfall card objects, in the order the API returned them.
    pub cards: Vec<serde_json::Value>,
}

impl Cache {
    pub fn parsed(&self) -> Result<Vec<Card>, String> {
        self.cards.iter().map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string())).collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Fetch

const API: &str = "https://api.scryfall.com/cards/search";
/// Scryfall asks clients to identify themselves and to send an Accept header.
const USER_AGENT: &str = concat!("tcg-engine-scryfall/", env!("CARGO_PKG_VERSION"));
/// Scryfall asks for 50–100 ms between requests.
const DELAY: Duration = Duration::from_millis(120);

fn encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Run a Scryfall search (e.g. `set:m12`), following `next_page` until done.
pub fn fetch(query: &str) -> Result<Cache, String> {
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).build();
    let mut url = format!("{API}?q={}&unique=cards&order=set", encode(query));
    let mut cards = Vec::new();
    loop {
        let resp = agent
            .get(&url)
            .set("User-Agent", USER_AGENT)
            .set("Accept", "application/json")
            .call()
            .map_err(|e| format!("GET {url}: {e}"))?;
        let body = resp.into_string().map_err(|e| format!("{url}: {e}"))?;
        let page: serde_json::Value = serde_json::from_str(&body).map_err(|e| format!("{url}: {e}"))?;
        if page["object"] == "error" {
            return Err(format!("scryfall error: {}", page["details"]));
        }
        let data = page["data"].as_array().ok_or("response has no data array")?;
        cards.extend(data.iter().cloned());
        match page["next_page"].as_str() {
            Some(next) if page["has_more"] == true => {
                url = next.to_string();
                std::thread::sleep(DELAY);
            }
            _ => break,
        }
    }
    Ok(Cache { query: query.to_string(), source: "https://scryfall.com (Scryfall API)".into(), cards })
}

// ---------------------------------------------------------------------------------------------
// Extract

/// What the triage concluded. A hint only: `tcg check` is the authority.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Triage {
    /// Every line of rules text matches a construct the engine supports today.
    Candidate,
    /// The card needs these features first.
    Needs(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Raw {
    pub card: Card,
    pub triage: Triage,
}

const SUPPORTED_KEYWORDS: &[&str] = &["flying", "reach", "haste", "vigilance", "defender"];
const SUPPORTED_TYPES: &[&str] = &["creature", "land", "instant", "sorcery", "enchantment"];

/// Self-references in Oracle text: the card's name, or "this creature/…" in current templating.
fn normalize(line: &str, name: &str) -> String {
    let mut s = strip_reminder(line).trim().to_string();
    if !name.is_empty() {
        s = s.replace(name, "~");
    }
    for t in
        ["this creature", "this enchantment", "this artifact", "this land", "this spell", "This creature", "This spell"]
    {
        s = s.replace(t, "~");
    }
    s
}

fn strip_reminder(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn num(w: &str) -> Option<u32> {
    w.parse().ok().or_else(|| {
        ["a", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"]
            .iter()
            .position(|x| *x == w)
            .map(|i| i as u32 + 1)
    })
}

/// Rules-text sentences the current engine and DSL can express exactly.
fn supported_line(l: &str) -> bool {
    let w: Vec<&str> = l.trim_end_matches('.').split(' ').collect();
    let n = |i: usize| w.get(i).and_then(|x| num(x)).is_some();
    let is = |words: &[&str]| w.len() == words.len() && w.iter().zip(words).all(|(a, b)| b == &"#" || a == b);
    (is(&["~", "deals", "#", "damage", "to", "any", "target"]) && n(2))
        || is(&["Counter", "target", "spell"])
        || is(&["Counter", "target", "creature", "spell"])
        || is(&["Draw", "a", "card"])
        || (is(&["Draw", "#", "cards"]) && n(1))
        || is(&["Destroy", "target", "creature"])
        || (is(&["You", "gain", "#", "life"]) && n(2))
        || (is(&["Target", "player", "loses", "#", "life"]) && n(3))
        || (is(&["Target", "creature", "gets", "#", "until", "end", "of", "turn"])
            && w.get(3).is_some_and(|pt| pt.starts_with('+') && pt.contains("/+")))
        || is(&["When", "~", "enters", "draw", "a", "card"])
        || is(&["When", "~", "enters", "the", "battlefield,", "draw", "a", "card"])
        || is(&["When", "~", "enters,", "draw", "a", "card"])
        || is(&["When", "~", "dies,", "draw", "a", "card"])
}

/// Heuristic triage of one card.
pub fn triage(c: &Card) -> Triage {
    let mut needs: Vec<String> = Vec::new();
    let mut need = |s: String| {
        if !needs.contains(&s) {
            needs.push(s);
        }
    };
    if c.layout != "normal" {
        need(format!("layout `{}` (multi-face, CR 709-712)", c.layout));
    }
    let type_line = c.type_line.clone().unwrap_or_default();
    let (types, subtypes) = type_line.split_once(" — ").unwrap_or((type_line.as_str(), ""));
    for t in types.split_whitespace().map(str::to_lowercase) {
        match t.as_str() {
            "basic" => {}
            "legendary" => need("legendary (legend rule, CR 704.5j)".into()),
            "snow" | "world" => need(format!("supertype `{t}`")),
            t if SUPPORTED_TYPES.contains(&t) => {}
            t => need(format!("card type `{t}`")),
        }
    }
    if subtypes.split_whitespace().any(|s| s == "Aura") {
        need("Auras (CR 303.4)".into());
    }
    if subtypes.split_whitespace().any(|s| s == "Equipment") {
        need("Equipment (CR 301.5)".into());
    }
    if [&c.power, &c.toughness].iter().any(|v| v.as_deref().is_some_and(|x| x.contains('*') || x.contains('+'))) {
        need("characteristic-defining P/T (CR 604.3)".into());
    }
    if c.mana_cost.as_deref().is_some_and(|m| m.contains("{X}")) {
        need("X costs (CR 107.3)".into());
    }
    if c.mana_cost.as_deref().is_some_and(|m| m.contains('/')) {
        need("hybrid or Phyrexian mana (CR 107.4)".into());
    }
    let kws: Vec<String> = c.keywords.iter().map(|k| k.to_lowercase()).collect();
    for k in &kws {
        if !SUPPORTED_KEYWORDS.contains(&k.as_str()) {
            need(format!("keyword `{k}` (CR 702)"));
        }
    }
    let text = c.oracle_text.clone().unwrap_or_default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let l = normalize(line, &c.name);
        if l.is_empty() {
            continue;
        }
        // A keyword line: every comma-separated item is a keyword (possibly with a cost).
        let items: Vec<String> = l.split(", ").map(|x| x.to_lowercase()).collect();
        if items.iter().all(|it| {
            kws.iter().any(|k| it == k || it.starts_with(&format!("{k} ")) || it.starts_with(&format!("{k}—")))
        }) {
            continue;
        }
        if supported_line(&l) {
            continue;
        }
        let kind = if l.starts_with("When") || l.starts_with("Whenever") || l.starts_with("At ") {
            "triggered ability"
        } else if l.contains(": ")
            && l.split(": ")
                .next()
                .is_some_and(|cost| cost.contains('{') || cost.contains("Sacrifice") || cost.contains("Discard"))
        {
            "activated ability"
        } else if c.type_line.as_deref().is_some_and(|t| t.contains("Instant") || t.contains("Sorcery")) {
            "spell effect"
        } else {
            "static or other ability"
        };
        need(format!("{kind}: \"{l}\""));
    }
    if needs.is_empty() { Triage::Candidate } else { Triage::Needs(needs) }
}

pub fn extract(cards: Vec<Card>) -> Vec<Raw> {
    cards.into_iter().map(|card| Raw { triage: triage(&card), card }).collect()
}

/// The card's Oracle ID (from the first face for reversible cards).
pub fn oracle_id(c: &Card) -> Option<&str> {
    c.oracle_id.as_deref().or_else(|| c.card_faces.iter().find_map(|f| f.oracle_id.as_deref()))
}

/// Lowercase ASCII slug of a card name: `Jace, Memory Adept` → `jace-memory-adept`.
pub fn name_slug(name: &str) -> String {
    let mut s = String::new();
    for ch in name.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch);
        } else if !s.is_empty() && !s.ends_with('-') {
            s.push('-');
        }
    }
    s.trim_end_matches('-').to_string()
}

/// File stem for an Oracle card: `<name-slug>--<oracle_id>`. Unique per Oracle card, so reprints
/// in other sets map to the same file; the name keeps it greppable.
pub fn slug(c: &Card) -> String {
    format!("{}--{}", name_slug(&c.name), oracle_id(c).unwrap_or("no-oracle-id"))
}

fn field(out: &mut String, k: &str, v: &Option<String>) {
    if let Some(v) = v {
        let _ = writeln!(out, "{k}: {v}");
    }
}

/// Plain-text description of one card: everything needed to write its `.card` source.
pub fn render(r: &Raw) -> String {
    let c = &r.card;
    let mut out = String::new();
    // Set-independent on purpose: one description per Oracle card, shared by every printing.
    let _ = writeln!(out, "name: {}", c.name);
    let _ = writeln!(out, "oracle_id: {}", oracle_id(c).unwrap_or("(none)"));
    let _ = writeln!(out, "layout: {}", c.layout);
    let mut faces = vec![];
    if c.card_faces.is_empty() {
        faces.push(Face {
            name: c.name.clone(),
            oracle_id: c.oracle_id.clone(),
            mana_cost: c.mana_cost.clone(),
            type_line: c.type_line.clone(),
            oracle_text: c.oracle_text.clone(),
            power: c.power.clone(),
            toughness: c.toughness.clone(),
            loyalty: c.loyalty.clone(),
            defense: c.defense.clone(),
            color_indicator: c.color_indicator.clone(),
        });
    } else {
        faces.extend(c.card_faces.iter().cloned());
    }
    for (i, f) in faces.iter().enumerate() {
        if faces.len() > 1 {
            let _ = writeln!(out, "\n[face {}] {}", i + 1, f.name);
        }
        field(&mut out, "mana_cost", &f.mana_cost.clone().filter(|m| !m.is_empty()));
        field(&mut out, "type_line", &f.type_line);
        if let (Some(p), Some(t)) = (&f.power, &f.toughness) {
            let _ = writeln!(out, "power/toughness: {p}/{t}");
        }
        field(&mut out, "loyalty", &f.loyalty);
        field(&mut out, "defense", &f.defense);
        if let Some(ci) = &f.color_indicator {
            let _ = writeln!(out, "color_indicator: {}", ci.join(""));
        }
        let text = f.oracle_text.clone().unwrap_or_default();
        if text.is_empty() {
            let _ = writeln!(out, "oracle_text: (none)");
        } else {
            let _ = writeln!(out, "oracle_text:");
            for l in text.lines() {
                let _ = writeln!(out, "  {l}");
            }
        }
    }
    if !c.keywords.is_empty() {
        let _ = writeln!(out, "keywords: {}", c.keywords.join(", "));
    }
    let _ = writeln!(out, "\nengine triage (heuristic; `tcg check` is authoritative):");
    match &r.triage {
        Triage::Candidate => {
            let _ = writeln!(out, "  candidate: every line maps to a supported DSL construct");
        }
        Triage::Needs(n) => {
            for x in n {
                let _ = writeln!(out, "  needs {x}");
            }
        }
    }
    out
}

/// Set membership: `collector_number<TAB>oracle_id<TAB>name`, one printing per line.
pub fn set_list(raws: &[Raw]) -> String {
    let mut out = String::from("# collector_number\toracle_id\tname\n");
    for r in raws {
        let _ = writeln!(out, "{}\t{}\t{}", r.card.collector_number, oracle_id(&r.card).unwrap_or(""), r.card.name);
    }
    out
}

/// Markdown index of a set: one row per card.
pub fn index(raws: &[Raw], title: &str) -> String {
    let cands = raws.iter().filter(|r| r.triage == Triage::Candidate).count();
    let mut out = format!(
        "# {title}\n\nGenerated by `tcg scryfall extract`. {} cards, {cands} candidates for the current engine.\n\
         Card data from Scryfall (https://scryfall.com).\n\n| # | Card | Triage |\n|---|---|---|\n",
        raws.len()
    );
    for r in raws {
        let t = match &r.triage {
            Triage::Candidate => "**candidate**".to_string(),
            Triage::Needs(n) => n.join("; ").replace('|', "\\|"),
        };
        let _ =
            writeln!(out, "| {} | [{}](../raw/{}.txt) | {t} |", r.card.collector_number, r.card.name, slug(&r.card));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, cost: &str, ty: &str, text: &str, kws: &[&str]) -> Card {
        Card {
            name: name.into(),
            oracle_id: Some("00000000-0000-0000-0000-000000000001".into()),
            layout: "normal".into(),
            set: "tst".into(),
            collector_number: "1".into(),
            rarity: "common".into(),
            mana_cost: Some(cost.into()),
            type_line: Some(ty.into()),
            oracle_text: Some(text.into()),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            color_indicator: None,
            keywords: kws.iter().map(|s| s.to_string()).collect(),
            card_faces: vec![],
        }
    }

    #[test]
    fn triage_examples() {
        let bolt = card("Shock Wave", "{R}", "Instant", "Shock Wave deals 2 damage to any target.", &[]);
        assert_eq!(triage(&bolt), Triage::Candidate);
        let flyer = card("Air Thing", "{1}{U}", "Creature — Bird", "Flying, vigilance", &["Flying", "Vigilance"]);
        assert_eq!(triage(&flyer), Triage::Candidate);
        let regen = card(
            "Burny",
            "{1}{R}",
            "Instant",
            "Burny deals 3 damage to any target. A creature dealt damage this way can't be regenerated this turn.",
            &[],
        );
        assert!(matches!(triage(&regen), Triage::Needs(_)), "partial matches are not candidates (P1)");
        let elf = card("Elfy", "{G}", "Creature — Elf Druid", "{T}: Add {G}.", &[]);
        assert!(matches!(triage(&elf), Triage::Needs(n) if n[0].starts_with("activated")));
        let owl =
            card("Owl", "{2}{U}", "Creature — Bird", "Flying\nWhen this creature enters, draw a card.", &["Flying"]);
        assert_eq!(triage(&owl), Triage::Candidate);
        let reminder =
            card("Hasty", "{R}", "Creature — Goblin", "Haste (This creature can attack right away.)", &["Haste"]);
        assert_eq!(triage(&reminder), Triage::Candidate);
        let lifelink = card("Leech", "{B}", "Creature — Bat", "Flying, lifelink", &["Flying", "Lifelink"]);
        assert!(matches!(triage(&lifelink), Triage::Needs(n) if n == ["keyword `lifelink` (CR 702)"]));
    }

    #[test]
    fn slugs_and_encoding() {
        let c = card("Jace, Memory Adept", "", "", "", &[]);
        assert_eq!(slug(&c), "jace-memory-adept--00000000-0000-0000-0000-000000000001");
        assert_eq!(name_slug("Gideon's Lawkeeper"), "gideon-s-lawkeeper");
        assert_eq!(encode("set:m12 t:creature"), "set%3Am12%20t%3Acreature");
    }
}
