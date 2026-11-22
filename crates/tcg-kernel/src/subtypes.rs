//! Subtype sets (205.3), generated from `docs/cr/cr.txt` (CR effective Nov 6, 2026) by the
//! list in each rule; `subtype_sets_match_the_cr` (tcg-harness) checks them against the CR.
//! Names are compared on their letters and digits only, lower case ("Power-Plant", "Urza's").
//! A subtype in none of these sets is a creature type (205.3m: creatures and kindreds share
//! the creature types, the longest list, which also grows with every set).

/// The set a subtype belongs to (205.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SubtypeSet {
    Artifact,
    Enchantment,
    Land,
    Planeswalker,
    Spell,
    /// 205.3q: Siege, the only battle type.
    Battle,
    Creature,
}

/// 205.3g: the artifact types.
pub const ARTIFACT: [&str; 24] = [
    "attraction",
    "blood",
    "bobblehead",
    "book",
    "clue",
    "communicator",
    "contraption",
    "equipment",
    "food",
    "fortification",
    "gold",
    "heartwood",
    "incubator",
    "infinity",
    "junk",
    "lander",
    "map",
    "mutagen",
    "powerstone",
    "spacecraft",
    "stone",
    "treasure",
    "vehicle",
    "vibranium",
];

/// 205.3h: the enchantment types.
pub const ENCHANTMENT: [&str; 13] = [
    "aura",
    "background",
    "cartouche",
    "case",
    "class",
    "curse",
    "plan",
    "role",
    "room",
    "rune",
    "saga",
    "shard",
    "shrine",
];

/// 205.3i: the land types.
pub const LAND: [&str; 17] = [
    "cave",
    "desert",
    "forest",
    "gate",
    "island",
    "lair",
    "locus",
    "mine",
    "mountain",
    "plains",
    "planet",
    "powerplant",
    "sphere",
    "swamp",
    "tower",
    "town",
    "urzas",
];

/// 205.3j: the planeswalker types.
pub const PLANESWALKER: [&str; 87] = [
    "ajani",
    "aminatou",
    "angrath",
    "arlinn",
    "arzakon",
    "ashiok",
    "bahamut",
    "basri",
    "bolas",
    "calix",
    "chandra",
    "comet",
    "dack",
    "dakkon",
    "daretti",
    "davriel",
    "dellian",
    "dihada",
    "domri",
    "dovin",
    "dyfed",
    "ellywick",
    "elminster",
    "elspeth",
    "estrid",
    "feroz",
    "freyalise",
    "garruk",
    "gideon",
    "greensleeves",
    "grist",
    "guff",
    "huatli",
    "jace",
    "jared",
    "jaya",
    "jeska",
    "kaito",
    "karn",
    "kasmina",
    "kaya",
    "kiora",
    "koth",
    "liliana",
    "lolth",
    "lukka",
    "minsc",
    "mordenkainen",
    "nahiri",
    "narset",
    "niko",
    "nissa",
    "nixilis",
    "oko",
    "quintorius",
    "ral",
    "rowan",
    "saheeli",
    "samut",
    "sarkhan",
    "serra",
    "sifa",
    "sivitri",
    "sorin",
    "szat",
    "tamiyo",
    "tasha",
    "teferi",
    "teyo",
    "tezzeret",
    "thomil",
    "tibalt",
    "tyvar",
    "ugin",
    "urza",
    "venser",
    "vivien",
    "vraska",
    "vronos",
    "will",
    "windgrace",
    "worzel",
    "wrenn",
    "xenagos",
    "yanggu",
    "yanling",
    "zariel",
];

/// 205.3k: the spell types.
pub const SPELL: [&str; 5] = ["adventure", "arcane", "lesson", "omen", "trap"];

/// A subtype name as compared: letters and digits only, lower case.
pub fn normalized(s: &str) -> alloc::string::String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl SubtypeSet {
    /// The card types this set's subtypes are correlated with (205.3g-k, 205.3m, 205.3q):
    /// creature types go with creature and kindred, spell types with instant and sorcery.
    pub fn correlated(self, t: tcg_ir::CardType) -> bool {
        use tcg_ir::CardType as T;
        match self {
            SubtypeSet::Artifact => t == T::Artifact,
            SubtypeSet::Enchantment => t == T::Enchantment,
            SubtypeSet::Land => t == T::Land,
            SubtypeSet::Planeswalker => t == T::Planeswalker,
            SubtypeSet::Spell => matches!(t, T::Instant | T::Sorcery),
            SubtypeSet::Battle => t == T::Battle,
            SubtypeSet::Creature => matches!(t, T::Creature | T::Kindred),
        }
    }
}

/// The set a subtype belongs to (205.3).
pub fn set_of(s: &str) -> SubtypeSet {
    let n = normalized(s);
    let n = n.as_str();
    if ARTIFACT.contains(&n) {
        SubtypeSet::Artifact
    } else if ENCHANTMENT.contains(&n) {
        SubtypeSet::Enchantment
    } else if LAND.contains(&n) {
        SubtypeSet::Land
    } else if PLANESWALKER.contains(&n) {
        SubtypeSet::Planeswalker
    } else if SPELL.contains(&n) {
        SubtypeSet::Spell
    } else if n == "siege" {
        SubtypeSet::Battle
    } else {
        SubtypeSet::Creature
    }
}
