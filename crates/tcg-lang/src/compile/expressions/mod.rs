//! Expressions (arch: language.ir.families): Atoms.
//!
//! Here the atoms (`this`, `x`, `it`, `you`, …), bindings and selectors, and the dispatcher of a list form
//! to its subfamily, one file each (the headings of the language reference); predicates are in
//! `predicates.rs`.

use super::*;

/// What the list forms of every expression subfamily read: `one`, the first argument, of one of the given
/// types; `b`, a box. Each subfamily function opens with it (the names passed in: a macro's own would be
/// hidden from the arms).
macro_rules! expr_kit {
    ($head:ident, $x:ident, $l:ident => $one:ident, $b:ident) => {
        #[allow(unused_variables)]
        let $one = |cx: &mut Cx, want: &[Ty]| -> Result<Expr, Error> {
            let a = $l.get(1).ok_or_else(|| Error { message: format!("({} …)", $head), span: $x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, want, &format!("{want:?}"))?;
            Ok(e)
        };
        #[allow(unused_variables)]
        let $b = Box::new;
    };
}

mod casting;
mod characteristics;
mod history;
mod objects;
mod players;
mod values;
mod votes;

/// One subfamily's list forms: `None` when `head` is none of them.
type Subfamily = fn(&str, &Sx, &[Sx], &mut Cx) -> Result<Option<(Expr, Ty)>, Error>;

/// The subfamilies, in the order of the language reference.
const SUBFAMILIES: [Subfamily; 7] = [
    values::expr_values,
    players::expr_players,
    objects::expr_objects,
    characteristics::expr_characteristics,
    history::expr_history,
    casting::expr_casting,
    votes::expr_votes,
];

pub(super) fn expr(x: &Sx, cx: &mut Cx) -> Result<(Expr, Ty), Error> {
    super::signature::check("expressions", x)?;
    if let Some(a) = x.atom() {
        if let Ok(n) = a.parse::<i64>() {
            return Ok((Expr::Int(n), Ty::Int));
        }
        // A mana cost literal ({2}{U}).
        if a.starts_with('{') {
            return Ok((Expr::Mana(mana(x)?), Ty::Mana));
        }
        return match a {
            //: (this)
            //: Atom: the object the ability is on: this card, spell or permanent. Yields an object.
            "this" => Ok((Expr::This, Ty::Object)),
            // 107.3: X, unless a binding named `x` is in scope.
            //: (x)
            //: Atom: the value of X announced for this spell or ability, or for the spell this permanent was
            //: (107.3); a binding named `x` in scope shadows it. Yields a number.
            "x" if cx.lookup("x").is_none() => Ok((Expr::X, Ty::Int)),
            //: (it)
            //: Atom: inside the modifications of an `affect`, the object being affected, one at a time. Yields an
            //: object. In an `affect` on players it is refused: nothing sets it to the player (611.3a). Elsewhere,
            //: inside the number of a `power`, `toughness` or `mana-value` comparison: the object being checked.
            "it" if cx.it == Some(Ty::Player) => err(
                x,
                "`it` in an `affect` on players is never the player: name the players in the modification (611.3a)",
            ),
            "it" if cx.it.is_some() => Ok((Expr::It, cx.it.expect("it"))),
            //: (you)
            //: Atom: the ability's controller (109.5). Yields a player.
            "you" => Ok((Expr::You, Ty::Player)),
            //: (true)
            //: Atom: yes. Yields yes/no.
            "true" => Ok((Expr::Bool(true), Ty::Bool)),
            //: (false)
            //: Atom: no. Yields yes/no.
            "false" => Ok((Expr::Bool(false), Ty::Bool)),
            _ => {
                if let Some((b, t)) = cx.lookup(a) {
                    Ok((Expr::Var(b), t))
                } else if let Some(m) = cx.prelude.selectors.get(a).cloned() {
                    selector_call(&m, &[], x, cx)
                } else if a == "_" {
                    err(x, "`_` binds nothing and can't be read: name the binding to read it")
                } else {
                    err(x, format!("`{a}` is not bound"))
                }
            }
        };
    }
    let l = list(x, "an expression")?;
    let head = x.head().ok_or_else(|| Error { message: "expression".into(), span: x.span() })?;
    if let Some(m) = cx.prelude.selectors.get(head).cloned() {
        return selector_call(&m, &l[1..], x, cx);
    }
    for sub in SUBFAMILIES {
        if let Some(r) = sub(head, x, l, cx)? {
            return Ok(r);
        }
    }
    err(x, format!("unknown expression `{head}`"))
}

pub(super) fn selector_call(m: &Macro, args_: &[Sx], at: &Sx, cx: &mut Cx) -> Result<(Expr, Ty), Error> {
    cx.enter(at)?;
    let body = expand(m, args_, at, &mut cx.fresh, cx.prelude)?;
    let [e] = &body[..] else { return err(at, "a selector expands to one expression") };
    let r = expr(e, cx);
    cx.depth -= 1;
    r
}

/// 701.38: the vote `x` names (bound by `(as v (vote …))`): its binding as an expression, its options in
/// words if it has them, and what a vote is for.
fn vote_named(x: Option<&Sx>, at: &Sx, cx: &mut Cx) -> Result<(Expr, Option<Vec<String>>, Ty), Error> {
    let x = x.ok_or_else(|| Error { message: "a vote, bound by (as v (vote …))".into(), span: at.span() })?;
    let (e, t) = expr(x, cx)?;
    let found = match &e {
        Expr::Var(b) if t == Ty::Votes => cx.votes.iter().find(|(v, ..)| v == b).cloned(),
        _ => None,
    };
    let (_, words, kind) =
        found.ok_or_else(|| Error { message: "a vote, bound by (as v (vote …))".into(), span: x.span() })?;
    Ok((e, words, kind))
}

/// A step's name (500.1).
pub(super) fn step_named(st: &Sx) -> Result<StepName, Error> {
    Ok(match atom(st, "step")? {
        "untap" => StepName::Untap,
        "upkeep" => StepName::Upkeep,
        "draw" => StepName::Draw,
        "precombat-main" => StepName::PrecombatMain,
        "beginning-of-combat" => StepName::BeginningOfCombat,
        "declare-attackers" => StepName::DeclareAttackers,
        "declare-blockers" => StepName::DeclareBlockers,
        "combat-damage" => StepName::CombatDamage,
        "end-of-combat" => StepName::EndOfCombat,
        "postcombat-main" => StepName::PostcombatMain,
        "end" => StepName::End,
        "cleanup" => StepName::Cleanup,
        s => return err(st, format!("unknown step {s}")),
    })
}
