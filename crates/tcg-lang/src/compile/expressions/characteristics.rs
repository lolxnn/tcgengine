//! Expressions (arch: language.ir.families): Characteristics and counters: power, mana value, colors, types, names, devotion.

use super::*;

/// The list forms of this subfamily (see `expr`); `None`: not one of them.
pub(super) fn expr_characteristics(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<(Expr, Ty)>, Error> {
    expr_kit!(head, x, l => one, b);
    Ok(Some(match head {
        //: (colors-among OBJECTS)
        //: The number of different colors among the objects (105.1). Yields a number.
        "colors-among" => (Expr::ColorsAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        //: (card-types-among OBJECTS)
        //: The number of different card types among the objects (205.2a). Yields a number.
        "card-types-among" => (Expr::CardTypesAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        //: (names-among OBJECTS)
        //: The number of different names among the objects, "differently named" (201.2b); an object without a
        //: name adds none. Yields a number.
        "names-among" => (Expr::NamesAmong(b(one(cx, &[Ty::Object, Ty::Objects])?)), Ty::Int),
        //: (counter-kinds OBJECT)
        //: The number of kinds of counters on the object (122.1). Yields a number.
        "counter-kinds" => (Expr::CounterKinds(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (party-size PLAYERS)
        //: The number of creatures in the player's party: up to one each of Cleric, Rogue, Warrior and Wizard
        //: (700.8), counted to get the highest result (700.8b); several players are summed. Yields a number.
        "party-size" => (Expr::PartySize(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Int),
        //: (devotion PLAYERS COLOR [COLOR])
        //: The player's devotion to the color, or to the two colors: the mana symbols of those colors among the
        //: mana costs of permanents they control (700.5). Yields a number.
        "devotion" => {
            let p =
                l.get(1).ok_or_else(|| Error { message: "(devotion PLAYER COLOR [COLOR])".into(), span: x.span() })?;
            let (pe, pt) = expr(p, cx)?;
            expect(p, pt, &[Ty::Player, Ty::Players], "a player")?;
            let cs = super::modifications::colors(&l[2..])?;
            if cs.is_empty() || cs.len() > 2 || cs.iter().any(|&c| c > 4) {
                return err(x, "(devotion PLAYER COLOR [COLOR]): one or two colors");
            }
            (Expr::Devotion(b(pe), cs.iter().fold(0u8, |m, &c| m | (1 << c))), Ty::Int)
        }
        //: (unlocked-doors OBJECTS)
        //: The number of unlocked halves (doors, 709.5j) among the Rooms (709.5c). Yields a number.
        "unlocked-doors" => (Expr::UnlockedDoors(b(one(cx, &[Ty::Objects, Ty::Object])?)), Ty::Int),
        //: (counters-of-kind OBJECT I)
        //: How many counters there are of the object's kind of counters number I, from 0 (122.1): `(for-each i
        //: (counter-kinds X) …)` goes through them; an object that has left, as it last existed (608.2h). Yields
        //: a number.
        "counters-of-kind" => {
            let o = one(cx, &[Ty::Object])?;
            let i = l.get(2).ok_or_else(|| Error { message: "(counters-of-kind O I)".into(), span: x.span() })?;
            let (e, t) = expr(i, cx)?;
            expect(i, t, &[Ty::Int], "a number")?;
            (Expr::CountersOfKind(b(o), b(e)), Ty::Int)
        }
        //: (mana-cost-of OBJECT)
        //: The object's mana cost (202.1); no value if it has none. Yields a mana cost.
        "mana-cost-of" => (Expr::ManaCostOf(b(one(cx, &[Ty::Object])?)), Ty::Mana),
        //: (power OBJECT)
        //: The object's power (208.1), as it last existed if it has left (608.2h); 0 if it has none. Yields a
        //: number.
        "power" => (Expr::Power(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (toughness OBJECT)
        //: The object's toughness (208.1), as it last existed if it has left (608.2h); 0 if it has none. Yields a
        //: number.
        "toughness" => (Expr::Toughness(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (mana-value OBJECT)
        //: The object's mana value (202.3), as it last existed if it has left (608.2h). Yields a number.
        "mana-value" => (Expr::ManaValue(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (counters OBJECT-OR-PLAYER KIND)
        //: The number of counters of that kind on the object or the player (122.1), on an object that has left
        //: as it last existed (608.2h); the kind `any` counts every kind. Yields a number.
        "counters" => {
            let o = one(cx, &[Ty::Object, Ty::Player])?;
            let k = atom(
                l.get(2).ok_or_else(|| Error { message: "(counters OBJ KIND)".into(), span: x.span() })?,
                "counter kind",
            )?;
            (Expr::Counters(b(o), k.to_string()), Ty::Int)
        }
        _ => return Ok(None),
    }))
}
