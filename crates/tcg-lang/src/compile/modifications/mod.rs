//! Modifications (arch: language.ir.families): what a continuous effect does to the objects it affects, and colors.

use super::*;

/// What the list forms of every modification subfamily read: `num`, the number at an index; `types`, card
/// types; `words`, subtypes. Each subfamily function opens with it (the names passed in: a macro's own
/// would be hidden from the arms).
macro_rules! mod_kit {
    ($head:ident, $x:ident, $l:ident => $num:ident, $types:ident, $words:ident) => {
        #[allow(unused_variables)]
        let $num = |i: usize, cx: &mut Cx| -> Result<Expr, Error> {
            let a = $l.get(i).ok_or_else(|| Error { message: format!("({} P T)", $head), span: $x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            Ok(e)
        };
        #[allow(unused_variables)]
        let $types = |items: &[Sx]| -> Result<Vec<CardType>, Error> {
            items
                .iter()
                .map(|t| {
                    CardType::parse(atom(t, "card type")?)
                        .ok_or_else(|| Error { message: "unknown card type".into(), span: t.span() })
                })
                .collect()
        };
        #[allow(unused_variables)]
        let $words = |items: &[Sx]| -> Result<Vec<String>, Error> {
            items.iter().map(|t| atom(t, "subtype").map(str::to_lowercase)).collect()
        };
    };
}

mod abilities;
mod combat;
mod copy;
mod permissions;
mod players;
mod pt;
mod types;

/// One subfamily's list forms: `None` when `head` is none of them.
type Subfamily = fn(&str, &Sx, &[Sx], &mut Cx) -> Result<Option<Mod>, Error>;

/// The subfamilies, in the order of the language reference.
const SUBFAMILIES: [Subfamily; 7] = [
    copy::modification_copy,
    types::modification_types,
    abilities::modification_abilities,
    pt::modification_pt,
    combat::modification_combat,
    permissions::modification_permissions,
    players::modification_players,
];

/// The stated color "colorless": no color bit (it overrides the mana cost's colors).
pub(super) const COLORLESS: ColorIndex = 5;

pub(super) fn colors(items: &[Sx]) -> Result<Vec<ColorIndex>, Error> {
    items
        .iter()
        .map(|c| match atom(c, "color")? {
            "white" | "W" => Ok(0),
            "blue" | "U" => Ok(1),
            "black" | "B" => Ok(2),
            "red" | "R" => Ok(3),
            "green" | "G" => Ok(4),
            // 105.2c: colorless, a stated color that is no color (devoid, 702.114a).
            "colorless" => Ok(COLORLESS),
            _ => err(c, "a color: white blue black red green"),
        })
        .collect()
}

/// arch: language.ir.layers
pub(super) fn modification(x: &Sx, cx: &mut Cx) -> Result<Mod, Error> {
    let l = list(x, "a modification")?;
    super::signature::check("modifications", x)?;
    let head = x.head().unwrap_or("");
    // The rules only about players (their doc lines begin "Players:" and say nothing of objects)
    // apply to no object.
    const PLAYERS_ONLY: [&str; 23] = [
        "alternative-cost",
        "ascends",
        "cant-cast",
        "cant-gain-life",
        "cant-pay-life-for-costs",
        "cant-play-lands",
        "cant-sacrifice-for-costs",
        "cant-search",
        "cast-from-top",
        "damage-cant-be-prevented",
        "extra-land-drops",
        "extra-vote",
        "flash-for",
        "keep-mana",
        "lands-from-top",
        "life-cant-change",
        "look-at-top",
        "no-max-hand-size",
        "play-from-top",
        "protection-from-everything",
        "repeat-action",
        "reveal-top",
        "skip-step",
    ];
    if cx.it == Some(Ty::Object) && PLAYERS_ONLY.contains(&head) {
        return err(x, format!("`{head}` is a rule about players: on objects it is never read"));
    }
    for sub in SUBFAMILIES {
        if let Some(m) = sub(head, x, l, cx)? {
            return Ok(m);
        }
    }
    err(x, format!("unknown modification `{head}`"))
}
