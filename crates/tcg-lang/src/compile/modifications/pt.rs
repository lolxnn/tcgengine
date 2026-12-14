//! Modifications (arch: language.ir.families): Power and toughness: layer 7 (613.4).

use super::*;

/// The list forms of this subfamily (see `modification`); `None`: not one of them.
pub(super) fn modification_pt(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<Mod>, Error> {
    mod_kit!(head, x, l => num, types, words);
    Ok(Some(match head {
        //: (set-base-pt P T)
        //: Objects: their base power and toughness become P and T, numbers that may refer to the object as
        //: `it`. Layer 7b (613.4b).
        "set-base-pt" => Mod::SetBasePt(num(1, cx)?, num(2, cx)?),
        //: (modify-pt P T)
        //: Objects: they get +P/+T; negative numbers for -P/-T. Layer 7c (613.4c).
        "modify-pt" => Mod::ModifyPt(num(1, cx)?, num(2, cx)?),
        //: (switch-pt)
        //: Objects: their power and toughness are switched. Layer 7d (613.4d).
        "switch-pt" => Mod::SwitchPt,
        //: (set-base-toughness T)
        //: Objects: their base toughness becomes T, the power unchanged: the toughness side of an exchange with
        //: another number (701.12g). Layer 7b (613.4b).
        "set-base-toughness" => Mod::SetBaseToughness(num(1, cx)?),
        //: (set-base-power P)
        //: Objects: their base power becomes P, the toughness unchanged ("this creature's base power becomes
        //: …", 208.4a). Layer 7b (613.4b).
        "set-base-power" => Mod::SetBasePower(num(1, cx)?),
        //: (cda-pt P T)
        //: Objects: a characteristic-defining ability setting their power and toughness to P and T ("*/*";
        //: 604.3): it functions in every zone. Layer 7a (613.4a).
        "cda-pt" => Mod::CdaPt(num(1, cx)?, num(2, cx)?),
        _ => return Ok(None),
    }))
}
