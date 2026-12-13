//! Running translated XMage card tests (`scripts/xmage-import.py`, `tcg xmage`): an outside
//! oracle written from real games (docs/archive/opinions/engine-and-calibration.md, review §4).
//!
//! A test sets up its players' zones exactly (two, or up to eight named A to H, in turn order; no
//! shuffle, no opening hands: `Options::scenario`),
//! performs its scripted actions when their player has priority (or declares) at the scripted
//! turn and step, answers choices and targets from the script, pays costs with what it has, stops
//! at the scripted point, and checks the assertions. XMage's turn 1 is player A's, as here (A is
//! P0 and starts). A disagreement is a triage item, not a verdict: the translation, the test's
//! assumptions about XMage defaults, or the engine can be wrong.

use std::collections::VecDeque;
use std::sync::Arc;

use tcg_kernel::{
    Audience, CardDb, DecisionKind, DeclareKind, Game, Limits, ObjectId, Options, PlayerId, PlayerSetup, Reason,
    Response, Setup, Step, TargetChoice,
};
use tcg_lang::Sx;

/// What happened to one test.
#[derive(Debug)]
pub enum Outcome {
    Pass,
    /// An assertion or a scripted action failed (the reasons).
    Fail(Vec<String>),
    /// The test uses cards the pool doesn't have (or gates): every one its players start with,
    /// in order, without repeats (so a test missing one card is its sole blocker).
    MissingCard(Vec<String>),
    /// The translator couldn't express part of it.
    Unsupported(String),
    /// The run didn't reach its stop point (a decision limit).
    Error(String),
    /// It failed after the runner had to guess a choice the test leaves to XMage's test player
    /// (a target with no scripted answer): not an engine disagreement until the guess matches.
    Ambiguous(Vec<String>),
}

#[derive(Debug, Clone)]
enum Tgt {
    Player(PlayerId),
    Card(String),
    /// Choose no (more) targets ("up to one", TARGET_SKIP).
    Skip,
}

#[derive(Debug)]
enum Act {
    Cast {
        card: String,
        targets: Vec<Tgt>,
        on_stack: Option<String>,
    },
    Land(String),
    /// An activated ability, found by the start of its rules text ("{T}: Add {R}", "{2}, {T}:",
    /// "Sacrifice", "Cycling", "Equip").
    Activate {
        text: String,
        targets: Vec<Tgt>,
    },
    /// `turn-face-up "Card"`: turn the face-down permanent that is this card face up, paying its
    /// morph, megamorph or disguise cost, or a manifested creature card's mana cost (116.2b
    /// special action; 702.37e, 702.168d, 701.40b).
    TurnFaceUp(String),
    Attack {
        card: String,
        defender: Defender,
    },
    Block {
        blocker: String,
        attacker: String,
    },
    /// A creature that must not be able to attack that turn: a failure if it is offered as an
    /// attacker when its player declares (an attack nobody declares offers it nowhere: a pass).
    /// With a defender, only an attack on that player or planeswalker is a failure (508.1c).
    CantAttack(String, Option<Defender>),
    Wait,
    /// waitStackResolved(…, true): until the object on top when it began has resolved.
    WaitOne(Option<ObjectId>),
    /// checkPlayableAbility: whether a cast ("Cast Name") or an ability is available now.
    Check {
        text: String,
        want: bool,
    },
    /// A mid-game check (checkPermanentCount, checkLife, …): an assertion when the player gets
    /// priority at that turn and step.
    Assert(Assert),
}

/// What a scripted attacker attacks: a player, or a planeswalker by name (508.1b).
#[derive(Debug)]
enum Defender {
    Player(PlayerId),
    Planeswalker(String),
}

#[derive(Debug)]
struct Action {
    turn: u32,
    step: Step,
    player: PlayerId,
    act: Act,
    done: bool,
}

#[derive(Debug, Clone)]
enum Choice {
    Yes,
    No,
    Name(String),
    /// `(choice P (player C))`: a player chosen, or attacked by a creature put onto the battlefield
    /// attacking (508.4).
    Player(PlayerId),
    /// `(choice P (planeswalker "Name"))`: the planeswalker such a creature attacks (508.4).
    Planeswalker(String),
    /// `(choice P 3)`: the answer to a number choice (X, an amount, a mode, an index).
    Number(u32),
    /// `(choice P done)`: stop an "up to" choice of objects.
    Done,
}

/// Who wrote the script, which decides what an unscripted choice gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// A translated XMage test (`target/xmage/tests.sx`): XMage's test player's defaults (an
    /// optional object choice takes the first object; cards put on top in the order offered).
    Xmage,
    /// One of our scenarios (`cards/scenarios`): an unscripted optional object choice stops
    /// (`Done`), and cards put on top of a library in any order keep their current order (401.4).
    Scenario,
}

/// One decision of a run: who was asked what, and the answer (the decision log).
#[derive(Debug, Clone)]
pub struct Asked {
    pub turn: u32,
    pub step: Step,
    pub decider: PlayerId,
    /// From the decision's kind and its `Reason` or `Purpose`: "sacrifice", "discard", "order-top",
    /// "player", "may", "target", "priority", …
    pub label: String,
    pub answer: String,
}

/// A run in full: its outcome, its decision log, and the scripted answers never used.
#[derive(Debug)]
pub struct Run {
    pub outcome: Outcome,
    pub log: Vec<Asked>,
    pub unused: Vec<String>,
}

#[derive(Debug)]
enum Assert {
    Life(PlayerId, i64),
    Permanents(PlayerId, Option<String>, usize),
    Graveyard(PlayerId, Option<String>, usize),
    Hand(PlayerId, Option<String>, usize),
    Exile(Option<PlayerId>, String, usize),
    Pt(PlayerId, String, i32, i32),
    Tapped(String, bool),
    Counters(String, String, u32),
    Has(PlayerId, String, String, bool),
    Type(String, String, bool),
    Subtype(String, String, bool),
    TappedCount(String, bool, usize),
    Library(PlayerId, usize),
    /// How many cards of that name are in the player's library (401.1).
    LibraryNamed(PlayerId, String, usize),
    /// The card at a position of the player's library: 1 the top, -1 the bottom (401.4).
    LibraryAt(PlayerId, i64, String),
    /// Counters of a kind on a player (122.1f poison, 107.14 energy).
    PlayerCounters(PlayerId, String, u32),
    /// 104.2a: the game is over and the player won.
    Won(PlayerId),
    /// 104.3, 800.4a: the player has lost (left the game).
    Lost(PlayerId),
    /// 104.4a: the game is a draw.
    Draw,
    /// The player was asked this kind of question (decision log): at least once, or exactly n times.
    /// A question is a run of decisions with the same decider and label (a sacrifice of two is one).
    Asked(PlayerId, String, Option<usize>),
    /// The players asked this kind of question, in order (101.4: APNAP for simultaneous choices).
    AskedOrder(String, Vec<PlayerId>),
    Damage(PlayerId, String, u32),
    Stack(usize),
    /// The mana value of each permanent with that name.
    ManaValue(String, u32),
    /// 726: who is the monarch (`None`: nobody).
    Monarch(Option<PlayerId>),
    /// 732.1: day, night, or neither (`None`).
    DayNight(Option<tcg_kernel::DayNight>),
    /// How many cards of that name (or any, `-`) the player owns in the command zone (408, 903.6).
    Command(PlayerId, Option<String>, usize),
    /// 903.10a: the combat damage the commander of that name has dealt to the player over the game.
    CommanderDamage(PlayerId, String, u32),
}

fn items(x: &Sx) -> &[Sx] {
    match x {
        Sx::List(v, _) => v,
        _ => &[],
    }
}

fn text(x: &Sx) -> Option<String> {
    match x {
        Sx::Str(s, _) | Sx::Atom(s, _) => Some(s.clone()),
        Sx::List(..) => None,
    }
}

/// The most players a test can name: A to H, A being P0 (the starting player), in turn order.
const PLAYER_NAMES: &str = "ABCDEFGH";

fn who(x: &Sx) -> Option<PlayerId> {
    let t = text(x)?;
    if t.len() != 1 {
        return None;
    }
    PLAYER_NAMES.find(t.as_str()).map(|i| PlayerId(i as u8))
}

/// How many players a test has: as many as the last player it names (an atom A–H anywhere in it),
/// and never fewer than two. A player it names without a `(player …)` form starts with nothing.
fn players_named(x: &Sx) -> usize {
    match x {
        Sx::Atom(..) => who(x).map_or(0, |p| p.0 as usize + 1),
        Sx::List(v, _) => v.iter().map(players_named).max().unwrap_or(0),
        Sx::Str(..) => 0,
    }
}

/// A defender: a player `C`, or `(planeswalker "Name")` (508.1b).
fn defender_of(x: &Sx) -> Option<Defender> {
    match x {
        Sx::List(v, _) if v.first().and_then(text).as_deref() == Some("planeswalker") => {
            v.get(1).and_then(text).map(Defender::Planeswalker)
        }
        _ => who(x).map(Defender::Player),
    }
}

fn step(x: &Sx) -> Option<Step> {
    Some(match text(x)?.as_str() {
        "untap" => Step::Untap,
        "upkeep" => Step::Upkeep,
        "draw" => Step::Draw,
        "precombat-main" => Step::PrecombatMain,
        "beginning-of-combat" => Step::BeginningOfCombat,
        "declare-attackers" => Step::DeclareAttackers,
        "declare-blockers" => Step::DeclareBlockers,
        "combat-damage" => Step::CombatDamage,
        "end-of-combat" => Step::EndOfCombat,
        "postcombat-main" => Step::PostcombatMain,
        "end" => Step::End,
        "cleanup" => Step::Cleanup,
        _ => return None,
    })
}

fn order(s: Step) -> usize {
    Step::TURN.iter().position(|&x| x == s).unwrap_or(0)
}

fn num<T: std::str::FromStr>(x: &Sx) -> Option<T> {
    text(x)?.parse().ok()
}

fn name_opt(x: &Sx) -> Option<String> {
    match x {
        Sx::Atom(a, _) if a == "-" => None,
        _ => text(x),
    }
}

/// Whether an object goes by this XMage name: its name, one half of a split name, or for a token
/// its name followed by " Token" (XMage names tokens "Angel Token").
fn names_match(g: &Game, o: ObjectId, n: &str) -> bool {
    // A face-down card in exile has no name (708.2); XMage's assertions are omniscient, so it is
    // named by its card (foretold cards, Praetor's Grasp).
    let v = g.view(Audience::Omniscient);
    if let Some(x) = v.exile.iter().find(|x| x.id == o && g.chars(o).is_none_or(|c| c.name.is_empty()))
        && let Some(d) = x.card.and_then(|c| g.db().get(c))
    {
        return d.name == n || d.name.split(" // ").any(|f| f == n);
    }
    let token = v.battlefield.iter().any(|x| x.id == o && x.token);
    g.chars(o).is_some_and(|c| {
        // 111.4: a token with no stated name is named for its subtypes ("Goblin Army"); ours may
        // carry a shorter name ("Army"), so the subtypes are accepted too.
        let by_subtypes = || {
            let mut words: Vec<String> = c
                .subtypes
                .iter()
                .map(|s| {
                    let mut ch = s.chars();
                    ch.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + ch.as_str())
                })
                .collect();
            words.sort();
            let mut want: Vec<String> = n.trim_end_matches(" Token").split(' ').map(String::from).collect();
            want.sort();
            !words.is_empty() && words == want
        };
        c.name == n
            || c.name.split(" // ").any(|h| h == n)
            // XMage names a Room permanent by its card's full name, whatever is unlocked.
            || (n.contains(" // ") && g.db().get(c.card).is_some_and(|d| d.name == n))
            || (token && (n.strip_suffix(" Token") == Some(c.name.as_str()) || by_subtypes()))
    })
}

/// XMage's unlock "ability" text: "{U}: Unlock the left half." (0) or "… right half." (1).
fn unlock_text(text: &str) -> Option<u8> {
    let t = norm(text);
    if t.ends_with("unlocktheleft half.".replace(' ', "").as_str()) {
        Some(0)
    } else if t.ends_with("unlocktherighthalf.") {
        Some(1)
    } else {
        None
    }
}

/// Whether a response plays the land named `n`: a land card, or a modal double-faced card's
/// back face played as a land (712.8b).
fn land_named(g: &Game, r: &Response, n: &str) -> bool {
    match r {
        Response::PlayLand(o) => names_match(g, *o, n),
        Response::PlayLandBack(o) => {
            let v = g.view(Audience::Omniscient);
            let mut zones = v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)).chain(&v.exile);
            let card = zones.find(|x| x.id == *o).and_then(|x| x.card);
            card.and_then(|c| g.db().get(c)).and_then(|d| d.back.as_ref()).is_some_and(|b| b.name == n)
        }
        _ => false,
    }
}

/// Whether a response turns face up the face-down permanent that is the card named `n` (a
/// face-down permanent has no name, 708.2: it is named by its card, as the scripts are omniscient).
fn face_up_named(g: &Game, r: &Response, n: &str) -> bool {
    let Response::TurnFaceUp(o) = r else { return false };
    let v = g.view(Audience::Omniscient);
    let card = v.battlefield.iter().find(|x| x.id == *o).and_then(|x| x.card);
    card.and_then(|c| g.db().get(c)).is_some_and(|d| d.name == n || d.name.split(" // ").any(|f| f == n))
}

/// Whether a response is XMage's "{2}{W}{W}: Turn this face-down permanent face up.": turning
/// face up a face-down permanent whose cost to turn it is the one before the colon (116.2b).
fn face_up_text(g: &Game, r: &Response, text: &str) -> bool {
    let Response::TurnFaceUp(o) = r else { return false };
    let Some((cost, effect)) = text.split_once(':') else { return false };
    norm(effect).starts_with("turnthisface-downpermanentfaceup")
        && g.face_up_cost(*o)
            .is_some_and(|(c, _)| norm(&cost_text(&c)) == norm(cost) || same_cost(&cost_text(&c), cost))
}

/// Whether the object is an adventurer card whose Adventure is named `n` (716).
fn adventure_named(g: &Game, o: ObjectId, n: &str) -> bool {
    // Any zone the card may be cast from: hand, exile, the top of a library (Melek).
    let card = g.chars(o).map(|c| c.card);
    card.and_then(|c| g.db().get(c)).and_then(|d| d.adventure.as_ref()).is_some_and(|a| a.name == n)
}

/// Whether the object is a double-faced card whose back face is named `n` (712.8a: "… using Disturb" casts it
/// transformed).
fn back_named(g: &Game, o: ObjectId, n: &str) -> bool {
    let v = g.view(Audience::Omniscient);
    let mut zones = v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)).chain(&v.exile);
    let card = zones.find(|x| x.id == o).and_then(|x| x.card);
    card.and_then(|c| g.db().get(c)).and_then(|d| d.back.as_ref()).is_some_and(|b| b.name == n)
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

fn mana_text(m: &tcg_ir::ManaCost) -> String {
    let mut s = "{X}".repeat(m.x as usize);
    if m.generic > 0 || m == &tcg_ir::ManaCost::default() {
        s.push_str(&format!("{{{}}}", m.generic));
    }
    s.push_str(&"{C}".repeat(m.colorless as usize));
    s.push_str(&"{S}".repeat(m.snow as usize));
    let w = |c: usize| "WUBRG".chars().nth(c).unwrap_or('C');
    for (k, n) in m.colored.iter().enumerate() {
        s.push_str(&format!("{{{}}}", w(k)).repeat(*n as usize));
    }
    for (k, n) in m.phyrexian.iter().enumerate() {
        s.push_str(&format!("{{{}/P}}", w(k)).repeat(*n as usize));
    }
    for (k, &(a, b)) in tcg_ir::HYBRID_PAIRS.iter().enumerate() {
        s.push_str(&format!("{{{}/{}}}", w(a as usize), w(b as usize)).repeat(m.hybrid[k] as usize));
    }
    for (k, n) in m.twobrid.iter().enumerate() {
        s.push_str(&format!("{{2/{}}}", w(k)).repeat(*n as usize));
    }
    s
}

/// An activated ability's cost as Oracle text, near enough to compare with XMage's prefixes.
fn cost_text(c: &tcg_ir::Cost) -> String {
    use tcg_ir::CostPart::*;
    // "Waterbend {N}" (701.67a): its generic mana is printed with it, not with the cost's mana.
    let mut mana = c.mana;
    let mut out: Vec<String> = Vec::new();
    for p in &c.parts {
        if let Waterbend(e) = p {
            let n = match e {
                tcg_ir::Expr::Int(n) => *n as u32,
                _ => 0,
            };
            if let Some(m) = mana.as_mut() {
                m.generic = m.generic.saturating_sub(n);
                if *e == tcg_ir::Expr::X {
                    m.x = m.x.saturating_sub(1);
                }
            }
            out.push(if *e == tcg_ir::Expr::X { "Waterbend {X}".into() } else { format!("Waterbend {{{n}}}") });
        }
    }
    let bent = !out.is_empty();
    let mana_part = mana.filter(|m| !bent || m.mana_value() > 0 || m.x > 0).map(|m| mana_text(&m));
    out.splice(0..0, mana_part);
    for p in &c.parts {
        if matches!(p, Waterbend(_)) {
            continue;
        }
        out.push(match p {
            Tap => "{T}".into(),
            Sacrifice { .. } => "Sacrifice".into(),
            Discard { .. } => "Discard".into(),
            ExileFrom { .. } | ExileX { .. } | Materials { .. } => "Exile".into(),
            CollectEvidence(_) => "Collect evidence".into(),
            Behold { .. } => "Behold".into(),
            PayLife(k) => format!("Pay {k} life"),
            PayEnergy(_) => "Pay".into(),
            Loyalty(k) if *k > 0 => format!("+{k}"),
            Loyalty(k) => format!("{k}"),
            LoyaltyMinusX => "-X".into(),
            RemoveCounters { .. } | RemoveFrom { .. } => "Remove".into(),
            OneOf(ways) => ways.iter().map(cost_text).collect::<Vec<_>>().join(" or "),
            ReturnToHand { .. } => "Return".into(),
            // "Tap ten untapped Elves you control" (Lathril): one word, matched by prefix.
            TapUntapped { .. } | TapPower { .. } => "Tap".into(),
            // A computed mana part (Pteramander's reduced {7}): any printed mana.
            GenericMana(_) | Mana(_) => "Mana".into(),
            other => format!("{other:?}").split([' ', '{', '(']).next().unwrap_or("").to_string(),
        });
    }
    out.join(", ")
}

/// Whether activated ability `ability` of `card` is the one XMage names by `text`: the part
/// before the colon is its cost; without a colon, the start of its cost, or a keyword's name
/// (the keyword abilities' holder cards are named "keyword NAME"); "Equip" an attaching ability.
/// The index of a Phyrexian mana part of the cost being paid, if one is owed.
fn phyrexian_part(g: &Game) -> Option<u32> {
    match g.decision_context()? {
        tcg_kernel::DecisionContext::Pay { parts, .. } => {
            parts.iter().find(|(_, p)| matches!(p, tcg_ir::CostPart::Phyrexian(_))).map(|(i, _)| *i)
        }
        _ => None,
    }
}

/// Whether the spell being cast has entwine's modes (`choose-one :entwine`, 702.42a).
fn entwined_spell(g: &Game) -> bool {
    let Some(tcg_kernel::DecisionContext::Cast { card, ability: None, .. }) = g.decision_context() else {
        return false;
    };
    g.db()
        .get(card)
        .is_some_and(|d| d.abilities.iter().any(|a| matches!(a, tcg_ir::Ability::Spell(p) if p.header.entwine)))
}

/// 700.2d: the written mode of each copy of the spell being cast's modes, when a mode may be chosen more
/// than once (`Header::mode_of`); empty otherwise.
fn spell_mode_of(g: &Game) -> Vec<u8> {
    let Some(tcg_kernel::DecisionContext::Cast { card, ability: None, .. }) = g.decision_context() else {
        return Vec::new();
    };
    g.db()
        .get(card)
        .and_then(|d| {
            d.abilities.iter().find_map(|a| match a {
                tcg_ir::Ability::Spell(p) if !p.header.mode_of.is_empty() => Some(p.header.mode_of.clone()),
                _ => None,
            })
        })
        .unwrap_or_default()
}

/// The scripted written modes ("mode=3" three times) as a set of copies: each the next copy of its mode.
fn copies_mask(mode_of: &[u8], ns: &[u32]) -> Option<u32> {
    let mut mask = 0u32;
    for &n in ns {
        let k = (0..mode_of.len()).find(|&k| u32::from(mode_of[k]) == n && mask >> k & 1 == 0)?;
        mask |= 1 << k;
    }
    Some(mask)
}

fn ability_matches(
    db: &CardDb,
    card: tcg_kernel::CardId,
    ability: u16,
    text: &str,
    instance: Option<&tcg_ir::Cost>,
) -> bool {
    let Some(d) = db.get(card) else { return false };
    // "Power-up &mdash; {4}{W}", "<i>Delirium</i> &mdash; {2}{G}{G}:": a word naming the ability (a marker
    // or an ability word, XMage's HTML dash) before its cost: the cost names it.
    let decoded = text.replace("&mdash;", "—");
    let t = match decoded.split_once('—') {
        Some((pre, post)) if !pre.contains('{') && post.trim_start().starts_with('{') => post.trim(),
        _ => text.trim(),
    };
    if let Some(k) = d.name.strip_prefix("keyword ") {
        // XMage names an ability by its text or a start of it ("Fore" for "Foretell {1}{U}").
        let (k, t) = (norm(&k.replace('-', " ")), norm(t));
        // 702.29e: typecycling is named by its type ("Basic landcycling", "Swampcycling {2}").
        if k == "typecycling" && t.contains("cycling") && !t.starts_with("cycling") {
            return true;
        }
        // "Equip {2}", "Equip legendary creature {3}" (702.6c): told apart by the instance's cost.
        if t.starts_with("equip") && k.starts_with("equip") {
            // (`norm` drops spaces: the printed cost is the mana symbols ending the text.)
            let printed = t.find('{').map(|i| &t[i..]).filter(|m| m.ends_with('}'));
            return printed.is_none_or(|m| instance.is_none_or(|c| norm(&cost_text(c)) == m));
        }
        // "{5}:": a keyword's ability XMage names by its cost, not by the keyword: one after its first
        // (reconfigure's unattach ability, 702.151a; its attach ability is "Reconfigure").
        if let Some(printed) = t.strip_suffix(':').filter(|m| m.starts_with('{') && m.ends_with('}')) {
            return ability > 0 && instance.is_some_and(|c| norm(&cost_text(c)) == norm(printed));
        }
        return !t.is_empty() && (t.starts_with(&k) || k.starts_with(&t));
    }
    let Some(tcg_ir::Ability::Activated { cost, program, .. }) =
        d.abilities.get(ability as usize).map(|a| a.unhidden())
    else {
        return false;
    };
    // An ability word in italics ("<i>Parley"): we keep no ability words (207.2c, they have no
    // rules meaning), so it names the card's activated ability when it has only one.
    if t.starts_with("<i>") && !t.contains(':') {
        let activated =
            d.abilities.iter().filter(|a| matches!(a.unhidden(), tcg_ir::Ability::Activated { .. })).count();
        return activated == 1;
    }
    let ours = norm(&cost_text(cost));
    // "Craft" (702.167a): the ability the keyword compiles to, named by the keyword.
    if norm(t).starts_with("craft") {
        return program.body.iter().any(|s| matches!(s, tcg_ir::Stmt::Verb(tcg_ir::Verb::CraftReturn(..))));
    }
    if norm(t).starts_with("equip") {
        return format!("{program:?}").contains("Attach")
            && t.split_whitespace().nth(1).is_none_or(|m| ours == norm(m));
    }
    match t.split_once(':') {
        Some((c, effect)) => (ours == norm(c) || same_cost(&cost_text(cost), c)) && adds_mana_of(program, effect),
        // Only the cost, or its start ("{2}, {T}, Sacrifice a creature" is all of ours).
        // A start made only of mana symbols ("{7}" for Pteramander's "{7}{U}") names an ability
        // whose cost has a computed mana part.
        None => {
            !norm(t).is_empty()
                && (ours.starts_with(&norm(t))
                    || same_cost(&cost_text(cost), t)
                    || (t.starts_with('{')
                        && t.split_inclusive('}').all(|s| s.starts_with('{') && s != "{T}" && s != "{Q}")
                        && cost
                            .parts
                            .iter()
                            .any(|p| matches!(p, tcg_ir::CostPart::GenericMana(_) | tcg_ir::CostPart::Mana(_)))))
        }
    }
}

/// The mana specs a program adds directly (not inside a condition).
fn mana_specs(program: &tcg_ir::Program) -> Vec<&tcg_ir::ManaSpec> {
    program
        .body
        .iter()
        .filter_map(|s| match s {
            tcg_ir::Stmt::Verb(tcg_ir::Verb::AddMana { mana, .. }) => Some(mana),
            _ => None,
        })
        .collect()
}

/// The colors (W U B R G as bits 0..5, colorless 5) a spec can add.
fn spec_mask(m: &tcg_ir::ManaSpec) -> u8 {
    match m {
        tcg_ir::ManaSpec::Exactly(c) => {
            // (Colorless mana added is the cost's generic part.)
            let colorless = c.colorless + c.generic > 0;
            (0..5).filter(|&k| c.colored[k] > 0).fold(u8::from(colorless) << 5, |a, k| a | 1 << k)
        }
        tcg_ir::ManaSpec::OneOf(cs) => cs.iter().fold(0, |a, c| a | 1 << c),
        tcg_ir::ManaSpec::Identity(_) | tcg_ir::ManaSpec::ColorsOf(_) => 0b11111,
        tcg_ir::ManaSpec::CouldProduce { .. } | tcg_ir::ManaSpec::TappedFor(_) | tcg_ir::ManaSpec::Colors(_) => {
            0b111111
        }
    }
}

/// Whether an ability's program can be the effect text names: "Add {R}" isn't an ability that adds {C}
/// (a painland's two abilities have the same cost). Any other text, or a program that adds no mana
/// directly, isn't compared.
fn adds_mana_of(program: &tcg_ir::Program, effect: &str) -> bool {
    let first = effect.trim().split('.').next().unwrap_or("");
    let specs = mana_specs(program);
    if !first.starts_with("Add") || specs.is_empty() {
        return true;
    }
    let ours = specs.iter().fold(0, |a, m| a | spec_mask(m));
    if first.contains("any color") {
        return ours & 0b11111 == 0b11111;
    }
    let named = first
        .split('{')
        .skip(1)
        .filter_map(|s| s.split('}').next())
        .filter_map(|s| "WUBRGC".find(s))
        .fold(0u8, |a, i| a | 1 << i);
    // "{T}: Add {C}{C}" isn't "{T}: Add {C}" (Sol Ring's beside Urza's Saga's).
    let symbols = first.matches('{').count() as u32;
    let exact = |m: &&tcg_ir::ManaSpec| matches!(m, tcg_ir::ManaSpec::Exactly(c) if c.mana_value() != symbols);
    named & !ours == 0 && (first.contains(" or ") || first.contains("for each") || !specs.iter().all(exact))
}

/// Two costs as Oracle text, compared part by part: mana symbols in any order (XMage prints
/// Oracle's order, `cost_text` W U B R G: Alchemist's Refuge's "{G}{U}, {T}"), and a computed
/// mana part ("Mana": Flying Drone's reduced cost) matching any mana.
fn same_cost(ours: &str, theirs: &str) -> bool {
    let parts = |s: &str| -> Vec<String> {
        let mut v: Vec<String> = s
            .split(',')
            .map(|p| {
                let p = norm(p);
                if p.starts_with('{') && !p.contains("{t}") && !p.contains("{q}") {
                    // A hybrid symbol's halves too: Oracle's "{G/U}" is `cost_text`'s "{U/G}".
                    let half = |s: &str| {
                        let mut h: Vec<&str> = s.trim_matches(['{', '}']).split('/').collect();
                        h.sort();
                        h.join("/")
                    };
                    let mut sym: Vec<String> = p.split_inclusive('}').map(|s| format!("{{{}}}", half(s))).collect();
                    sym.sort();
                    sym.concat()
                } else {
                    p
                }
            })
            .filter(|p| !p.is_empty())
            .collect();
        v.sort();
        v
    };
    let (a, b) = (parts(ours), parts(theirs));
    if a == b {
        return true;
    }
    // Part by part: a computed mana part ("mana") matches any printed mana; our other parts are
    // one word ("sacrifice", "remove") and match XMage's longer text by prefix ("Sacrifice
    // {this}", "Sacrifice a creature", "Remove three spore counters from {this}").
    if a.len() != b.len() {
        return false;
    }
    let mana = |p: &str| p.starts_with('{') && !p.contains("{t}") && !p.contains("{q}");
    let mut left: Vec<&String> = b.iter().collect();
    for p in &a {
        let hit = left.iter().position(|q| {
            if p == "mana" {
                mana(q)
            } else if p.starts_with('{') {
                *q == p
            } else {
                q.starts_with(p.as_str())
            }
        });
        match hit {
            Some(i) => {
                left.remove(i);
            }
            None => return false,
        }
    }
    true
}

/// A name with its accents folded (XMage's "Oath of Lim-Dul" is Oracle's "Lim-Dûl").
fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

/// The tests' text with XMage's unaccented card names spelled as Oracle does ("Barad-dûr").
pub fn spelled(db: &CardDb, mut src: String) -> String {
    for c in (0..db.len()).map(tcg_kernel::CardId) {
        if let Some(d) = db.get(c)
            && let plain = fold(&d.name)
            && plain != d.name
        {
            src = src.replace(&format!("\"{plain}\""), &format!("\"{}\"", d.name));
        }
    }
    src
}

/// The test's name (its first argument).
pub fn test_name(form: &Sx) -> String {
    items(form).get(1).and_then(text).unwrap_or_default()
}

/// Run one `(test …)` form against the card pool in `db`, written in `dialect`.
pub fn run(db: &Arc<CardDb>, form: &Sx, dialect: Dialect) -> Outcome {
    run_full(db, form, dialect).outcome
}

/// What a decision is about, for the decision log and `(assert asked …)`: the purpose of the
/// objects chosen ("sacrifice", "discard", "put-into-graveyard"), else the reason in kebab case
/// ("order-top", "may", "choose-x", "legend-rule"), else the kind ("player", "target", "attacking").
pub fn label(k: &DecisionKind) -> String {
    // "PutInto(Graveyard)" → "put-into-graveyard"; "LegendRule" → "legend-rule".
    let kebab = |s: &str| {
        let mut out = String::new();
        for c in s.chars() {
            if c.is_ascii_uppercase() || c == '(' {
                if !out.is_empty() && !out.ends_with('-') {
                    out.push('-');
                }
                if c != '(' {
                    out.push(c.to_ascii_lowercase());
                }
            } else if c.is_alphanumeric() {
                out.push(c);
            }
        }
        out
    };
    let reason = |r: &Reason, plain: &str| -> String {
        match r {
            Reason::For(p) => kebab(&format!("{p:?}")),
            Reason::Order { bottom: Some(false) } => "order-top".into(),
            Reason::Order { bottom: Some(true) } => "order-bottom".into(),
            Reason::Order { bottom: None } => "order".into(),
            Reason::Effect => plain.into(),
            r => {
                let d = format!("{r:?}");
                kebab(d.split([' ', '(', '{']).next().unwrap_or(""))
            }
        }
    };
    match k {
        DecisionKind::Priority => "priority".into(),
        DecisionKind::ManaAbilities => "mana".into(),
        DecisionKind::Pay { .. } => "pay".into(),
        DecisionKind::Declare(DeclareKind::Attackers) => "attackers".into(),
        DecisionKind::Declare(DeclareKind::Blockers) => "blockers".into(),
        DecisionKind::ChooseTarget { .. } => "target".into(),
        DecisionKind::Attacking { .. } => "attacking".into(),
        DecisionKind::ChoosePlayer { reason: r, .. } => reason(r, "player"),
        DecisionKind::YesNo { reason: r } => reason(r, "yes-no"),
        DecisionKind::ChooseObject { reason: r, .. } => reason(r, "choose"),
        DecisionKind::ChooseNumber { reason: r, .. } => reason(r, "number"),
    }
}

/// The questions of a log with that label: runs of decisions with the same decider and label
/// (choosing two objects is one question), as their deciders in order.
fn questions(log: &[Asked], label: &str) -> Vec<PlayerId> {
    let mut out = Vec::new();
    let mut prev: Option<(PlayerId, &str)> = None;
    for a in log {
        if a.label == label && prev != Some((a.decider, a.label.as_str())) {
            out.push(a.decider);
        }
        prev = Some((a.decider, a.label.as_str()));
    }
    out
}

/// A response in words, for the decision log: objects by name.
fn describe(g: &Game, r: &Response) -> String {
    let name = |o: &ObjectId| g.chars(*o).map_or_else(|| format!("{o:?}"), |c| format!("{:?}", c.name));
    match r {
        Response::Object(o) | Response::Target(TargetChoice::Object(o)) => name(o),
        Response::Player(p) | Response::Target(TargetChoice::Player(p)) => player_name(*p).to_string(),
        other => format!("{other:?}"),
    }
}

/// A player by the letter scripts name them with (A is P0).
fn player_name(p: PlayerId) -> char {
    PLAYER_NAMES.chars().nth(p.0 as usize).unwrap_or('?')
}

/// Run one `(test …)` form, returning its decision log and unused answers with the outcome.
pub fn run_full(db: &Arc<CardDb>, form: &Sx, dialect: Dialect) -> Run {
    let mut log: Vec<Asked> = Vec::new();
    let mut unused: Vec<String> = Vec::new();
    let outcome = run_logged(db, form, dialect, &mut log, &mut unused);
    Run { outcome, log, unused }
}

fn run_logged(
    db: &Arc<CardDb>,
    form: &Sx,
    dialect: Dialect,
    log: &mut Vec<Asked>,
    unused: &mut Vec<String>,
) -> Outcome {
    let parts = items(form);
    let players = players_named(form).max(2);
    let mut sides: Vec<PlayerSetup> = (0..players).map(|_| PlayerSetup::deck(Vec::new())).collect();
    let mut actions: Vec<Action> = Vec::new();
    let mut choices: Vec<VecDeque<Choice>> = vec![VecDeque::new(); players];
    let mut targets: Vec<VecDeque<Tgt>> = vec![VecDeque::new(); players];
    let mut asserts: Vec<Assert> = Vec::new();
    let mut stop = (2u32, Step::Untap);
    // A player has a commander: the Commander variant (903), its decks not checked (903.5).
    let mut commander = false;
    let id = |n: &str| -> Result<tcg_kernel::CardId, Outcome> {
        match db.find(n) {
            Some(c) if db.support(c).is_some_and(|s| s.is_ok()) => Ok(c),
            _ => Err(Outcome::MissingCard(vec![n.to_string()])),
        }
    };
    let tgt = |x: &Sx| -> Option<Tgt> {
        match x {
            Sx::List(v, _) if v.first().and_then(text).as_deref() == Some("player") => {
                v.get(1).and_then(who).map(Tgt::Player)
            }
            Sx::List(v, _) if v.first().and_then(text).as_deref() == Some("skip") => Some(Tgt::Skip),
            _ => text(x).map(Tgt::Card),
        }
    };
    let mut missing: Vec<String> = Vec::new();
    for f in &parts[2..] {
        let l = items(f);
        let head = l.first().and_then(text).unwrap_or_default();
        match head.as_str() {
            "unsupported" => return Outcome::Unsupported(l.get(1).and_then(text).unwrap_or_default()),
            "player" => {
                let Some(p) = l.get(1).and_then(who) else { return Outcome::Unsupported("player".into()) };
                let s = &mut sides[p.0 as usize];
                let mut library: Vec<tcg_kernel::CardId> = Vec::new();
                let mut filler = true;
                for z in &l[2..] {
                    let zl = items(z);
                    let zone = zl.first().and_then(text).unwrap_or_default();
                    let mut cards = Vec::new();
                    for n in &zl[1..] {
                        match id(&text(n).unwrap_or_default()) {
                            Ok(c) => cards.push(c),
                            // Every missing card is listed, not only the first.
                            Err(Outcome::MissingCard(v)) => {
                                for c in v {
                                    if !missing.contains(&c) {
                                        missing.push(c);
                                    }
                                }
                            }
                            Err(o) => return o,
                        }
                    }
                    match zone.as_str() {
                        "hand" => s.hand = cards,
                        "battlefield" => s.battlefield = cards,
                        "graveyard" => s.graveyard = cards,
                        "exile" => s.exile = cards,
                        "library" => library = cards,
                        // 903.3, 903.6: this player's commander (two: partners), in the command
                        // zone; the game is then a Commander game (903.7: 40 life).
                        "commander" => {
                            s.commanders = cards;
                            commander = true;
                        }
                        "no-library" => filler = false,
                        _ => return Outcome::Unsupported(format!("zone {zone}")),
                    }
                }
                // XMage's default library (a deck file) stands behind the added cards: basic lands
                // here; the added cards go on top, the last added on top.
                let mut deck: Vec<tcg_kernel::CardId> = if filler {
                    match id("Mountain") {
                        Ok(m) => vec![m; 40],
                        Err(o) => return o,
                    }
                } else {
                    Vec::new()
                };
                deck.extend(library);
                s.deck = deck;
            }
            "action" => {
                let (Some(turn), Some(st), Some(player)) =
                    (l.get(1).and_then(num::<u32>), l.get(2).and_then(step), l.get(3).and_then(who))
                else {
                    return Outcome::Unsupported("action".into());
                };
                let kind = l.get(4).and_then(text).unwrap_or_default();
                let arg = |i: usize| l.get(i).and_then(text).unwrap_or_default();
                let act = match kind.as_str() {
                    "cast" => {
                        if let Err(o) = id(arg(5)
                            .trim_end_matches(" using Prototype")
                            .trim_end_matches(" using Morph")
                            .trim_end_matches(" using Disguise")
                            .trim_end_matches(" using bestow")
                            .trim_end_matches(" using Disturb")
                            .trim_end_matches(" with overload")
                            .trim_end_matches(" with Warp")
                            .trim_end_matches(" with Blitz")
                            .trim_end_matches(" with Dash")
                            .trim_end_matches(" with Sneak")
                            .trim_end_matches(" with Impending"))
                        {
                            return o;
                        }
                        let ts = l.get(6).map(|x| items(x).iter().filter_map(tgt).collect()).unwrap_or_default();
                        let on_stack = l.get(7).and_then(|x| items(x).get(1)).and_then(text);
                        Act::Cast { card: arg(5), targets: ts, on_stack }
                    }
                    "land" => Act::Land(arg(5)),
                    "turn-face-up" => Act::TurnFaceUp(arg(5)),
                    // XMage casts some spells through an "activate" step ("Cast Abolish"): a cast.
                    "activate" if arg(5).starts_with("Cast ") => {
                        let card = arg(5)["Cast ".len()..].to_string();
                        if let Err(o) = id(card.trim_end_matches(" with overload").trim_end_matches(" using Disturb")) {
                            return o;
                        }
                        let ts = l.get(6).map(|x| items(x).iter().filter_map(tgt).collect()).unwrap_or_default();
                        Act::Cast { card, targets: ts, on_stack: None }
                    }
                    "activate" => Act::Activate {
                        text: arg(5),
                        targets: l.get(6).map(|x| items(x).iter().filter_map(tgt).collect()).unwrap_or_default(),
                    },
                    // The defender: a player, `(planeswalker "Name")`, or by default the next player
                    // in turn order (with two, the opponent).
                    "attack" => {
                        let defender = match l.get(6) {
                            Some(x) => match defender_of(x) {
                                Some(d) => d,
                                None => return Outcome::Unsupported("attack defender".into()),
                            },
                            None => Defender::Player(PlayerId(((player.0 as usize + 1) % players) as u8)),
                        };
                        Act::Attack { card: arg(5), defender }
                    }
                    "block" => Act::Block { blocker: arg(5), attacker: arg(6) },
                    // `cant-attack "Card" C` / `(planeswalker "X")`: not that defender (508.1c).
                    "cant-attack" => {
                        let defender = match l.get(6) {
                            None => None,
                            Some(x) => match defender_of(x) {
                                Some(d) => Some(d),
                                None => return Outcome::Unsupported("cant-attack defender".into()),
                            },
                        };
                        Act::CantAttack(arg(5), defender)
                    }
                    "wait" => Act::Wait,
                    "wait-one" => Act::WaitOne(None),
                    "check" => Act::Check { text: arg(5), want: arg(6) == "yes" },
                    _ => return Outcome::Unsupported(format!("action {kind}")),
                };
                actions.push(Action { turn, step: st, player, act, done: false });
            }
            "choice" => {
                let Some(p) = l.get(1).and_then(who) else { return Outcome::Unsupported("choice".into()) };
                if l.len() < 3 {
                    return Outcome::Unsupported("choice".into());
                }
                // `(choice P "a" "b")`: several answers, queued in order.
                for x in &l[2..] {
                    let c = match x {
                        Sx::Atom(a, _) if a == "yes" => Choice::Yes,
                        Sx::Atom(a, _) if a == "no" => Choice::No,
                        Sx::Atom(a, _) if a == "done" => Choice::Done,
                        // A bare integer: a number choice's answer (XMage's "X=2" is a string).
                        Sx::Atom(a, _) if a.parse::<u32>().is_ok() => Choice::Number(a.parse().expect("checked")),
                        Sx::List(v, _) if v.first().and_then(text).as_deref() == Some("player") => {
                            match v.get(1).and_then(who) {
                                Some(q) => Choice::Player(q),
                                None => return Outcome::Unsupported("choice (player)".into()),
                            }
                        }
                        Sx::List(v, _) if v.first().and_then(text).as_deref() == Some("planeswalker") => {
                            match v.get(1).and_then(text) {
                                Some(n) => Choice::Planeswalker(n),
                                None => return Outcome::Unsupported("choice (planeswalker)".into()),
                            }
                        }
                        Sx::List(..) => return Outcome::Unsupported("choice".into()),
                        // XMage's setChoice(player, "Yes") written as a string.
                        x if text(x).is_some_and(|t| t.eq_ignore_ascii_case("yes")) => Choice::Yes,
                        x if text(x).is_some_and(|t| t.eq_ignore_ascii_case("no")) => Choice::No,
                        x => Choice::Name(text(x).unwrap_or_default()),
                    };
                    // "A^B": XMage's several picks in one choice ("Goblin Piker^Savannah"), queued as
                    // one name each.
                    match c {
                        Choice::Name(n) if n.contains('^') => {
                            choices[p.0 as usize].extend(n.split('^').map(|x| Choice::Name(x.to_string())))
                        }
                        c => choices[p.0 as usize].push_back(c),
                    }
                }
            }
            "target" => {
                let Some(p) = l.get(1).and_then(who) else { return Outcome::Unsupported("target".into()) };
                targets[p.0 as usize].extend(l[2..].iter().filter_map(tgt));
            }
            "check" => {
                let (Some(turn), Some(st), Some(player), Some(a)) = (
                    l.get(1).and_then(num::<u32>),
                    l.get(2).and_then(step),
                    l.get(3).and_then(who),
                    l.get(4).and_then(|x| parse_assert(items(x))),
                ) else {
                    return Outcome::Unsupported("check".into());
                };
                actions.push(Action { turn, step: st, player, act: Act::Assert(a), done: false });
            }
            "stop" => {
                let (Some(t), Some(s)) = (l.get(1).and_then(num::<u32>), l.get(2).and_then(step)) else {
                    return Outcome::Unsupported("stop".into());
                };
                stop = (t, s);
            }
            "assert" => {
                let k = l.get(1).and_then(text).unwrap_or_default();
                let a = parse_assert(l);
                match a {
                    Some(a) => asserts.push(a),
                    None => return Outcome::Unsupported(format!("assert {k}")),
                }
            }
            _ => return Outcome::Unsupported(format!("form {head}")),
        }
    }
    if !missing.is_empty() {
        return Outcome::MissingCard(missing);
    }
    let setup = Setup {
        players: sides,
        seed: 1,
        limits: Limits::default(),
        options: Options {
            scenario: true,
            commander: commander.then_some(tcg_kernel::CommanderOptions {
                check_decks: false,
                ..tcg_kernel::CommanderOptions::default()
            }),
            ..Options::default()
        },
    };
    let mut g = match Game::new(db.clone(), setup) {
        Ok(g) => g,
        Err(e) => return Outcome::Error(format!("setup: {e:?}")),
    };
    // The runtime invariants after every action (master plan step 6): a violation is an error.
    g.set_checked(true);
    let mut fails: Vec<String> = Vec::new();
    let mut casting: VecDeque<Tgt> = VecDeque::new();
    let mut buf: Vec<Response> = Vec::new();
    let mut n = 0u32;
    // The largest X that could be paid, learned by retrying (XMage takes the largest it can pay),
    // and the X last chosen and the action being cast with it.
    let mut x_cap: Option<u32> = None;
    let mut last_x: Option<u32> = None;
    let mut casting_action: Option<usize> = None;
    // The last answer was an X: a priority decision right after it means the cast was rolled
    // back (no legal target for that X, 601.2c), so it is retried with a smaller X.
    let mut after_x = false;
    // An "any number" object choice being answered from the scripted targets: when they run out,
    // XMage's test player stops (Plow Through Reito's "up to" lands; surveil's graveyard).
    let mut picking_targets = false;
    // The name last scripted in a run of object choices: one name for a choice of several
    // ("sacrifice two permanents", choice "Mountain") keeps choosing that name while it can.
    let mut last_pick: Option<String> = None;
    // A target was chosen with no scripted answer (XMage's test player decides those itself).
    let mut guessed = false;
    // The face a scripted cast asked for ("Treats to Share" is Curious Pair's Adventure).
    let mut face_want: Option<tcg_kernel::CastFace> = None;
    // A scripted cast face down ("… using Morph").
    let mut down_want = false;
    // Whose choices the runner put "Cast with alternative cost" in front of (a cast "with Warp").
    let mut alt_pushed: Option<PlayerId> = None;
    // TCG_XMAGE_TRACE=1: every decision and the answer given.
    let trace = std::env::var_os("TCG_XMAGE_TRACE").is_some();
    loop {
        n += 1;
        if n > 20_000 {
            return Outcome::Error("no stop after 20000 decisions".into());
        }
        let Some(p) = g.pending().cloned() else { break };
        let (turn, st) = (g.turn_number(), g.step().unwrap_or(Step::Untap));
        // XMage stops at a step once what triggered at its beginning has resolved (an end-step
        // draw has happened at END_TURN): at the stop step itself, only with an empty stack, and
        // once the actions scripted for that step are done (tests script some there: Planar
        // Void casts its Bolt in the precombat main phase it stops at).
        let at = (turn, order(st));
        let goal = (stop.0, order(stop.1));
        let pending_here = actions
            .iter()
            .any(|a| !a.done && a.turn == turn && a.step == st && !matches!(a.act, Act::Wait | Act::WaitOne(_)));
        // (At a priority decision: one taken before it, such as ordering triggers, puts them on
        // the stack.)
        let quiet = g.stack_len() == 0 && matches!(p.kind, DecisionKind::Priority);
        if at > goal || (at == goal && quiet && !pending_here) {
            break;
        }
        g.legal(&mut buf);
        let legal = buf.clone();
        let pl = p.decider;
        let named = |g: &Game, o: ObjectId, n: &str| names_match(g, o, n);
        let first = || legal.iter().find(|r| **r != Response::Cancel).cloned().unwrap_or(legal[0].clone());
        let r = match &p.kind {
            DecisionKind::ChoosePlayer { reason: Reason::StartingPlayer, .. } => Response::Player(PlayerId(0)),
            // `(choice P (player C))`.
            DecisionKind::ChoosePlayer { .. } => match choices[pl.0 as usize].front() {
                Some(Choice::Player(q)) if legal.contains(&Response::Player(*q)) => {
                    let q = *q;
                    choices[pl.0 as usize].pop_front();
                    Response::Player(q)
                }
                Some(Choice::Player(q)) => {
                    fails.push(format!("player {} not offered (turn {turn} {st:?})", player_name(*q)));
                    choices[pl.0 as usize].pop_front();
                    first()
                }
                _ => first(),
            },
            // 508.4: what a creature put onto the battlefield attacking attacks: `(choice P (player
            // C))` or `(choice P (planeswalker "Name"))`.
            DecisionKind::Attacking { .. } => {
                let hit = match choices[pl.0 as usize].front() {
                    Some(Choice::Player(q)) => {
                        Some(legal.iter().find(|r| **r == Response::Target(TargetChoice::Player(*q))).cloned())
                    }
                    Some(Choice::Planeswalker(n)) => Some(
                        legal
                            .iter()
                            .find(|r| matches!(r, Response::Target(TargetChoice::Object(o)) if named(&g, *o, n)))
                            .cloned(),
                    ),
                    _ => None,
                };
                // XMage scripts the defender of a creature put onto the battlefield attacking as a target
                // (addTarget: the player, or the planeswalker by name).
                let as_target = || match targets[pl.0 as usize].front() {
                    Some(Tgt::Player(q)) => {
                        Some(legal.iter().find(|r| **r == Response::Target(TargetChoice::Player(*q))).cloned())
                    }
                    Some(Tgt::Card(n)) => Some(
                        legal
                            .iter()
                            .find(|r| matches!(r, Response::Target(TargetChoice::Object(o)) if named(&g, *o, n)))
                            .cloned(),
                    ),
                    _ => None,
                };
                match hit {
                    Some(r) => {
                        let c = choices[pl.0 as usize].pop_front();
                        r.unwrap_or_else(|| {
                            fails.push(format!("attacked {c:?} not offered (turn {turn} {st:?})"));
                            first()
                        })
                    }
                    None => match as_target() {
                        Some(r) => {
                            let t = targets[pl.0 as usize].pop_front();
                            r.unwrap_or_else(|| {
                                fails.push(format!("attacked {t:?} not offered (turn {turn} {st:?})"));
                                first()
                            })
                        }
                        None => first(),
                    },
                }
            }
            DecisionKind::Priority => {
                // The way to cast that the runner queued for a "with Warp" cast, never asked (the
                // alternative cost was the only way): dropped once the cast is over, so it doesn't
                // stand in front of the script's own answers.
                if let Some(q) = alt_pushed.take()
                    && matches!(choices[q.0 as usize].front(), Some(Choice::Name(t)) if t == "Cast with alternative cost")
                {
                    choices[q.0 as usize].pop_front();
                }
                if after_x
                    && let (Some(i), Some(x)) = (casting_action, last_x)
                    && x > 0
                {
                    x_cap = Some(x - 1);
                    actions[i].done = false;
                }
                let next_i = actions.iter().position(|a| {
                    !a.done
                        && a.player == pl
                        && a.turn == turn
                        && a.step == st
                        && !matches!(a.act, Act::Attack { .. } | Act::Block { .. })
                });
                casting_action = next_i;
                let next = actions.iter_mut().find(|a| {
                    !a.done
                        && a.player == pl
                        && a.turn == turn
                        && a.step == st
                        && !matches!(a.act, Act::Attack { .. } | Act::Block { .. })
                });
                match next {
                    None => Response::Pass,
                    Some(a) => match &a.act {
                        Act::WaitOne(top) => {
                            let now = g.view(Audience::Omniscient).stack.last().map(|o| o.id);
                            let watched = *top;
                            match watched {
                                None if now.is_some() => {
                                    a.act = Act::WaitOne(now);
                                    Response::Pass
                                }
                                Some(t) if g.view(Audience::Omniscient).stack.iter().any(|o| o.id == t) => {
                                    Response::Pass
                                }
                                _ => {
                                    a.done = true;
                                    continue;
                                }
                            }
                        }
                        Act::Wait => {
                            if g.stack_len() > 0 {
                                Response::Pass
                            } else {
                                a.done = true;
                                continue;
                            }
                        }
                        // XMage names a spell on the stack by its "Cast X" ability text.
                        Act::Cast { on_stack: Some(s), .. }
                            if let s = s.strip_prefix("Cast ").unwrap_or(s)
                                && !g.view(Audience::Omniscient).stack.iter().any(|o| {
                                    named(&g, o.id, s)
                                    // A triggered ability named by its text ("When {this} enters").
                                    || (["When", "Whenever", "At "].iter().any(|w| s.starts_with(w)) && o.ability)
                                }) =>
                        {
                            Response::Pass
                        }
                        Act::Cast { card, targets: ts, .. } => {
                            a.done = true;
                            // "Blitz Automaton using Prototype": cast prototyped (719.3).
                            // "Boon Satyr using bestow": cast bestowed (702.103a).
                            // "Exalted Angel using Morph", "… using Disguise": cast face down for {3}
                            // (702.37c, 702.168b).
                            down_want = false;
                            let (card, way) = match card.split_once(" using ") {
                                Some((c, "Prototype")) => (c, tcg_kernel::CastFace::Prototype),
                                Some((c, "bestow")) => (c, tcg_kernel::CastFace::Bestow),
                                // "BACK FACE NAME using Disturb": cast transformed, named by its back face
                                // (702.146a, 712.8a).
                                Some((c, "Disturb")) => (c, tcg_kernel::CastFace::Back),
                                Some((c, "Morph" | "Disguise")) => {
                                    down_want = true;
                                    (c, tcg_kernel::CastFace::Front)
                                }
                                _ => (card.as_str(), tcg_kernel::CastFace::Front),
                            };
                            // "Vandalblast with overload", "Starwinder with Warp", "Riveteers Decoy with Blitz", "Foot
                            // Ninjas with Sneak": for its alternative cost (702.96a, 702.185a, 702.152a, 702.190a).
                            let card = match card
                                .strip_suffix(" with overload")
                                .or(card.strip_suffix(" with Warp"))
                                .or(card.strip_suffix(" with Blitz"))
                                .or(card.strip_suffix(" with Dash"))
                                .or(card.strip_suffix(" with Sneak"))
                                .or(card.strip_suffix(" with Impending"))
                            {
                                Some(c) => {
                                    choices[pl.0 as usize]
                                        .push_front(Choice::Name("Cast with alternative cost".into()));
                                    alt_pushed = Some(pl);
                                    c
                                }
                                None => card,
                            };
                            let mut r = match way {
                                tcg_kernel::CastFace::Back => legal
                                    .iter()
                                    .find(|r| matches!(r, Response::Cast(o) if back_named(&g, *o, card)))
                                    .cloned(),
                                _ => legal
                                    .iter()
                                    .find(|r| matches!(r, Response::Cast(o) if named(&g, *o, card)))
                                    .cloned(),
                            };
                            face_want = Some(way);
                            // 709.3: a split card cast by one half's name is cast as that half.
                            if let Some(Response::Cast(o)) = &r
                                && let Some(h) = g
                                    .view(Audience::Omniscient)
                                    .players
                                    .iter()
                                    .flat_map(|p| p.hand.iter().chain(p.graveyard.iter()))
                                    .chain(g.view(Audience::Omniscient).exile.iter())
                                    .find(|x| x.id == *o)
                                    .and_then(|x| x.card)
                                    .and_then(|c| g.db().get(c))
                                    .and_then(|d| d.halves.iter().position(|h| h.name == card))
                            {
                                face_want = Some(tcg_kernel::CastFace::Half(h as u8));
                            }
                            if r.is_none() {
                                r = legal
                                    .iter()
                                    .find(|r| matches!(r, Response::Cast(o) if adventure_named(&g, *o, card)))
                                    .cloned();
                                face_want = Some(tcg_kernel::CastFace::Adventure);
                            }
                            match r {
                                Some(r) => {
                                    casting = ts.iter().cloned().collect();
                                    r
                                }
                                None => {
                                    fails.push(format!("couldn't cast {card} (turn {turn} {st:?})"));
                                    continue;
                                }
                            }
                        }
                        Act::Assert(x) => {
                            a.done = true;
                            if let Err(e) = eval_assert(&g, log, x) {
                                fails.push(format!("check (turn {turn} {st:?}): {e}"));
                            }
                            continue;
                        }
                        Act::Check { text, want } => {
                            a.done = true;
                            let have = match text.strip_prefix("Cast ") {
                                _ if text.starts_with("Play ") => {
                                    legal.iter().any(|r| land_named(&g, r, &text["Play ".len()..]))
                                }
                                // The face named must be one the cast offers (601.3e: from the top of
                                // a library under Melek, an adventurer card is castable only as its
                                // Adventure): begin the cast on a copy of the game and read its ways.
                                Some(card) => legal.iter().any(|r| {
                                    let Response::Cast(o) = r else { return false };
                                    let disturb = card.strip_suffix(" using Disturb");
                                    let want = if let Some(b) = disturb {
                                        if !back_named(&g, *o, b) {
                                            return false;
                                        }
                                        tcg_kernel::CastFace::Back
                                    } else if named(&g, *o, card) {
                                        // 709.3: a split card is checked by the half named.
                                        g.view(Audience::Omniscient)
                                            .players
                                            .iter()
                                            .flat_map(|p| p.hand.iter().chain(p.graveyard.iter()))
                                            .chain(g.view(Audience::Omniscient).exile.iter())
                                            .find(|x| x.id == *o)
                                            .and_then(|x| x.card)
                                            .and_then(|c| g.db().get(c))
                                            .and_then(|d| d.halves.iter().position(|h| h.name == card))
                                            .map_or(tcg_kernel::CastFace::Front, |h| {
                                                tcg_kernel::CastFace::Half(h as u8)
                                            })
                                    } else if adventure_named(&g, *o, card) {
                                        tcg_kernel::CastFace::Adventure
                                    } else {
                                        return false;
                                    };
                                    let mut probe = g.clone();
                                    let Some(id) = probe.pending().map(|p| p.id) else { return true };
                                    if probe.respond(id, r.clone()).is_err() {
                                        return false;
                                    }
                                    // With several ways, the face chosen; with one, the spell already
                                    // on the stack is named for the face it is cast as.
                                    match probe.decision_context() {
                                        Some(tcg_kernel::DecisionContext::Cast { faces, .. }) if faces.len() > 1 => {
                                            faces.iter().any(|f| {
                                                *f == want
                                                    || (want == tcg_kernel::CastFace::Front
                                                        && *f == tcg_kernel::CastFace::Prototype)
                                            })
                                        }
                                        _ => probe
                                            .view(Audience::Omniscient)
                                            .stack
                                            .last()
                                            .and_then(|x| probe.chars(x.id))
                                            .is_none_or(|c| c.name == disturb.unwrap_or(card)),
                                    }
                                }),
                                None => legal.iter().any(|r| match r {
                                    // As `Activate` below: a cast from the graveyard.
                                    Response::Cast(o) if norm(text).starts_with("flashback") => {
                                        g.view(Audience::Omniscient).players[pl.0 as usize]
                                            .graveyard
                                            .iter()
                                            .any(|x| x.id == *o)
                                    }
                                    Response::UnlockDoor { half, .. } => unlock_text(text) == Some(*half),
                                    Response::TurnFaceUp(_) => face_up_text(&g, r, text),
                                    // `check "Activate TEXT"`: TEXT names the ability as `activate` does.
                                    Response::Activate { source, card, ability, nth } => ability_matches(
                                        db,
                                        *card,
                                        *ability,
                                        text.strip_prefix("Activate ").unwrap_or(text),
                                        g.instance_cost(*source, *card, *ability, *nth).as_ref(),
                                    ),
                                    Response::ActivateMana {
                                        ability: tcg_kernel::ManaAbility::Printed { card, ability },
                                        ..
                                    } => ability_matches(
                                        db,
                                        *card,
                                        *ability,
                                        text.strip_prefix("Activate ").unwrap_or(text),
                                        None,
                                    ),
                                    _ => false,
                                }),
                            };
                            if have != *want {
                                fails.push(format!("playable {text:?}: {have}, expected {want} (turn {turn} {st:?})"));
                            }
                            continue;
                        }
                        Act::Activate { text, targets: ts } => {
                            a.done = true;
                            // XMage "activates" Flashback: here, a cast from the graveyard.
                            let flashback = norm(text).starts_with("flashback");
                            let gy: Vec<ObjectId> = g.view(Audience::Omniscient).players[pl.0 as usize]
                                .graveyard
                                .iter()
                                .map(|o| o.id)
                                .collect();
                            let hit = legal
                                .iter()
                                .find(|r| match r {
                                    Response::Cast(o) if flashback => gy.contains(o),
                                    // "Play Swamp": a land play (XMage writes one from a graveyard so).
                                    Response::PlayLand(_) | Response::PlayLandBack(_) => {
                                        text.strip_prefix("Play ").is_some_and(|n| land_named(&g, r, n))
                                    }
                                    // 709.5e: XMage's "{U}: Unlock the left half." is the special action.
                                    Response::UnlockDoor { half, .. } => unlock_text(text) == Some(*half),
                                    // 116.2b: "{2}{W}{W}: Turn this face-down permanent face up." too.
                                    Response::TurnFaceUp(_) => face_up_text(&g, r, text),
                                    Response::Activate { source, card, ability, nth } => ability_matches(
                                        db,
                                        *card,
                                        *ability,
                                        text,
                                        g.instance_cost(*source, *card, *ability, *nth).as_ref(),
                                    ),
                                    Response::ActivateMana {
                                        ability: tcg_kernel::ManaAbility::Intrinsic(c), ..
                                    } => {
                                        norm(text)
                                            == norm(&format!(
                                                "{{T}}: Add {{{}}}",
                                                "WUBRG".chars().nth(*c as usize).unwrap_or('C')
                                            ))
                                    }
                                    Response::ActivateMana {
                                        ability: tcg_kernel::ManaAbility::Printed { card, ability },
                                        ..
                                    } => ability_matches(db, *card, *ability, text, None),
                                    _ => false,
                                })
                                .cloned();
                            match hit {
                                Some(r) => {
                                    casting = ts.iter().cloned().collect();
                                    r
                                }
                                None => {
                                    fails.push(format!("couldn't activate {text:?} (turn {turn} {st:?})"));
                                    continue;
                                }
                            }
                        }
                        Act::Land(card) => {
                            a.done = true;
                            match legal.iter().find(|r| land_named(&g, r, card)).cloned() {
                                Some(r) => r,
                                None => {
                                    fails.push(format!("couldn't play {card}"));
                                    continue;
                                }
                            }
                        }
                        Act::TurnFaceUp(card) => {
                            a.done = true;
                            match legal.iter().find(|r| face_up_named(&g, r, card)).cloned() {
                                Some(r) => r,
                                None => {
                                    fails.push(format!("couldn't turn {card} face up (turn {turn} {st:?})"));
                                    continue;
                                }
                            }
                        }
                        _ => Response::Pass,
                    },
                }
            }
            DecisionKind::Declare(DeclareKind::Attackers) => {
                for a in actions.iter_mut().filter(|a| !a.done && a.player == pl && a.turn == turn) {
                    if let Act::CantAttack(card, defender) = &a.act {
                        a.done = true;
                        let offered = legal.iter().any(|x| match (x, defender) {
                            (
                                Response::Attack { attacker, .. } | Response::AttackPlaneswalker { attacker, .. },
                                None,
                            ) => named(&g, *attacker, card),
                            (Response::Attack { attacker, defender: d }, Some(Defender::Player(p))) => {
                                d == p && named(&g, *attacker, card)
                            }
                            (
                                Response::AttackPlaneswalker { attacker, planeswalker },
                                Some(Defender::Planeswalker(n)),
                            ) => named(&g, *attacker, card) && named(&g, *planeswalker, n),
                            _ => false,
                        });
                        if offered {
                            match defender {
                                None => fails.push(format!("{card} could attack")),
                                Some(d) => fails.push(format!("{card} could attack {d:?}")),
                            }
                        }
                    }
                }
                let mut r = None;
                for a in actions.iter_mut().filter(|a| !a.done && a.player == pl && a.turn == turn) {
                    if let Act::Attack { card, defender } = &a.act {
                        let hit = legal.iter().find(|x| match (x, defender) {
                            (Response::Attack { attacker, defender: d }, Defender::Player(p)) => {
                                d == p && named(&g, *attacker, card)
                            }
                            (Response::AttackPlaneswalker { attacker, planeswalker }, Defender::Planeswalker(n)) => {
                                named(&g, *attacker, card) && named(&g, *planeswalker, n)
                            }
                            _ => false,
                        });
                        if let Some(x) = hit {
                            a.done = true;
                            r = Some(x.clone());
                            break;
                        }
                    }
                }
                r.unwrap_or_else(|| if legal.contains(&Response::Done) { Response::Done } else { first() })
            }
            DecisionKind::Declare(DeclareKind::Blockers) => {
                let mut r = None;
                for a in actions.iter_mut().filter(|a| !a.done && a.player == pl && a.turn == turn) {
                    if let Act::Block { blocker, attacker } = &a.act {
                        let hit = legal.iter().find(|x| {
                            matches!(x, Response::Block { blocker: b, attacker: at } if named(&g, *b, blocker) && named(&g, *at, attacker))
                        });
                        if let Some(x) = hit {
                            a.done = true;
                            r = Some(x.clone());
                            break;
                        }
                        // XMage ignores a scripted block the rules forbid (tests script some on
                        // purpose: landwalk, "can't block"): it is not a failed action. Only when
                        // both creatures are there; a missing one is still reported.
                        let v = g.view(Audience::Omniscient);
                        let there = |n: &str| v.battlefield.iter().any(|o| named(&g, o.id, n));
                        if there(blocker) && there(attacker) {
                            a.done = true;
                        }
                    }
                }
                r.unwrap_or_else(|| if legal.contains(&Response::Done) { Response::Done } else { first() })
            }
            DecisionKind::ChooseTarget { .. } => {
                // XMage scripts a triggered ability's targets with setChoice too: a queued name
                // that is a legal target is taken.
                let from_choice = match choices[pl.0 as usize].front() {
                    Some(Choice::Name(n))
                        if legal
                            .iter()
                            .any(|r| matches!(r, Response::Target(TargetChoice::Object(o)) if named(&g, *o, n))) =>
                    {
                        Some(Tgt::Card(n.clone()))
                    }
                    _ => None,
                };
                // A scripted card name isn't spent on a slot only players can fill: XMage asks
                // "target opponent" unscripted, and the names are for a later choice (Oblivion
                // Sower's lands, scripted with addTarget).
                let players_only = legal.iter().all(|r| !matches!(r, Response::Target(TargetChoice::Object(_))));
                let keep = players_only && matches!(targets[pl.0 as usize].front(), Some(Tgt::Card(_)));
                let want = casting
                    .pop_front()
                    .or_else(|| if keep { None } else { targets[pl.0 as usize].pop_front() })
                    .or_else(|| {
                        if from_choice.is_some() {
                            choices[pl.0 as usize].pop_front();
                        }
                        from_choice
                    });
                // A skip for a slot we don't ask (an "any number" slot with no candidates, which
                // XMage asks anyway: Graceful Takedown with no enchanted creature): when the next
                // scripted target is legal here, the skip was that slot's.
                let legal_now = |t: &Tgt| {
                    legal.iter().any(|r| match (r, t) {
                        (Response::Target(TargetChoice::Player(q)), Tgt::Player(w)) => q == w,
                        (Response::Target(TargetChoice::Object(o)), Tgt::Card(c)) => named(&g, *o, c),
                        _ => false,
                    })
                };
                let want = match want {
                    Some(Tgt::Skip) if targets[pl.0 as usize].front().is_some_and(legal_now) => {
                        targets[pl.0 as usize].pop_front()
                    }
                    w => w,
                };
                let skip = matches!(want, Some(Tgt::Skip));
                let scripted = want.is_some();
                let hit = want.and_then(|t| {
                    legal
                        .iter()
                        .find(|r| match (r, &t) {
                            (Response::Target(TargetChoice::Player(q)), Tgt::Player(w)) => q == w,
                            (Response::Target(TargetChoice::Object(o)), Tgt::Card(c)) => named(&g, *o, c),
                            _ => false,
                        })
                        .cloned()
                });
                // Unscripted, XMage's test player picks a sensible target: the opponent, or one of
                // the opponent's objects, before its own. A scripted skip chooses none, and so does
                // an unscripted optional target in a scenario ("up to one", 601.2c), as an
                // unscripted optional choice of objects stops there (a pick is stated, never guessed).
                if (skip || (!scripted && dialect == Dialect::Scenario)) && legal.contains(&Response::Done) {
                    Response::Done
                } else {
                    if hit.is_none() && legal.iter().filter(|r| matches!(r, Response::Target(_))).count() > 1 {
                        guessed = true;
                    }
                    hit.unwrap_or_else(|| {
                        legal
                            .iter()
                            .find(|r| match r {
                                Response::Target(TargetChoice::Player(q)) => *q != pl,
                                Response::Target(TargetChoice::Object(o)) => g
                                    .view(Audience::Omniscient)
                                    .battlefield
                                    .iter()
                                    .any(|x| x.id == *o && x.controller != pl),
                                _ => false,
                            })
                            .cloned()
                            .unwrap_or_else(first)
                    })
                }
            }
            // Pay like a careful player: an owed color with a land of that color; generic mana
            // with the color that has the most untapped sources (scarce colors kept for later).
            DecisionKind::ManaAbilities => {
                let (generic, colored) = g.paying().unwrap_or((0, [0; 5]));
                let owed = generic + colored.iter().sum::<u32>();
                // 106.6: with the restricted mana this payment can spend (Cavern of Souls).
                let pool = g.paying_pool(pl);
                let have: u32 = pool.iter().sum();
                let basics: Vec<(Response, u8, ObjectId)> = legal
                    .iter()
                    .filter_map(|r| match r {
                        Response::ActivateMana { source, ability: tcg_kernel::ManaAbility::Intrinsic(c) } => {
                            Some((r.clone(), *c, *source))
                        }
                        _ => None,
                    })
                    .collect();
                // How many colors a source can make: flexible sources (dual lands) are kept for
                // colored costs.
                let width = |o: ObjectId| basics.iter().filter(|(_, _, s)| *s == o).count();
                let need = (0..5u8).find(|&c| colored[c as usize] > pool[c as usize]);
                // 107.4e: hybrid symbols are owed with the generic mana, but only their colors pay them.
                let hybrid = g.paying_hybrid();
                let need = need.or_else(|| {
                    hybrid
                        .iter()
                        .find(|&&h| {
                            let of = |k: &[u32]| -> u32 { (0..5).filter(|c| h & (1 << c) != 0).map(|c| k[c]).sum() };
                            of(&pool[..5]) < of(&colored) + hybrid.iter().filter(|&&x| x == h).count() as u32
                        })
                        .and_then(|h| basics.iter().map(|(_, c, _)| *c).find(|c| h & (1 << c) != 0))
                });
                let pick = match need {
                    Some(c) => basics
                        .iter()
                        .filter(|(_, k, _)| *k == c)
                        .min_by_key(|(_, _, o)| width(*o))
                        .map(|(r, _, _)| r.clone()),
                    // Generic: the narrowest source, then the most abundant color.
                    None => basics
                        .iter()
                        .min_by_key(|(_, k, o)| {
                            (width(*o), std::cmp::Reverse(basics.iter().filter(|(_, x, _)| x == k).count()))
                        })
                        .map(|(r, _, _)| r.clone()),
                };
                // An owed color no land type makes: a printed ability that adds it (a painland's).
                // Without a spending restriction first (106.6): the restricted ones may not pay this.
                let free = |p: &tcg_ir::Program| {
                    !p.body.iter().any(|s| matches!(s, tcg_ir::Stmt::Verb(tcg_ir::Verb::AddMana { only: Some(_), .. })))
                };
                let printed_as = |c: u8, unrestricted: bool| {
                    legal.iter().find(|r| match r {
                        Response::ActivateMana {
                            ability: tcg_kernel::ManaAbility::Printed { card, ability }, ..
                        } => matches!(
                            db.get(*card).and_then(|d| d.abilities.get(*ability as usize)).map(|a| a.unhidden()),
                            Some(tcg_ir::Ability::Activated { program, .. })
                                if mana_specs(program).iter().any(|m| spec_mask(m) & (1 << c) != 0)
                                    && (!unrestricted || free(program))
                        ),
                        _ => false,
                    })
                };
                let printed = |c: u8| printed_as(c, true).or_else(|| printed_as(c, false));
                let pick = pick.or_else(|| need.and_then(printed).cloned());
                match pick.or_else(|| legal.iter().find(|r| matches!(r, Response::ActivateMana { .. })).cloned()) {
                    Some(r) if have < owed => r,
                    _ => Response::Done,
                }
            }
            // 107.4f: XMage asks "pay 2 life?" for each Phyrexian symbol, and tests script the
            // answer: `yes` pays the life (that part), `no` the mana.
            DecisionKind::Pay { .. }
                if matches!(choices[pl.0 as usize].front(), Some(Choice::Yes | Choice::No))
                    && phyrexian_part(&g).is_some() =>
            {
                let i = phyrexian_part(&g).expect("a Phyrexian part");
                match choices[pl.0 as usize].pop_front() {
                    Some(Choice::Yes) if legal.contains(&Response::PayPart(i)) => Response::PayPart(i),
                    _ => legal
                        .iter()
                        .find(|r| matches!(r, Response::Spend(_)))
                        .or_else(|| legal.iter().find(|r| matches!(r, Response::PayPart(_))))
                        .cloned()
                        .unwrap_or_else(first),
                }
            }
            DecisionKind::Pay { .. } => match legal
                .iter()
                .find(|r| matches!(r, Response::PayPart(_)))
                .or_else(|| legal.iter().find(|r| matches!(r, Response::Spend(_))))
                .cloned()
            {
                Some(r) => r,
                // Can't be paid with the X chosen: back out and cast it again with a smaller X.
                None if legal.contains(&Response::Cancel) && last_x.is_some_and(|x| x > 0) => {
                    x_cap = last_x.map(|x| x - 1);
                    if let Some(i) = casting_action {
                        actions[i].done = false;
                    }
                    Response::Cancel
                }
                None => first(),
            },
            // A scripted name answers the choice after the "may" (Phyrexian Metamorph's "you may
            // have it enter as a copy" then the creature: XMage asks only the second): yes, and
            // the name is kept for it.
            // (Any other answer is kept for the question it answers.)
            DecisionKind::YesNo { .. } => match choices[pl.0 as usize].front() {
                Some(Choice::Yes) => {
                    choices[pl.0 as usize].pop_front();
                    Response::Bool(true)
                }
                Some(Choice::No) => {
                    choices[pl.0 as usize].pop_front();
                    Response::Bool(false)
                }
                _ => Response::Bool(true),
            },
            // `(choice P done)`: stop choosing.
            DecisionKind::ChooseObject { .. }
                if legal.contains(&Response::Done) && matches!(choices[pl.0 as usize].front(), Some(Choice::Done)) =>
            {
                choices[pl.0 as usize].pop_front();
                Response::Done
            }
            // "Choose any number" with a scripted skip first (TARGET_SKIP: Starving Revenant puts
            // nothing into the graveyard; Feather copies nothing): stop.
            DecisionKind::ChooseObject { .. }
                if legal.contains(&Response::Done) && matches!(targets[pl.0 as usize].front(), Some(Tgt::Skip)) =>
            {
                targets[pl.0 as usize].pop_front();
                Response::Done
            }
            // An optional choice answered "no" (Glint Hawk's "sacrifice it unless you return an
            // artifact": XMage asks whether to return one).
            // (Not when a scripted card is queued for it: XMage scripts a search's pick as a target,
            // and the "no" is a later question's; The Creation of Avacyn.)
            DecisionKind::ChooseObject { .. }
                if legal.contains(&Response::Done)
                    && matches!(choices[pl.0 as usize].front(), Some(Choice::No))
                    && !matches!(targets[pl.0 as usize].front(), Some(Tgt::Card(_))) =>
            {
                choices[pl.0 as usize].pop_front();
                Response::Done
            }
            DecisionKind::ChooseObject { .. } => {
                let want = match choices[pl.0 as usize].front() {
                    Some(Choice::Name(n)) => Some(n.clone()),
                    _ => None,
                }
                .or_else(|| match targets[pl.0 as usize].front() {
                    Some(Tgt::Card(c)) => Some(c.clone()),
                    _ => None,
                });
                let by_name =
                    |w: &String| legal.iter().find(|r| matches!(r, Response::Object(o) if named(&g, *o, w))).cloned();
                let mut hit = want.as_ref().and_then(by_name);
                if hit.is_some() && matches!(choices[pl.0 as usize].front(), Some(Choice::Name(_))) {
                    last_pick = want.clone();
                } else if hit.is_none() && want.is_none() {
                    // (Taken from no queue: nothing to pop.)
                    hit = last_pick.as_ref().and_then(by_name);
                }
                if hit.is_some() && want.is_some() {
                    if matches!(choices[pl.0 as usize].front(), Some(Choice::Name(_))) {
                        choices[pl.0 as usize].pop_front();
                    } else {
                        targets[pl.0 as usize].pop_front();
                        picking_targets = true;
                    }
                }
                match hit {
                    Some(r) => r,
                    None if picking_targets && legal.contains(&Response::Done) => Response::Done,
                    // A scenario that scripts nothing for an optional choice stops (step 8a): a pick
                    // is stated, never guessed.
                    None if dialect == Dialect::Scenario && legal.contains(&Response::Done) => Response::Done,
                    // 401.4: cards put on top of a library in any order, unscripted in a scenario, keep
                    // their order. They are offered top first and the last chosen ends on top, so the
                    // last offered is chosen first.
                    None if dialect == Dialect::Scenario
                        && let DecisionKind::ChooseObject {
                            reason: Reason::Order { bottom: Some(false) },
                            from,
                            ..
                        } = &p.kind
                        && let Some(o) = from.last() =>
                    {
                        Response::Object(*o)
                    }
                    // Unscripted, XMage's test player takes one (cascade's "you may cast it": yes).
                    None => first(),
                }
            }
            // `(choice P 3)`: any number choice answered with that number (an X, an amount, a 1-based
            // mode, an index among options).
            DecisionKind::ChooseNumber { .. } if matches!(choices[pl.0 as usize].front(), Some(Choice::Number(_))) => {
                let Some(Choice::Number(n)) = choices[pl.0 as usize].pop_front() else { unreachable!() };
                if legal.contains(&Response::Number(n)) {
                    Response::Number(n)
                } else {
                    fails.push(format!("number {n} not offered for {} (turn {turn} {st:?})", label(&p.kind)));
                    first()
                }
            }
            // A color by name ("Red"): 105.1, W U B R G = 0..4; a mana color among those offered.
            DecisionKind::ChooseNumber { reason: Reason::ChooseColor | Reason::ManaColor { .. }, .. } => {
                let want = match choices[pl.0 as usize].front() {
                    Some(Choice::Name(t)) => ["white", "blue", "black", "red", "green"]
                        .iter()
                        .position(|c| c.eq_ignore_ascii_case(t.trim()))
                        .map(|c| c as u8),
                    _ => None,
                };
                let n = match (&p.kind, want) {
                    (DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. }, Some(c)) => {
                        colors.iter().position(|x| *x == c).map(|i| i as u32)
                    }
                    (_, Some(c)) => Some(u32::from(c)),
                    // Not scripted, while paying: a color still owed.
                    (DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. }, None) => {
                        g.paying().and_then(|(_, owed)| {
                            let pool = g.paying_pool(pl);
                            colors
                                .iter()
                                .position(|&c| owed.get(c as usize).is_some_and(|n| *n > pool[c as usize]))
                                .map(|i| i as u32)
                        })
                    }
                    _ => None,
                };
                match n.map(Response::Number).filter(|r| legal.contains(r)) {
                    Some(r) => {
                        if want.is_some() {
                            choices[pl.0 as usize].pop_front();
                        }
                        r
                    }
                    None => first(),
                }
            }
            // A card name ("Savannah Lions"): its index among the names offered.
            DecisionKind::ChooseNumber { reason: Reason::CardName { cards }, .. } => {
                let want = match choices[pl.0 as usize].front() {
                    Some(Choice::Name(t)) => cards
                        .iter()
                        .position(|c| db.get(*c).is_some_and(|d| norm(&d.name) == norm(t)))
                        .map(|i| i as u32),
                    _ => None,
                };
                match want.map(Response::Number).filter(|r| legal.contains(r)) {
                    Some(r) => {
                        choices[pl.0 as usize].pop_front();
                        r
                    }
                    None => first(),
                }
            }
            // How to cast it: the face the script named.
            DecisionKind::ChooseNumber { reason: Reason::CastingCost, .. } => {
                let mut return_number: Option<u32> = None;
                // A free cast's face by a choice ("Cast Treats to Share"). XMage asks "cast it?"
                // first where we offer the card as an optional choice: a yes before it is spent.
                let q = &mut choices[pl.0 as usize];
                if matches!(q.front(), Some(Choice::Yes))
                    && matches!(q.get(1), Some(Choice::Name(t)) if t.starts_with("Cast "))
                {
                    q.pop_front();
                }
                // "Cast with alternative cost: Discard a Plains card (source: Abolish": the card's
                // own alternative cost, the first way with one.
                if let Some(Choice::Name(t)) = choices[pl.0 as usize].front()
                    && t.starts_with("Cast with alternative cost")
                    && let Some(tcg_kernel::DecisionContext::Cast { ways, faces, .. }) = g.decision_context()
                    && let Some(i) =
                        ways.iter().zip(&faces).position(|(w, f)| w.0.is_some() && *f == tcg_kernel::CastFace::Front)
                {
                    choices[pl.0 as usize].pop_front();
                    return_number = Some(i as u32);
                }
                // "Cast without paying its mana cost (source: Omniscience)": the alternative cost.
                if let Some(Choice::Name(t)) = choices[pl.0 as usize].front()
                    && t.starts_with("Cast without paying")
                    && let Some(tcg_kernel::DecisionContext::Cast { ways, faces, .. }) = g.decision_context()
                    && let Some(i) =
                        ways.iter().zip(&faces).position(|(w, f)| w.0.is_some() && *f == tcg_kernel::CastFace::Front)
                {
                    choices[pl.0 as usize].pop_front();
                    return_number = Some(i as u32);
                }
                if let Some(Choice::Name(t)) = choices[pl.0 as usize].front()
                    && let Some(n) = t.strip_prefix("Cast ")
                    && let Some(tcg_kernel::DecisionContext::Cast { card, .. }) = g.decision_context()
                {
                    let adv = g.db().get(card).and_then(|d| d.adventure.as_ref()).is_some_and(|a| a.name == n);
                    face_want = Some(if adv { tcg_kernel::CastFace::Adventure } else { tcg_kernel::CastFace::Front });
                    choices[pl.0 as usize].pop_front();
                }
                let i = match (g.decision_context(), face_want) {
                    _ if return_number.is_some() => return_number.map(|n| n as usize),
                    (Some(tcg_kernel::DecisionContext::Cast { face_down, .. }), _) if down_want => {
                        face_down.iter().position(|d| *d)
                    }
                    (Some(tcg_kernel::DecisionContext::Cast { face_down, faces, .. }), Some(f)) => {
                        // Not face down unless scripted so: the face's own way.
                        faces.iter().zip(&face_down).position(|(x, d)| *x == f && !d)
                    }
                    _ => None,
                };
                i.map(|i| Response::Number(i as u32)).filter(|r| legal.contains(r)).unwrap_or_else(first)
            }
            // 702.42a: XMage asks "pay the entwine cost?" apart; ours is the mode choice "all of
            // them". Its yes is all the modes (the scripted modes, if any, go with it); its no
            // leaves the modes to the arm below.
            DecisionKind::ChooseNumber { reason: Reason::Mode, max, .. }
                if entwined_spell(&g)
                    && matches!(
                        // (After the modes, or a named way to cast it that XMage asks first.)
                        choices[pl.0 as usize].iter().find(|c| !matches!(c, Choice::Name(_))),
                        Some(Choice::Yes | Choice::No)
                    ) =>
            {
                let queue = &mut choices[pl.0 as usize];
                let at = queue.iter().position(|c| matches!(c, Choice::Yes | Choice::No)).expect("a yes or no");
                let yes = matches!(queue.remove(at), Some(Choice::Yes));
                if yes && legal.contains(&Response::Number(*max)) {
                    while matches!(queue.front(), Some(Choice::Name(t)) if t.starts_with("mode=")) {
                        queue.pop_front();
                    }
                    Response::Number(*max)
                } else {
                    // The scripted modes, as a set ("choose two": both of them).
                    let ns: Vec<u32> = queue
                        .iter()
                        .map_while(|c| match c {
                            Choice::Name(t) => t.strip_prefix("mode=").and_then(|x| x.parse::<u32>().ok()),
                            _ => None,
                        })
                        .filter(|n| *n > 0)
                        .collect();
                    let mask: u32 = ns.iter().map(|n| 1u32 << (n - 1)).sum();
                    if !ns.is_empty() && legal.contains(&Response::Number(mask)) {
                        for _ in 0..ns.len() {
                            queue.pop_front();
                        }
                        Response::Number(mask)
                    } else {
                        first()
                    }
                }
            }
            // Modes by number ("mode=1"); several queued ones make a "one or more" bitmask when
            // this decision takes one (else only the first is used).
            DecisionKind::ChooseNumber { reason: Reason::Mode, max, .. } => {
                // A bitmask of three or more modes goes up to 7, 15, …; no card offers seven modes
                // to choose one of. (Of two modes, both readings of 1 and 2 are the same.)
                let mode_of = spell_mode_of(&g);
                let takes_mask = *max >= 7 && (*max + 1).is_power_of_two() || !mode_of.is_empty();
                let ns: Vec<u32> = choices[pl.0 as usize]
                    .iter()
                    .map_while(|c| match c {
                        Choice::Name(t) => {
                            t.strip_prefix("mode=").and_then(|x| x.parse::<u32>().ok()).filter(|n| *n > 0)
                        }
                        _ => None,
                    })
                    .collect();
                // 700.2d: a mode chosen again is its next copy.
                let mask: u32 = if mode_of.is_empty() {
                    ns.iter().map(|n| 1u32 << (n - 1)).sum()
                } else {
                    copies_mask(&mode_of, &ns).unwrap_or(0)
                };
                if (ns.len() > 1 || (takes_mask && !ns.is_empty())) && legal.contains(&Response::Number(mask)) {
                    for _ in 0..ns.len() {
                        choices[pl.0 as usize].pop_front();
                    }
                    Response::Number(mask)
                } else if let Some(&n) = ns.first() {
                    choices[pl.0 as usize].pop_front();
                    if legal.contains(&Response::Number(n)) { Response::Number(n) } else { first() }
                } else {
                    first()
                }
            }
            // XMage answers multikicker, and an optional cost paid any number of times (squad), yes for
            // each time, then no.
            DecisionKind::ChooseNumber { reason: Reason::Kicker | Reason::OptionalCost(_), max, .. }
                if *max > 1 && matches!(choices[pl.0 as usize].front(), Some(Choice::Yes | Choice::No)) =>
            {
                let queue = &mut choices[pl.0 as usize];
                let mut n = 0;
                while n < *max && matches!(queue.front(), Some(Choice::Yes)) {
                    queue.pop_front();
                    n += 1;
                }
                if matches!(queue.front(), Some(Choice::No)) {
                    queue.pop_front();
                }
                Response::Number(n)
            }
            DecisionKind::ChooseNumber { reason: Reason::Kicker, max, .. } if *max > 1 => {
                match choices[pl.0 as usize].front() {
                    Some(Choice::Name(t)) if t.starts_with("X=") => {
                        let n = t[2..].parse().unwrap_or(0);
                        choices[pl.0 as usize].pop_front();
                        Response::Number(n)
                    }
                    _ => first(),
                }
            }
            // XMage answers the kicker, and an optional additional cost (buyback, bargain,
            // offspring), with a yes/no choice.
            DecisionKind::ChooseNumber { reason: Reason::Kicker | Reason::OptionalCost(_), .. } => {
                match choices[pl.0 as usize].front() {
                    Some(Choice::Yes) => {
                        choices[pl.0 as usize].pop_front();
                        legal.iter().rfind(|r| matches!(r, Response::Number(_))).cloned().unwrap_or_else(first)
                    }
                    Some(Choice::No) => {
                        choices[pl.0 as usize].pop_front();
                        Response::Number(0)
                    }
                    _ => first(),
                }
            }
            // A creature type by name ("Elf"): its index among the database's creature types.
            DecisionKind::ChooseNumber { reason: Reason::CreatureType, .. } => {
                let want = match choices[pl.0 as usize].front() {
                    Some(Choice::Name(t)) => db.creature_types().iter().position(|c| c.eq_ignore_ascii_case(t)),
                    _ => None,
                };
                match want.map(|i| Response::Number(i as u32)).filter(|r| legal.contains(r)) {
                    Some(r) => {
                        choices[pl.0 as usize].pop_front();
                        r
                    }
                    None => first(),
                }
            }
            // A choice in words (`choose-number :options`) answered by name ("Forest"): its place among them.
            DecisionKind::ChooseNumber { reason: Reason::Options { labels }, .. } if matches!(choices[pl.0 as usize].front(), Some(Choice::Name(t)) if labels.iter().any(|l| l.eq_ignore_ascii_case(t))) =>
            {
                let Some(Choice::Name(t)) = choices[pl.0 as usize].pop_front() else { unreachable!() };
                let i = labels.iter().position(|l| l.eq_ignore_ascii_case(&t)).expect("matched above");
                Response::Number(i as u32)
            }
            // XMage asks a choice between two words (a vote for one of two options: its two-choice vote) as a
            // yes/no question: yes is the first word, no the second.
            DecisionKind::ChooseNumber { reason: Reason::Options { labels }, .. }
                if labels.len() == 2 && matches!(choices[pl.0 as usize].front(), Some(Choice::Yes | Choice::No)) =>
            {
                match choices[pl.0 as usize].pop_front() {
                    Some(Choice::Yes) => Response::Number(0),
                    _ => Response::Number(1),
                }
            }
            // XMage sets X (and other numbers) with a choice "X=2".
            DecisionKind::ChooseNumber { .. } => {
                // "You may pay {X}": XMage asks the yes/no first, we ask X first; the X may sit
                // behind one yes/no (which stays queued for the question that follows).
                let q = &choices[pl.0 as usize];
                let x_of = |c: Option<&Choice>| match c {
                    Some(Choice::Name(t)) => t.strip_prefix("X=").and_then(|x| x.parse::<u32>().ok()),
                    _ => None,
                };
                let (at, n) = match (x_of(q.front()), q.front()) {
                    (Some(n), _) => (0, Some(n)),
                    (None, Some(Choice::Yes | Choice::No)) => (1, x_of(q.get(1))),
                    _ => (0, None),
                };
                match n.map(Response::Number).filter(|r| legal.contains(r)) {
                    Some(r) => {
                        choices[pl.0 as usize].remove(at);
                        r
                    }
                    // Unscripted, XMage's test player takes the largest X it can pay.
                    None if matches!(p.kind, DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. }) => {
                        let k = legal
                            .iter()
                            .filter_map(|r| match r {
                                Response::Number(k) => Some(*k),
                                _ => None,
                            })
                            .filter(|k| x_cap.is_none_or(|c| *k <= c))
                            .max();
                        last_x = k;
                        k.map_or_else(first, Response::Number)
                    }
                    None => first(),
                }
            }
        };
        if trace {
            eprintln!("turn {turn} {st:?} P{} {:?} -> {r:?}", pl.0, p.kind);
        }
        log.push(Asked { turn, step: st, decider: pl, label: label(&p.kind), answer: describe(&g, &r) });
        after_x = matches!(p.kind, DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. });
        if !matches!(p.kind, DecisionKind::ChooseObject { .. }) || r == Response::Done {
            picking_targets = false;
            last_pick = None;
        }
        if g.respond(p.id, r.clone()).is_err() {
            return Outcome::Error(format!("illegal response {r:?}"));
        }
    }
    for a in &actions {
        // A scripted block that never happened was illegal (no blockers asked, or the pair not
        // offered): XMage ignores it too (tests script illegal blocks on purpose).
        if a.done || matches!(a.act, Act::Wait | Act::WaitOne(_) | Act::Block { .. } | Act::CantAttack(..)) {
            continue;
        }
        if (a.turn, order(a.step)) < (stop.0, order(stop.1)) {
            fails.push(format!("action not performed: {:?} turn {} {:?}", a.act, a.turn, a.step));
        } else {
            // Scheduled after the stop: it can never happen, so the test doesn't test it.
            fails.push(format!("action after the stop, never performed: {:?} turn {} {:?}", a.act, a.turn, a.step));
        }
    }
    // Answers scripted but never asked for (reported, not failing: step 8a).
    for (i, q) in choices.iter().enumerate() {
        unused.extend(q.iter().map(|c| format!("{} choice {c:?}", player_name(PlayerId(i as u8)))));
    }
    for (i, q) in targets.iter().enumerate() {
        unused.extend(q.iter().map(|t| format!("{} target {t:?}", player_name(PlayerId(i as u8)))));
    }
    // TCG_XMAGE_LOG=1: the omniscient event log of the run, for triage.
    if std::env::var("TCG_XMAGE_LOG").is_ok() {
        for e in g.events(Audience::Omniscient) {
            eprintln!("{e:?}");
        }
    }
    for a in &asserts {
        if let Err(e) = eval_assert(&g, log, a) {
            fails.push(e);
        }
    }
    if fails.is_empty() {
        Outcome::Pass
    } else if guessed {
        Outcome::Ambiguous(fails)
    } else {
        Outcome::Fail(fails)
    }
}

/// An assertion form `(assert KIND …)`, also the body of a mid-game `(check …)`.
fn parse_assert(l: &[Sx]) -> Option<Assert> {
    let k = l.get(1).and_then(text).unwrap_or_default();
    match k.as_str() {
        "life" => l.get(2).and_then(who).zip(l.get(3).and_then(num)).map(|(p, n)| Assert::Life(p, n)),
        "permanents" | "graveyard" | "hand" => {
            l.get(2).and_then(who).zip(l.get(4).and_then(num::<usize>)).map(|(p, n)| {
                let c = l.get(3).and_then(name_opt);
                match k.as_str() {
                    "permanents" => Assert::Permanents(p, c, n),
                    "graveyard" => Assert::Graveyard(p, c, n),
                    _ => Assert::Hand(p, c, n),
                }
            })
        }
        "exile" => l
            .get(3)
            .and_then(text)
            .zip(l.get(4).and_then(num::<usize>))
            .map(|(c, n)| Assert::Exile(l.get(2).and_then(who), c, n)),
        "pt" => match (l.get(2).and_then(who), l.get(3).and_then(text), l.get(4).and_then(num), l.get(5).and_then(num))
        {
            (Some(p), Some(c), Some(pw), Some(t)) => Some(Assert::Pt(p, c, pw, t)),
            _ => None,
        },
        "tapped" => {
            l.get(3).and_then(text).map(|c| Assert::Tapped(c, l.get(4).and_then(text).as_deref() == Some("yes")))
        }
        "counters" => match (l.get(2).and_then(text), l.get(3).and_then(text), l.get(4).and_then(num)) {
            (Some(c), Some(k), Some(n)) => Some(Assert::Counters(c, k, n)),
            _ => None,
        },
        "has" => match (l.get(2).and_then(who), l.get(3).and_then(text), l.get(4).and_then(text)) {
            (Some(p), Some(c), Some(k)) => {
                Some(Assert::Has(p, c, k, l.get(5).and_then(text).as_deref() == Some("yes")))
            }
            _ => None,
        },
        "type" | "subtype" => match (l.get(2).and_then(text), l.get(3).and_then(text)) {
            (Some(c), Some(t)) => {
                let yes = l.get(4).and_then(text).as_deref() == Some("yes");
                Some(if k == "type" { Assert::Type(c, t, yes) } else { Assert::Subtype(c, t, yes) })
            }
            _ => None,
        },
        "tapped-count" => match (l.get(2).and_then(text), l.get(4).and_then(num)) {
            (Some(c), Some(n)) => Some(Assert::TappedCount(c, l.get(3).and_then(text).as_deref() == Some("yes"), n)),
            _ => None,
        },
        // `(assert library A 40)`, or by name `(assert library A "Forest" 2)`.
        "library" => match (l.get(2).and_then(who), l.get(3), l.get(4).and_then(num)) {
            (Some(p), Some(Sx::Str(c, _)), Some(n)) => Some(Assert::LibraryNamed(p, c.clone(), n)),
            (Some(p), Some(x), None) => num(x).map(|n| Assert::Library(p, n)),
            _ => None,
        },
        // `(assert library-at A 1 "Swamp")`: 1 the top, 2 the next, -1 the bottom.
        "library-at" => match (l.get(2).and_then(who), l.get(3).and_then(num::<i64>), l.get(4).and_then(text)) {
            (Some(p), Some(i), Some(c)) if i != 0 && l.len() == 5 => Some(Assert::LibraryAt(p, i, c)),
            _ => None,
        },
        "player-counters" => match (l.get(2).and_then(who), l.get(3).and_then(text), l.get(4).and_then(num)) {
            (Some(p), Some(k), Some(n)) if l.len() == 5 => Some(Assert::PlayerCounters(p, k, n)),
            _ => None,
        },
        "won" => l.get(2).and_then(who).filter(|_| l.len() == 3).map(Assert::Won),
        "lost" => l.get(2).and_then(who).filter(|_| l.len() == 3).map(Assert::Lost),
        "draw" => (l.len() == 2).then_some(Assert::Draw),
        // `(assert asked B sacrifice)`, `(assert asked B sacrifice 2)`.
        "asked" => match (l.get(2).and_then(who), l.get(3).and_then(text), l.get(4)) {
            (Some(p), Some(k), None) => Some(Assert::Asked(p, k, None)),
            (Some(p), Some(k), Some(x)) if l.len() == 5 => num(x).map(|n| Assert::Asked(p, k, Some(n))),
            _ => None,
        },
        // `(assert asked-order sacrifice A B C)`.
        "asked-order" => {
            let ps: Option<Vec<PlayerId>> = l.get(4..).and_then(|v| v.iter().map(who).collect());
            match (l.get(2).and_then(text), l.get(3).and_then(who), ps) {
                (Some(k), Some(p), Some(mut rest)) => {
                    rest.insert(0, p);
                    Some(Assert::AskedOrder(k, rest))
                }
                _ => None,
            }
        }
        "damage" => match (l.get(2).and_then(who), l.get(3).and_then(text), l.get(4).and_then(num)) {
            (Some(p), Some(c), Some(n)) => Some(Assert::Damage(p, c, n)),
            _ => None,
        },
        "mv" => l.get(2).and_then(text).zip(l.get(3).and_then(num)).map(|(c, n)| Assert::ManaValue(c, n)),
        // `(assert monarch B)`, `(assert monarch none)`.
        "monarch" if l.len() == 3 => match l.get(2) {
            Some(Sx::Atom(a, _)) if a == "none" => Some(Assert::Monarch(None)),
            x => x.and_then(who).map(|p| Assert::Monarch(Some(p))),
        },
        // `(assert day-night day)`, `night`, `neither`.
        "day-night" if l.len() == 3 => match l.get(2) {
            Some(Sx::Atom(a, _)) if a == "day" => Some(Assert::DayNight(Some(tcg_kernel::DayNight::Day))),
            Some(Sx::Atom(a, _)) if a == "night" => Some(Assert::DayNight(Some(tcg_kernel::DayNight::Night))),
            Some(Sx::Atom(a, _)) if a == "neither" => Some(Assert::DayNight(None)),
            _ => None,
        },
        // `(assert command A "Name" 1)`, `(assert command A - 0)`.
        "command" => l
            .get(2)
            .and_then(who)
            .zip(l.get(4).and_then(num::<usize>))
            .filter(|_| l.len() == 5)
            .map(|(p, n)| Assert::Command(p, l.get(3).and_then(name_opt), n)),
        // `(assert commander-damage B "Name" 21)`.
        "commander-damage" => match (l.get(2).and_then(who), l.get(3).and_then(text), l.get(4).and_then(num)) {
            (Some(p), Some(c), Some(n)) if l.len() == 5 => Some(Assert::CommanderDamage(p, c, n)),
            _ => None,
        },
        "stack" => l.get(2).and_then(num).map(Assert::Stack),
        _ => None,
    }
}

/// Whether an assertion holds in the game now.
fn eval_assert(g: &Game, log: &[Asked], a: &Assert) -> Result<(), String> {
    let v = g.view(Audience::Omniscient);
    let name_is = |o: ObjectId, n: &str| names_match(g, o, n);
    let names = |os: &[ObjectId]| -> Vec<String> {
        os.iter().map(|o| g.chars(*o).map_or_else(|| "?".into(), |c| c.name.clone())).collect()
    };
    match a {
        Assert::LibraryNamed(p, c, n) => {
            let k = g.library(*p).iter().filter(|o| name_is(**o, c)).count();
            (k == *n).then_some(()).ok_or(format!("library of {}: {k} {c}, expected {n}", player_name(*p)))
        }
        Assert::LibraryAt(p, i, c) => {
            // The library is stored bottom first: position 1 is its last card.
            let lib = g.library(*p);
            let at = if *i > 0 {
                lib.len().checked_sub(*i as usize)
            } else {
                Some((-*i - 1) as usize).filter(|k| *k < lib.len())
            };
            match at.map(|k| lib[k]) {
                Some(o) if name_is(o, c) => Ok(()),
                found => Err(format!(
                    "library of {} at {i}: {:?}, expected {c} (top first: {:?})",
                    player_name(*p),
                    found.map(|o| names(&[o])),
                    names(&lib.iter().rev().copied().collect::<Vec<_>>())
                )),
            }
        }
        Assert::PlayerCounters(p, k, n) => {
            let m: u32 = v.players[p.0 as usize].counters.iter().filter(|(x, _)| x == k).map(|(_, m)| *m).sum();
            (m == *n).then_some(()).ok_or(format!("{k} counters on {}: {m}, expected {n}", player_name(*p)))
        }
        Assert::Won(p) => (g.outcome() == Some(tcg_kernel::Outcome::Win(*p))).then_some(()).ok_or(format!(
            "{} won: the outcome is {:?}",
            player_name(*p),
            g.outcome()
        )),
        Assert::Lost(p) => v.players[p.0 as usize].lost.then_some(()).ok_or(format!(
            "{} lost: still in the game (outcome {:?})",
            player_name(*p),
            g.outcome()
        )),
        Assert::Draw => (g.outcome() == Some(tcg_kernel::Outcome::Draw))
            .then_some(())
            .ok_or(format!("a draw: the outcome is {:?}", g.outcome())),
        Assert::Asked(p, k, n) => {
            let m = questions(log, k).iter().filter(|q| *q == p).count();
            let ok = match n {
                Some(n) => m == *n,
                None => m > 0,
            };
            ok.then_some(()).ok_or(format!(
                "{} asked {k}: {m} times, expected {}",
                player_name(*p),
                n.map_or("at least once".into(), |n| n.to_string())
            ))
        }
        Assert::AskedOrder(k, want) => {
            let got = questions(log, k);
            (got == *want).then_some(()).ok_or(format!(
                "asked {k} in order: {}, expected {}",
                got.iter().map(|p| player_name(*p)).collect::<String>(),
                want.iter().map(|p| player_name(*p)).collect::<String>()
            ))
        }
        Assert::Life(p, n) => {
            let l = g.life(*p);
            (l == *n).then_some(()).ok_or(format!("life of P{}: {l}, expected {n}", p.0))
        }
        Assert::Permanents(p, c, n) => {
            let k = v
                .battlefield
                .iter()
                .filter(|o| o.controller == *p && c.as_ref().is_none_or(|c| name_is(o.id, c)))
                .count();
            (k == *n).then_some(()).ok_or(format!("permanents P{} {c:?}: {k}, expected {n}", p.0))
        }
        Assert::Graveyard(p, c, n) | Assert::Hand(p, c, n) => {
            let zone = if matches!(a, Assert::Graveyard(..)) {
                &v.players[p.0 as usize].graveyard
            } else {
                &v.players[p.0 as usize].hand
            };
            let k = zone.iter().filter(|o| c.as_ref().is_none_or(|c| name_is(o.id, c))).count();
            (k == *n).then_some(()).ok_or(format!("{a:?}: {k}"))
        }
        Assert::Exile(p, c, n) => {
            // "-": any card (assertExileCount(player, n)).
            let k = v
                .exile
                .iter()
                .filter(|o| (c == "-" || name_is(o.id, c)) && p.is_none_or(|p| o.controller == p))
                .count();
            (k == *n).then_some(()).ok_or(format!("exile {c}: {k}, expected {n}"))
        }
        Assert::Pt(p, c, pw, t) => {
            let found: Vec<(Option<i32>, Option<i32>)> = v
                .battlefield
                .iter()
                .filter(|o| o.controller == *p && name_is(o.id, c))
                .filter_map(|o| g.chars(o.id).map(|x| (x.power, x.toughness)))
                .collect();
            found
                .contains(&(Some(*pw), Some(*t)))
                .then_some(())
                .ok_or(format!("{c} P{}: {found:?}, expected {pw}/{t}", p.0))
        }
        Assert::Tapped(c, t) => {
            let found: Vec<bool> = v.battlefield.iter().filter(|o| name_is(o.id, c)).map(|o| o.tapped).collect();
            found.contains(t).then_some(()).ok_or(format!("{c} tapped {found:?}, expected {t}"))
        }
        Assert::Has(p, c, k, want) => {
            let found: Vec<bool> = v
                .battlefield
                .iter()
                .filter(|o| o.controller == *p && name_is(o.id, c))
                .filter_map(|o| {
                    g.chars(o.id).map(|x| {
                        // XMage's "green-mana": a basic land type's mana ability (305.6), the
                        // land's own or lent (`lent_mana`).
                        let color = ["white", "blue", "black", "red", "green"]
                            .iter()
                            .position(|c| k.strip_suffix("-mana") == Some(*c));
                        match color {
                            Some(i) => {
                                let basic = ["plains", "island", "swamp", "mountain", "forest"][i];
                                x.lent_mana & (1 << i) != 0
                                    || (x.is(tcg_ir::CardType::Land) && x.subtypes.iter().any(|s| s == basic))
                            }
                            // "{T}: Add one mana of any color", printed or granted.
                            None if k == "any-color-mana" => x.abilities.iter().any(|a| {
                                let tcg_kernel::AbilityRef::Card { card, index } = &a.def else { return false };
                                let ability = g.db().get(*card).and_then(|d| d.abilities.get(usize::from(*index)));
                                matches!(ability.map(tcg_ir::Ability::unhidden),
                                Some(tcg_ir::Ability::Activated { program, .. }) if program.body.iter().any(|s| {
                                    matches!(s, tcg_ir::Stmt::Verb(tcg_ir::Verb::AddMana {
                                        mana: tcg_ir::ManaSpec::OneOf(cs), ..
                                    }) if cs.len() == 5)
                                }))
                            }),
                            None => x.has(k),
                        }
                    })
                })
                .collect();
            found.contains(want).then_some(()).ok_or(format!("{c} has {k}: {found:?}, expected {want}"))
        }
        Assert::Type(c, t, want) | Assert::Subtype(c, t, want) => {
            let sub = matches!(a, Assert::Subtype(..));
            let found: Vec<bool> = v
                .battlefield
                .iter()
                .filter(|o| name_is(o.id, c))
                .filter_map(|o| g.chars(o.id))
                .map(|x| {
                    if sub {
                        x.subtypes.iter().any(|s| s == t)
                    } else {
                        tcg_ir::CardType::parse(t).is_some_and(|ty| x.is(ty))
                    }
                })
                .collect();
            found.contains(want).then_some(()).ok_or(format!("{c} {t}: {found:?}, expected {want}"))
        }
        Assert::TappedCount(c, t, n) => {
            let k = v.battlefield.iter().filter(|o| name_is(o.id, c) && o.tapped == *t).count();
            (k == *n).then_some(()).ok_or(format!("{c} tapped={t}: {k}, expected {n}"))
        }
        Assert::Library(p, n) => {
            let k = v.players[p.0 as usize].library as usize;
            (k == *n).then_some(()).ok_or(format!("library P{}: {k}, expected {n}", p.0))
        }
        Assert::Damage(p, c, n) => {
            let found: Vec<u32> =
                v.battlefield.iter().filter(|o| o.controller == *p && name_is(o.id, c)).map(|o| o.damage).collect();
            found.contains(n).then_some(()).ok_or(format!("{c} damage {found:?}, expected {n}"))
        }
        Assert::ManaValue(c, n) => {
            let found: Vec<u32> = v
                .battlefield
                .iter()
                .filter(|o| name_is(o.id, c))
                .filter_map(|o| g.chars(o.id).map(|x| x.mana_cost.map_or(0, |m| m.mana_value())))
                .collect();
            (!found.is_empty() && found.iter().all(|m| m == n))
                .then_some(())
                .ok_or(format!("{c} mana value {found:?}, expected {n}"))
        }
        Assert::Monarch(want) => (g.monarch() == *want).then_some(()).ok_or(format!(
            "the monarch: {}, expected {}",
            g.monarch().map_or("none".into(), |p| player_name(p).to_string()),
            want.map_or("none".into(), |p| player_name(p).to_string())
        )),
        Assert::DayNight(want) => {
            (g.day_night() == *want).then_some(()).ok_or(format!("day/night: {:?}, expected {want:?}", g.day_night()))
        }
        Assert::Command(p, c, n) => {
            let k =
                v.command.iter().filter(|o| o.controller == *p && c.as_ref().is_none_or(|c| name_is(o.id, c))).count();
            (k == *n).then_some(()).ok_or(format!("command zone of {} {c:?}: {k}, expected {n}", player_name(*p)))
        }
        Assert::CommanderDamage(p, c, n) => {
            // A commander is its card (903.3): found by its key in whatever zone it is now.
            let zones = v
                .players
                .iter()
                .flat_map(|x| x.hand.iter().chain(&x.graveyard))
                .chain(&v.battlefield)
                .chain(&v.stack)
                .chain(&v.exile)
                .chain(&v.command);
            let named: Vec<u32> = zones
                .filter(|o| o.card.and_then(|k| g.db().get(k)).is_some_and(|d| d.name == *c))
                .map(|o| o.key)
                .collect();
            let m: u32 = g
                .commanders()
                .iter()
                .filter(|x| named.contains(&x.key))
                .flat_map(|x| x.damage.iter().filter(|(q, _)| q == p).map(|(_, k)| *k))
                .sum();
            (m == *n)
                .then_some(())
                .ok_or(format!("combat damage from commander {c} to {}: {m}, expected {n}", player_name(*p)))
        }
        Assert::Stack(n) => {
            let k = g.stack_len();
            (k == *n).then_some(()).ok_or(format!("stack size {k}, expected {n}"))
        }
        Assert::Counters(c, k, n) => {
            let found: Vec<u32> = v
                .battlefield
                .iter()
                .filter(|o| name_is(o.id, c))
                .map(|o| o.counters.iter().filter(|(x, _)| x == k).map(|(_, m)| *m).sum())
                .collect();
            found.contains(n).then_some(()).ok_or(format!("{c} {k} counters {found:?}, expected {n}"))
        }
    }
}
