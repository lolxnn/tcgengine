//! From-scratch oracles for every incremental structure (P11, §12). Compiled always, run after
//! every kernel step when the `checked` feature is on (and callable from tests).

use alloc::vec::Vec;
use tcg_ir::{CardType, EventKind};

use super::*;
use crate::db::CardDb;

impl State {
    pub(crate) fn oracle_check(&self, db: &CardDb) -> Result<(), &'static str> {
        // Characteristics cache.
        for (i, s) in self.slots.iter().enumerate() {
            let Some(o) = s.obj else { continue };
            let id = ObjectId { slot: i as u32, generation: s.generation };
            let fresh = if o.ability != NOT_ABILITY {
                Chars::default()
            } else {
                crate::chars::compute(id, &db.info(o.def).base, &self.effects)
            };
            if fresh != self.chars[i] {
                return Err("characteristics cache is stale");
            }
        }
        // Battlefield indices and position table.
        let mut idx =
            BfIndex { by_type: alloc::vec![Default::default(); self.players.len()], by_kw: Default::default() };
        for (pos, &id) in self.battlefield.iter().enumerate() {
            let Some(o) = self.get(id) else { return Err("dead object on the battlefield") };
            if o.zone != ZoneKind::Battlefield {
                return Err("battlefield object with wrong zone");
            }
            if self.bf_pos[id.slot as usize] != pos as u32 {
                return Err("battlefield position table is stale");
            }
            let c = self.chars[id.slot as usize];
            for t in CardType::ALL {
                if c.types.has(t) {
                    idx.by_type[o.controller.index()][t as usize].set(id.slot, true);
                }
            }
            for k in 0..kw::COUNT {
                if c.keywords & (1 << k) != 0 {
                    idx.by_kw[k].set(id.slot, true);
                }
            }
        }
        for (a, b) in idx.by_type.iter().zip(&self.index.by_type) {
            if !a.iter().zip(b.iter()).all(|(x, y)| x.same(y)) {
                return Err("battlefield type index is stale");
            }
        }
        if !idx.by_kw.iter().zip(&self.index.by_kw).all(|(x, y)| x.same(y)) {
            return Err("battlefield keyword index is stale");
        }
        // Zone membership agrees with each object's zone.
        let mut seen = 0usize;
        for (pi, p) in self.players.iter().enumerate() {
            for (zone, v) in
                [(ZoneKind::Library, &p.library), (ZoneKind::Hand, &p.hand), (ZoneKind::Graveyard, &p.graveyard)]
            {
                for &id in v {
                    match self.get(id) {
                        Some(o) if o.zone == zone && o.owner.index() == pi => seen += 1,
                        _ => return Err("player zone holds a foreign or dead object"),
                    }
                }
            }
        }
        for (zone, v) in [(ZoneKind::Stack, &self.stack), (ZoneKind::Exile, &self.exile)] {
            for &id in v {
                match self.get(id) {
                    Some(o) if o.zone == zone => seen += 1,
                    _ => return Err("shared zone holds a wrong or dead object"),
                }
            }
        }
        seen += self.battlefield.len();
        let live = self.slots.iter().filter(|s| s.obj.is_some()).count();
        if seen != live {
            return Err("an object is in no zone or in two zones");
        }
        // Listener and replacement indices: rebuilt from the abilities of battlefield objects.
        let mut want_l: Vec<(ObjectId, u16, u8)> = Vec::new();
        let mut want_r: Vec<(ObjectId, u16)> = Vec::new();
        for &id in &self.battlefield {
            let Some(o) = self.get(id) else { continue };
            let info = db.info(o.def);
            for (i, t) in info.triggers.iter().enumerate() {
                want_l.push((id, i as u16, if t.when == crate::db::When::Enters { 0 } else { 1 }));
            }
            for i in 0..info.shields.len() {
                want_r.push((id, i as u16));
            }
        }
        for k in EventKind::ALL {
            let mut have_l: Vec<(ObjectId, u16, u8)> =
                self.listeners(*k).iter().map(|l| (l.source, l.ability, l.when)).collect();
            let mut have_r: Vec<(ObjectId, u16)> =
                self.replacements(*k).iter().map(|l| (l.source, l.ability)).collect();
            have_l.sort_unstable();
            have_r.sort_unstable();
            let (mut wl, mut wr) = (Vec::new(), Vec::new());
            if *k == EventKind::ZoneChanged {
                wl = want_l.clone();
                wl.sort_unstable();
            }
            if *k == EventKind::DamageDealt {
                wr = want_r.clone();
                wr.sort_unstable();
            }
            if have_l != wl {
                return Err("trigger listener index is stale");
            }
            if have_r != wr {
                return Err("replacement index is stale");
            }
        }
        if !self.lookback.is_empty() {
            return Err("look-back listeners leaked between events");
        }
        // Affordability cache.
        for p in self.players() {
            if self.afford_is_fresh(p) && crate::abilities::profile(self, db, p, None) != self.afford[p.index()] {
                return Err("affordability cache is stale");
            }
        }
        // LKI reference counts.
        let mut counts: Vec<(ObjectId, u32)> = Vec::new();
        let mut count = |o: ObjectId| match counts.iter_mut().find(|x| x.0 == o) {
            Some(x) => x.1 += 1,
            None => counts.push((o, 1)),
        };
        for &s in &self.stack {
            if let Some(c) = self.cold(s) {
                for t in c.targets.iter().flatten() {
                    if let TargetRef::Object(o) = t {
                        count(*o);
                    }
                }
                if let Some(src) = c.source {
                    count(src);
                }
            }
        }
        for t in &self.triggers {
            count(t.source);
        }
        for (i, &r) in self.refs.iter().enumerate() {
            let s = &self.slots[i];
            let expect = if s.obj.is_some() {
                let id = ObjectId { slot: i as u32, generation: s.generation };
                counts.iter().find(|x| x.0 == id).map_or(0, |x| x.1)
            } else {
                0
            };
            if r != expect {
                return Err("reference count is stale");
            }
        }
        for l in &self.lki {
            let expect = counts.iter().find(|x| x.0 == l.id).map_or(0, |x| x.1);
            if l.refs != expect || l.refs == 0 {
                return Err("LKI reference count is stale");
            }
        }
        Ok(())
    }
}
