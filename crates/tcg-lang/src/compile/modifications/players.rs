//! Modifications (arch: language.ir.families): Rules on players.

use super::*;

/// The list forms of this subfamily (see `modification`); `None`: not one of them.
pub(super) fn modification_players(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<Mod>, Error> {
    mod_kit!(head, x, l => num, types, words);
    Ok(Some(match head {
        //: (spend-mana-as any-color|any-type [PRED])
        //: Players: they may spend mana as though it were mana of any color (of any type: {C} too) to pay
        //: for what matches PRED: a spell they cast, or an ability whose source it is (tell them apart
        //: with `spell`); left out, for any cost (609.4b). Objects: the effect's controller may, to cast
        //: that card from where it is, or to activate that permanent's abilities. It changes neither
        //: the cost nor what mana was spent.
        "spend-mana-as" => Mod::SpendManaAs {
            any_type: match l.get(1).map(|k| atom(k, "any-color or any-type")).transpose()? {
                Some("any-color") => false,
                Some("any-type") => true,
                _ => return err(x, "(spend-mana-as any-color|any-type [PRED])"),
            },
            what: match l {
                [_, _] => Pred::Any,
                [_, _, p] => pred(p, cx)?,
                _ => return err(x, "(spend-mana-as any-color|any-type [PRED])"),
            },
        },
        //: (flash-for PRED)
        //: Players: they may cast spells matching PRED as though those spells had flash (601.3b).
        "flash-for" => Mod::FlashFor(pred(
            l.get(1).ok_or_else(|| Error { message: "(flash-for PRED)".into(), span: x.span() })?,
            cx,
        )?),
        //: (cant-cast [PRED] [:more-than N])
        //: Players: they can't cast spells matching PRED (601.3, 101.2); any spell if PRED is omitted.
        //: `:more-than N`: "can't cast more than N [PRED] spells each turn": each of them can't once they have
        //: cast N spells matching PRED this turn, each judged as it was cast (608.2i); "each player who has
        //: cast a nonartifact spell this turn can't cast additional nonartifact spells" is
        //: `(cant-cast (not artifact) :more-than 1)`.
        "cant-cast" => {
            let usage = "(cant-cast [PRED] [:more-than N])";
            let (p, rest) = match l.get(1) {
                Some(a) if a.atom().is_some_and(|s| s.starts_with(':')) => (None, &l[1..]),
                p => (p, l.get(2..).unwrap_or(&[])),
            };
            let pred = pred_opt(p, cx)?;
            match rest {
                [] => Mod::CantCast(pred),
                [k, n] if k.atom() == Some(":more-than") => {
                    let more_than = n
                        .atom()
                        .and_then(|a| a.parse::<u32>().ok())
                        .ok_or_else(|| Error { message: ":more-than takes a number".into(), span: n.span() })?;
                    Mod::CantCastMore { pred, more_than }
                }
                _ => return err(x, usage),
            }
        }
        //: (cant-play-lands [PRED])
        //: Players: they can't play lands (305.1, 101.2), or only those matching PRED, judged where the card is:
        //: "can't play land cards from graveyards" is `(cant-play-lands (in-zone graveyard))`. A land put onto
        //: the battlefield by an effect isn't played (305.4).
        "cant-play-lands" => match l {
            [_] | [_, _] => Mod::CantPlayLands(pred_opt(l.get(1), cx)?),
            _ => return err(x, "(cant-play-lands [PRED])"),
        },
        //: (skip-step untap|upkeep|draw)
        //: Players: they skip that step of their turns (614.10): the turn goes on as though it didn't exist
        //: (500.11). "Skip your draw step" is a static of it on `you`; "skip your draw step this turn", an
        //: `(effect :end-of-turn …)`. Judged as the step would begin. "Your next untap step" isn't this.
        "skip-step" => {
            let [_, s] = l else { return err(x, "(skip-step untap|upkeep|draw)") };
            match super::expressions::step_named(s)? {
                n @ (StepName::Untap | StepName::Upkeep | StepName::Draw) => Mod::SkipStep(n),
                _ => return err(s, "only untap, upkeep or draw can be skipped with `skip-step`"),
            }
        }
        //: (extra-vote N [:optional])
        //: Players: while voting they get N additional votes, cast at the same time as their vote (701.38d);
        //: `:optional`: they may cast them ("you may vote an additional time"). N a literal number.
        "extra-vote" => {
            let (n, optional) = match l {
                [_, n] => (n, false),
                [_, n, o] if o.atom() == Some(":optional") => (n, true),
                _ => return err(x, "(extra-vote N [:optional])"),
            };
            let n = n.atom().and_then(|a| a.parse().ok()).ok_or_else(|| Error {
                message: "(extra-vote N [:optional]): N a literal number".into(),
                span: n.span(),
            })?;
            Mod::ExtraVote { n, optional }
        }
        //: (no-max-hand-size)
        //: Players: they have no maximum hand size, so they discard nothing in their cleanup step (402.2).
        "no-max-hand-size" => Mod::NoMaxHandSize,
        //: (keep-mana [COLOR])
        //: Players: they don't lose unspent mana, or unspent mana of that color, as steps and phases end (an
        //: exception to 106.4, 500.5). One effect's own mana only: `add-mana`'s `:until`.
        "keep-mana" => match l.get(1..).unwrap_or(&[]) {
            [] => Mod::KeepMana(None),
            [c] => match colors(core::slice::from_ref(c))?[..] {
                [k] if k != COLORLESS => Mod::KeepMana(Some(k)),
                _ => return err(c, "a color: white blue black red green"),
            },
            _ => return err(x, "(keep-mana [COLOR])"),
        },
        //: (max-hand-size N [:change])
        //: Players: their maximum hand size is N, which they discard down to in their cleanup step (402.2,
        //: 514.1); `:change`: it changes by N instead ("is reduced by seven" is `-7`). Several apply in
        //: timestamp order (613.11), starting from seven; `no-max-hand-size` overrides them all.
        "max-hand-size" => {
            let (n, change) = match l {
                [_, n] => (n, false),
                [_, n, c] if c.atom() == Some(":change") => (n, true),
                _ => return err(x, "(max-hand-size N [:change])"),
            };
            let (e, t) = expr(n, cx)?;
            expect(n, t, &[Ty::Int], "a number")?;
            Mod::MaxHandSize(e, change)
        }
        //: (ascends)
        //: Players: any time they control ten or more permanents, they get the city's blessing (702.131b).
        "ascends" => Mod::Ascends,
        //: (look-at-top)
        //: Players: they may look at the top card of their library any time (401.5).
        "look-at-top" => Mod::LookAtTop,
        //: (reveal-top)
        //: Players: they play with the top card of their library revealed (401.5).
        "reveal-top" => Mod::RevealTop,
        //: (lands-from-top)
        //: Players: they may play lands from the top of their library (305.1, 401.5).
        "lands-from-top" => Mod::LandsFromTop,
        //: (cant-search)
        //: Players: they can't search libraries (701.23); `(can-search)` leaves them out.
        "cant-search" => Mod::CantSearch,
        //: (cant-sacrifice-for-costs PRED)
        //: Players: they can't sacrifice permanents matching PRED to pay the cost of casting a spell or
        //: activating an ability, a mana ability's included (118.3). Sacrificing them for an effect is still
        //: allowed, a cost paid as a spell or ability resolves too ("unless", "you may", 118.12), and so is a
        //: special action's cost (116.1).
        "cant-sacrifice-for-costs" => Mod::CantSacrificeForCosts(pred(
            l.get(1).ok_or_else(|| Error { message: "(cant-sacrifice-for-costs PRED)".into(), span: x.span() })?,
            cx,
        )?),
        //: (extra-land-drops N)
        //: Players: they may play N additional lands on each of their turns, N a literal number (305.2);
        //: several of these add up.
        "extra-land-drops" => Mod::ExtraLandDrops(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(extra-land-drops N)".into(), span: x.span() })?,
        ),
        //: (repeat-action ACTION N)
        //: Players: if they would take the keyword action, they take it N times instead, N a literal number
        //: (614.1a); several of these multiply. Read by the actions whose definition says so (proliferate).
        "repeat-action" => {
            const ACTIONS: [&str; 1] = ["proliferate"];
            let a = l.get(1).and_then(Sx::atom).filter(|a| ACTIONS.contains(a));
            let n = l.get(2).and_then(Sx::atom).and_then(|n| n.parse().ok());
            match (a, n) {
                (Some(a), Some(n)) => Mod::RepeatAction(a.to_string(), n),
                _ => return err(x, "(repeat-action proliferate N)"),
            }
        }
        //: (play-from-top [PRED])
        //: Players: they may cast spells matching PRED (default: any) from the top of their library (601.3),
        //: and that top card is revealed to every player. Lands aren't played with it.
        "play-from-top" => Mod::PlayFromTop(pred_opt(l.get(1), cx)?),
        //: (cast-from-top [PRED] [:additional (cost …)] [:once-each-turn])
        //: Players: they may cast spells matching PRED (default: any) from the top of their library (601.3),
        //: which this doesn't reveal. `:additional`: by paying that cost as well ("by removing a counter from a
        //: creature you control in addition to paying their other costs"; 118.8, 601.2f). `:once-each-turn`: one
        //: spell each turn ("once each turn, you may cast …"; "once during each of your turns" adds the static's
        //: `:if (your-turn)`): the spell cast with it uses it up until the next turn, for its source (601.3).
        "cast-from-top" => {
            let (pos, named) = args(&l[1..], &["once-each-turn"]);
            let additional = match named.get("additional").copied().flatten() {
                Some(c) => Some(cost(c, cx)?),
                None => None,
            };
            let each_turn = named.contains_key("once-each-turn");
            Mod::CastFromTop(pred_opt(pos.first().copied(), cx)?, additional, each_turn)
        }
        //: (alternative-cost PRED (cost …) [:as NAME] [:once-each-turn] [:during STEP])
        //: Players: casting a spell matching PRED, they may pay this cost rather than its mana cost (118.9).
        //: `:as` names it: `(cast-via NAME)` then holds for the spell and for the permanent it becomes. In the
        //: cost, `it` is the card cast: `(cost (mana (mana-cost-of it)))` is "equal to its mana cost".
        //: `:once-each-turn`: for one spell each turn, for its source ("once each turn, you may pay {0} rather
        //: than …"; 118.9, 601.3). `:during STEP` (with `:as`): only during that step of the player's own
        //: turn, and then any time they could cast an instant, whatever the card's timing (702.190a). What the
        //: cost's parts were paid with is `(paid-with SPELL)`.
        "alternative-cost" => {
            let p = l
                .get(1)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            let c = l
                .get(2)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            // In the cost, `it` is the spell cast ("the blitz cost is equal to its mana cost").
            let saved = cx.it.replace(Ty::Object);
            let was = core::mem::replace(&mut cx.alt_cost, true);
            let the_cost = cost(c, cx);
            cx.alt_cost = was;
            cx.it = saved;
            let the_cost = the_cost?;
            // (alternative-cost PRED (cost …) :as NAME): a named alternative cost (118.9).
            let (rest, named) = args(&l[3..], &["once-each-turn"]);
            if !rest.is_empty() {
                return err(x, "(alternative-cost PRED (cost …) [:as NAME] [:once-each-turn] [:during STEP])");
            }
            let each_turn = named.contains_key("once-each-turn");
            let during = match named.get("during") {
                Some(Some(st)) => Some(super::expressions::step_named(st)?),
                Some(None) => return err(x, ":during STEP"),
                None => None,
            };
            match named.get("as").copied().flatten() {
                Some(name) => Mod::AltCostNamed {
                    spells: pred(p, cx)?,
                    cost: the_cost,
                    label: atom(name, "a cost name")?.to_string(),
                    each_turn,
                    during,
                },
                None if named.contains_key("as") => return err(x, ":as NAME"),
                None if during.is_some() => return err(x, ":during STEP needs :as NAME"),
                None => Mod::AltCost { spells: pred(p, cx)?, cost: the_cost, each_turn },
            }
        }
        //: (life-cant-change)
        //: Players: their life total can't change: they neither gain life (119.7) nor lose it, nor pay life
        //: (119.8).
        "life-cant-change" => Mod::LifeCantChange,
        //: (cant-pay-life-for-costs)
        //: Players: they can't pay life to cast a spell or activate an ability, a mana ability's included
        //: (118.3); a Phyrexian mana symbol is then paid with mana. Paying life as a spell or ability resolves
        //: ("unless", "you may", 118.12) or for a special action (116.1) is still allowed (unlike
        //: `life-cant-change`, which forbids every payment, 119.8).
        "cant-pay-life-for-costs" => Mod::CantPayLifeForCosts,
        //: (cant-gain-life)
        //: Players: they can't gain life (119.7).
        "cant-gain-life" => Mod::CantGainLife,
        //: (damage-cant-be-prevented [:combat] [:source PRED])
        //: Players: while it applies to any player, no damage at all can be prevented, whoever would be dealt
        //: it (615.12); write it on `(players)`. `:combat`: only combat damage ("combat damage can't be
        //: prevented"); `:source`: only damage a source matching PRED would deal, read as it last existed.
        "damage-cant-be-prevented" => {
            let mut combat = false;
            let mut source = None;
            let mut i = 1;
            while i < l.len() {
                match l[i].atom() {
                    Some(":combat") => combat = true,
                    Some(":source") => {
                        let p = l.get(i + 1).ok_or_else(|| Error { message: ":source PRED".into(), span: x.span() })?;
                        source = Some(pred(p, cx)?);
                        i += 1;
                    }
                    _ => return err(&l[i], "(damage-cant-be-prevented [:combat] [:source PRED])"),
                }
                i += 1;
            }
            Mod::DamageCantBePrevented { combat, source }
        }
        //: (protection-from-everything)
        //: Players: they can't be the target of spells or abilities, and all damage that would be dealt to them
        //: is prevented (702.16j).
        "protection-from-everything" => Mod::ProtectionFromEverything,
        _ => return Ok(None),
    }))
}
