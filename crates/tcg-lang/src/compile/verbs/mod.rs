//! The verbs (arch: language.ir.program): each verb form and its options, one file per subfamily (the headings of the
//! language reference); here the dispatcher and what the subfamilies share.

use super::*;

/// What the arms of every verb subfamily read: `objs`, an argument that is objects; `typed`, an argument
/// of one of the given types. Each subfamily function opens with it (the names passed in: a macro's own
/// would be hidden from the arms).
macro_rules! verb_kit {
    ($head:ident, $x:ident, $pos:ident => $objs:ident, $typed:ident) => {
        #[allow(unused_variables)]
        let $objs = |i: usize, cx: &mut Cx| -> Result<Expr, Error> {
            let a = $pos.get(i).ok_or_else(|| Error { message: format!("({} OBJECTS)", $head), span: $x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
            Ok(e)
        };
        #[allow(unused_variables)]
        let $typed = |i: usize, want: &[Ty], cx: &mut Cx| -> Result<Expr, Error> {
            let a = $pos.get(i).ok_or_else(|| Error {
                message: format!("missing argument {} of {}", i + 1, $head),
                span: $x.span(),
            })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, want, &format!("{want:?}"))?;
            Ok(e)
        };
    };
}

mod control;
mod counters;
mod damage;
mod designations;
mod faces;
mod mana;
mod stack;
mod tokens;
mod turn;
mod zones;

/// `:attacks X`: the player or planeswalker the objects enter attacking (508.4).
fn attacks_opt(named: &Named, cx: &mut Cx) -> Result<Option<Expr>, Error> {
    match named.get("attacks").copied().flatten() {
        Some(a) => {
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Target, Ty::Player, Ty::Object], "a player or planeswalker")?;
            Ok(Some(e))
        }
        None => Ok(None),
    }
}

/// `:as-spell PRED`: what the spell must be (601.3e).
fn as_spell_opt(named: &Named, cx: &mut Cx) -> Result<Option<Pred>, Error> {
    named.get("as-spell").copied().flatten().map(|p| pred(p, cx)).transpose()
}

/// `:is (MOD…)` (611.2e): the rule the entering permanent has from the moment it enters.
fn entering_as(mods: &[Sx], cx: &mut Cx) -> Result<tcg_ir::Rule, Error> {
    let saved = cx.it.replace(Ty::Object);
    let compiled = mods.iter().map(|m| super::modifications::modification(m, cx)).collect::<Result<Vec<_>, _>>();
    cx.it = saved;
    let compiled = compiled?;
    for (m, sx) in compiled.iter().zip(mods) {
        // 611.2e is about characteristics: a layer of 613.1, other than copying and control.
        if matches!(m.layer(), None | Some(tcg_ir::Layer::Copy | tcg_ir::Layer::Control)) {
            return err(sx, ":is takes characteristics (611.2e): types, colors, abilities, power and toughness");
        }
    }
    Ok(tcg_ir::Rule::Affect { set: Expr::It, mods: compiled })
}

/// `:face-down :is (MOD…)` (708.2): the characteristics the effect lists, as a definition.
fn listed(at: &Sx, mods: &[Sx], cx: &mut Cx) -> Result<tcg_ir::CardDef, Error> {
    let word = |s: &str, sx: &Sx| Sx::Atom(s.into(), sx.span());
    let mut items = vec![word("card", at), Sx::Str(String::new(), at.span())];
    let mut typed = false;
    for m in mods {
        let l = list(m, "(MOD…)")?;
        let field = match m.head() {
            Some("set-types") => "types",
            Some("set-subtypes") => "subtypes",
            Some("set-colors") => "colors",
            Some("set-base-pt") => "pt",
            _ => {
                return err(
                    m,
                    "a face-down permanent has only what the effect lists (708.2): set-types, set-subtypes, set-colors, set-base-pt",
                );
            }
        };
        typed |= field == "types";
        let mut f = l.to_vec();
        f[0] = word(field, m);
        items.push(Sx::List(f, m.span()));
    }
    if !typed {
        return err(at, ":face-down :is (…) lists its types: (set-types …) (708.2)");
    }
    compile_card(&Sx::List(items, at.span()), cx.prelude)
}

/// One subfamily's forms: `None` when `head` is none of them.
type Subfamily = fn(&str, &Sx, &[&Sx], &Named, &mut Cx) -> Result<Option<Verb>, Error>;

/// The subfamilies, in the order of the language reference.
const SUBFAMILIES: [Subfamily; 10] = [
    zones::verb_zones,
    mana::verb_mana,
    faces::verb_faces,
    counters::verb_counters,
    stack::verb_stack,
    tokens::verb_tokens,
    damage::verb_damage,
    control::verb_control,
    designations::verb_designations,
    turn::verb_turn,
];

pub(super) fn verb(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Verb, Error> {
    // 614.12a, 400.7: as it enters, `this` is still the card moving: a verb on it acts on that card,
    // and the permanent it becomes is a new object. Only `enter-tapped` and effects carry over.
    if cx.as_enters && head != "enter-tapped" && pos.iter().any(|a| a.atom() == Some("this")) {
        return err(
            x,
            format!(
                "`({head} this …)` in `as-enters` acts on the card before it enters, and is lost (614.12a, 400.7): use `replace … (modify …)` or an `effect`"
            ),
        );
    }
    for sub in SUBFAMILIES {
        if let Some(v) = sub(head, x, pos, named, cx)? {
            return Ok(v);
        }
    }
    err(x, format!("unknown statement `{head}`"))
}
