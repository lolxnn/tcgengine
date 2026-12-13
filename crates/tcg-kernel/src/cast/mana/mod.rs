//! The mana math (106, 605, 601.2g): which sources a player has, what each makes, and whether a
//! cost can be paid (three-valued: payable, unpayable, unknown), by Hall's condition.

use super::*;
use alloc::collections::BTreeMap;

mod afford;
mod sources;

pub(crate) use afford::one_of_ways;
