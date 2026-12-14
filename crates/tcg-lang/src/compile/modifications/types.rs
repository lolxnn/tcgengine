//! Modifications (arch: language.ir.families): Types and colors: layers 4 and 5 (613.1d-e).

use super::*;

/// The list forms of this subfamily (see `modification`); `None`: not one of them.
pub(super) fn modification_types(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<Mod>, Error> {
    mod_kit!(head, x, l => num, types, words);
    Ok(Some(match head {
        //: (set-types TYPE…)
        //: Objects: their card types become these, replacing the others; instant and sorcery are kept (205.1a).
        //: Layer 4 (613.1d).
        "set-types" => Mod::SetTypes(types(&l[1..])?),
        //: (remove-types TYPE…)
        //: Objects: they lose these card types ("isn't a creature"), keeping their others; the subtypes of a
        //: type lost go with it unless a remaining type shares them (205.1a). Layer 4 (613.1d).
        "remove-types" => Mod::RemoveTypes(types(&l[1..])?),
        //: (add-types TYPE…)
        //: Objects: they are these card types in addition to their other types (205.1b). Layer 4 (613.1d).
        "add-types" => Mod::AddTypes(types(&l[1..])?),
        //: (all-creature-types)
        //: Objects: they are every creature type (205.3m), in addition to their other subtypes. Layer 4
        //: (613.1d).
        "all-creature-types" => Mod::AllCreatureTypes,
        //: (no-creature-types)
        //: Objects: they lose all creature types (205.3m); their other subtypes stay. Layer 4 (613.1d).
        "no-creature-types" => Mod::NoCreatureTypes,
        //: (remove-supertypes SUPERTYPE…)
        //: Objects: they lose these supertypes ("except it isn't legendary"). Layer 4 (613.1d).
        "remove-supertypes" => Mod::RemoveSupertypes(
            l[1..]
                .iter()
                .map(|t| {
                    Supertype::parse(atom(t, "supertype")?)
                        .ok_or_else(|| Error { message: "unknown supertype".into(), span: t.span() })
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        //: (add-supertypes SUPERTYPE…)
        //: Objects: they have these supertypes in addition to their others (205.4b). Layer 4 (613.1d).
        "add-supertypes" => Mod::AddSupertypes(
            l[1..]
                .iter()
                .map(|t| {
                    Supertype::parse(atom(t, "supertype")?)
                        .ok_or_else(|| Error { message: "unknown supertype".into(), span: t.span() })
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
        //: (set-subtypes SUBTYPE…)
        //: Objects: these subtypes replace the ones they have of the same set (creature types, land types, …;
        //: 205.1a). A land given a basic land type also loses the abilities it had (305.7). Layer 4 (613.1d).
        "set-subtypes" => Mod::SetSubtypes(words(&l[1..])?),
        //: (add-subtypes SUBTYPE…)
        //: Objects: they have these subtypes in addition to their other subtypes (205.1b). Layer 4 (613.1d).
        "add-subtypes" => Mod::AddSubtypes(words(&l[1..])?),
        //: (set-colors COLOR…)
        //: Objects: their colors become these, replacing the others (105.3); `colorless` alone makes them
        //: colorless (105.2c). Layer 5 (613.1e).
        "set-colors" => Mod::SetColors(colors(&l[1..])?),
        //: (add-colors COLOR…)
        //: Objects: they are these colors in addition to their other colors (105.3). Layer 5 (613.1e).
        "add-colors" => Mod::AddColors(colors(&l[1..])?),
        //: (add-subtype-value TYPE)
        //: Objects: they are the creature type TYPE in addition to their other types, TYPE being a value such
        //: as `(chosen)` ("the chosen type") and not a written name. Layer 4 (613.1d).
        "add-subtype-value" => Mod::AddSubtypeValue(num(1, cx)?),
        _ => return Ok(None),
    }))
}
