//! The canonical encoding of the state (P3, P4): what the state hash and snapshots are computed
//! from; every field that matters is in it, in a fixed order.

use super::*;

impl State {
    /// Canonical encoding of the rules state. `knowledge` includes who knows which hidden card.
    pub fn encode<S: Sink>(&self, s: &mut S, knowledge: bool) {
        let c = &self.core;
        s.len(c.objects.len() as usize);
        for (id, o) in c.objects.iter() {
            id.canon(s);
            o.card.canon(s);
            s.u32(o.instance);
            o.owner.canon(s);
            o.controller.canon(s);
            s.u8(o.zone as u8);
            s.bool(o.tapped);
            s.u32(o.damage);
            s.u64(o.timestamp);
            s.u32(o.control_turn);
            o.attached.canon(s);
            s.len(o.counters.len());
            for (k, n) in &o.counters {
                k.canon(s);
                s.u32(*n);
            }
            s.bool(o.token);
            s.bool(o.emblem);
            s.bool(o.deathtouched);
            s.bool(o.face_down);
            // 708.2: written only when it isn't the plain 2/2 (earlier encodings unchanged).
            if o.face_down && o.down_as != crate::state::FaceDown::Plain {
                s.u8(0x46);
                s.u8(o.down_as.code());
                if let crate::state::FaceDown::Put(c) = o.down_as {
                    s.u32(c.map_or(u32::MAX, |c| c.0));
                }
            }
            if let Some(p) = o.attached_player {
                s.u8(0x50);
                p.canon(s);
            }
            // 719.3b, 702.103b: written only when set.
            if o.prototyped || o.bestowed {
                s.u8(0x61);
                s.bool(o.prototyped);
                s.bool(o.bestowed);
            }
            if let Some((p, t)) = o.base_pt {
                s.u8(0x58);
                s.i64(i64::from(p));
                s.i64(i64::from(t));
            }
            // 707.8a: a token created with its back face up has no such time.
            if o.transformed_at != 0 || (o.transformed && o.token) {
                s.u8(0x54);
                s.bool(o.transformed);
                s.u64(o.transformed_at);
            }
            if knowledge {
                o.known_to.canon(s);
            }
        }
        s.len(c.players.len());
        for p in &c.players {
            s.i64(p.life);
            for zone in [&p.library, &p.hand, &p.graveyard] {
                s.len(zone.len());
                for id in zone {
                    id.canon(s);
                }
            }
            s.u8(p.lost.map_or(0, |r| r as u8 + 1));
            s.bool(p.left);
            s.bool(p.drew_from_empty);
            s.u32(p.lands_played);
            s.u32(p.turn_began);
            s.u32(p.mulligans);
            s.len(p.mana.len());
            for u in &p.mana {
                s.u32(u32::from(u.color));
                alloc::format!("{:?}", u.source).canon(s);
                alloc::format!("{:?}", u.only).canon(s);
                if let Some(until) = u.until {
                    s.u8(0x54 + until as u8);
                }
            }
            s.len(p.counters.len());
            for (k, n) in &p.counters {
                k.canon(s);
                s.u32(*n);
            }
        }
        for zone in [&c.battlefield, &c.exile, &c.stack, &c.command] {
            s.len(zone.len());
            for id in zone {
                id.canon(s);
            }
        }
        // Tokens waiting to enter (only during that move's replacement step).
        if !c.staging.is_empty() {
            s.u8(0x53);
            s.len(c.staging.len());
            for id in &c.staging {
                id.canon(s);
            }
        }
        c.phased.canon(s);
        if !c.phased_with.is_empty() {
            s.u8(0x5e);
            s.len(c.phased_with.len());
            for (x, host) in &c.phased_with {
                x.canon(s);
                host.canon(s);
            }
        }
        s.bool(c.ending);
        alloc::format!("{:?}", c.delayed).canon(s);
        s.u32(c.next_delayed);
        c.skip_combat.canon(s);
        // (Was: whether this turn's combat is skipped; kept so that earlier encodings are unchanged.)
        s.bool(false);
        s.len(c.player_control.len());
        for (p, ctl, t) in &c.player_control {
            p.canon(s);
            ctl.canon(s);
            t.canon(s);
        }
        s.len(c.links.len());
        for (a, b, auto) in &c.links {
            a.canon(s);
            b.canon(s);
            s.bool(*auto);
        }
        s.len(c.stack_data.len());
        for (id, d) in &c.stack_data {
            id.canon(s);
            match d.ability {
                None => s.u8(0),
                Some((src, i)) => {
                    s.u8(1);
                    src.canon(s);
                    s.u16(i);
                }
            }
            s.bool(d.watch_failed);
            s.u32(d.x);
            alloc::format!("{:?}", d.program).canon(s);
            s.bool(d.flashback);
            // 701.27g: a delayed trigger's creation, written only when set (earlier encodings unchanged).
            if d.created != 0 {
                s.u8(0x63);
                s.u64(d.created);
            }
            // 716.3b: written only when set (earlier encodings unchanged).
            if d.adventure {
                s.u8(0x41);
            }
            if let Some(v) = &d.via {
                s.u8(0x56);
                v.canon(s);
            }
            // 601.3: written only when set (earlier encodings unchanged).
            if let Some(v) = &d.under {
                s.u8(0x55);
                v.canon(s);
            }
            if d.spent != [0; 6] {
                s.u8(0x4d);
                for n in d.spent {
                    s.u8(n);
                }
            }
            // 106.3: written only when there are some.
            if !d.optional.is_empty() {
                s.u8(0x5c);
                d.optional.canon(s);
            }
            if !d.spent_from.is_empty() {
                s.u8(0x5a);
                spent_from_canon(&d.spent_from, s);
            }
            // 118.9: written only when there are some (earlier encodings unchanged).
            if !d.paid_with.is_empty() {
                s.u8(0x72);
                d.paid_with.canon(s);
            }
            // 709.3b: written only when set (earlier encodings unchanged).
            if d.half != 0 {
                s.u8(0x53);
                s.u8(d.half);
            }
            // 903.8: written only when set (earlier encodings unchanged).
            if d.tax != 0 {
                s.u8(0x54);
                s.u32(d.tax);
            }
            s.len(d.targets.len());
            for t in &d.targets {
                match t {
                    None => s.u8(0),
                    Some(TargetChoice::Object(o)) => {
                        s.u8(1);
                        o.canon(s);
                    }
                    Some(TargetChoice::Player(p)) => {
                        s.u8(2);
                        p.canon(s);
                    }
                }
            }
            d.env.canon(s);
        }
        s.len(c.lki.len());
        for (id, l) in &c.lki {
            id.canon(s);
            l.card.canon(s);
            l.owner.canon(s);
            l.controller.canon(s);
            l.power.canon(s);
            l.toughness.canon(s);
            s.u32(l.mana_value);
            s.len(l.attachments.len());
            for a in &l.attachments {
                a.canon(s);
            }
            l.attached_to.canon(s);
            if let Some(p) = l.attached_player {
                s.u8(0x50);
                p.canon(s);
            }
            alloc::format!("{:?}", l.chars).canon(s);
            // Encoded only when there are some, so earlier states keep their hashes.
            if !l.counters.is_empty() {
                s.len(l.counters.len());
                for (k, n) in &l.counters {
                    k.canon(s);
                    s.u32(*n);
                }
            }
            if !l.designations.is_empty() {
                s.u8(0x60);
                s.len(l.designations.len());
                for (n, v) in &l.designations {
                    n.canon(s);
                    s.u64(*v as u64);
                }
            }
            if let Some(v) = &l.memory {
                s.u8(0x61);
                v.canon(s);
            }
            // 113.7a: a spell's last stack state (only for spells).
            if let Some(sp) = &l.spell {
                s.u8(0x53);
                alloc::format!("{sp:?}").canon(s);
            }
            // Written only for a permanent that was a copy, transformed, sized or face down.
            if let Some(c) = &l.copy {
                s.u8(0x59);
                alloc::format!("{c:?}").canon(s);
            }
        }
        s.len(c.effects.len());
        for e in &c.effects {
            s.u32(e.id);
            s.u64(e.timestamp);
            e.ctx.this.canon(s);
            e.ctx.you.canon(s);
            alloc::format!("{:?}{:?}", e.duration, e.rules).canon(s);
            s.len(e.players.len());
            for ps in &e.players {
                ps.canon(s);
            }
            s.len(e.sets.len());
            for set in &e.sets {
                set.canon(s);
            }
            e.env.canon(s);
            s.bool(e.started);
            s.u32(e.used);
            s.u32(e.x);
            // Written only for a copy effect (earlier encodings unchanged).
            if let Some(c) = &e.copied {
                s.u8(0x43);
                alloc::format!("{c:?}").canon(s);
            }
            if let Some(f) = e.follows {
                s.u8(0x46);
                f.canon(s);
            }
            alloc::format!("{:?}", e.grant_args).canon(s);
        }
        s.u32(c.next_effect);
        s.u32(c.left_game);
        // 716.3d: written only when there are some (earlier encodings unchanged).
        if !c.adventures.is_empty() {
            s.u8(0x41);
            s.len(c.adventures.len());
            for (o, p) in &c.adventures {
                o.canon(s);
                p.canon(s);
            }
        }
        // 903: written only in a Commander game (earlier encodings unchanged).
        if !c.commanders.is_empty() {
            s.u8(0x43);
            s.len(c.commanders.len());
            for (i, p) in &c.commanders {
                s.u32(*i);
                p.canon(s);
            }
            s.len(c.commander_casts.len());
            for (i, n) in &c.commander_casts {
                s.u32(*i);
                s.u32(*n);
            }
            s.len(c.commander_damage.len());
            for (i, p, n) in &c.commander_damage {
                s.u32(*i);
                p.canon(s);
                s.u32(*n);
            }
            c.commander_stays.canon(s);
        }
        // 500.8: written only once an effect added a phase (earlier encodings unchanged).
        if c.phases_added > 0 {
            s.u8(0x59);
            s.u32(c.phases_added);
            s.u32(c.added_phase);
            s.len(c.added_phases.len());
            for group in &c.added_phases {
                s.len(group.len());
                for (p, id) in group {
                    s.bool(*p == tcg_ir::PhaseName::Combat);
                    s.u32(*id);
                }
            }
        }
        // 500.7: written only when there are extra turns (earlier encodings unchanged).
        if !c.extra_turns.is_empty() || c.regular.is_some_and(|r| r != c.active) {
            s.u8(0x58);
            s.len(c.extra_turns.len());
            for p in &c.extra_turns {
                p.canon(s);
            }
            c.regular.canon(s);
        }
        // 702.131c: written only once a player has it.
        if !c.blessed.is_empty() {
            s.u8(0x71);
            s.len(c.blessed.len());
            for p in &c.blessed {
                p.canon(s);
            }
        }
        // 726: written only once there is a monarch (earlier encodings unchanged).
        if let Some(m) = c.monarch {
            s.u8(0x4d);
            m.canon(s);
        }
        // 732.1: written only once it is day or night (earlier encodings unchanged).
        if let Some(d) = c.day_night {
            s.u8(0x44);
            s.bool(d == super::DayNight::Night);
        }
        // 702.99b: written only once a card was encoded (earlier encodings unchanged).
        if !c.encoded.is_empty() {
            s.u8(0x9c);
            s.len(c.encoded.len());
            for (card, on) in &c.encoded {
                card.canon(s);
                on.canon(s);
            }
        }
        s.len(c.triggers.len());
        for t in &c.triggers {
            t.source.canon(s);
            t.card.canon(s);
            s.u32(u32::from(t.ability));
            t.controller.canon(s);
            t.env.canon(s);
            alloc::format!("{:?}", t.program).canon(s);
            alloc::format!("{:?}", t.origin).canon(s);
            // 603.7b: written only while an event is to be chosen (other states hash as before).
            if !t.among.is_empty() {
                s.u8(0x62);
                s.len(t.among.len());
                for e in &t.among {
                    e.canon(s);
                }
            }
            // 701.27g: a delayed trigger's creation, written only when set.
            if t.created != 0 {
                s.u8(0x64);
                s.u64(t.created);
            }
        }
        c.drawn_this_turn.canon(s);
        s.len(c.memory.len());
        for (o, v) in &c.memory {
            o.canon(s);
            v.canon(s);
        }
        // 700.2: written only once a mode was remembered (earlier encodings unchanged).
        if !c.modes_chosen.is_empty() {
            s.u8(0x6d);
            s.len(c.modes_chosen.len());
            for (o, a, t, m) in &c.modes_chosen {
                o.canon(s);
                s.u32(u32::from(*a));
                s.u32(*t);
                s.u32(*m);
            }
        }
        // 601.3: likewise once a once-each-turn permission was used.
        if !c.permissions_used.is_empty() {
            s.u8(0x70);
            s.len(c.permissions_used.len());
            for (o, k, t) in &c.permissions_used {
                o.canon(s);
                s.u64(*k);
                s.u32(*t);
            }
        }
        c.damaged_players.canon(s);
        s.len(c.damage_history.len());
        for (a, b) in &c.damage_history {
            a.canon(s);
            b.canon(s);
        }
        c.loyalty_used.canon(s);
        c.prepared.canon(s);
        s.len(c.prepare_copies.len());
        for (a, b) in &c.prepare_copies {
            a.canon(s);
            b.canon(s);
        }
        s.len(c.activated.len());
        for (o, a) in &c.activated {
            o.canon(s);
            s.u32(u32::from(*a));
        }
        // 601.2h: written only when there are some (earlier encodings unchanged).
        if !c.spent_from_perm.is_empty() {
            s.u8(0x5b);
            s.len(c.spent_from_perm.len());
            for (o, from) in &c.spent_from_perm {
                o.canon(s);
                spent_from_canon(from, s);
            }
        }
        if !c.spent_perm.is_empty() {
            s.u8(0x4d);
            s.len(c.spent_perm.len());
            for (o, sp) in &c.spent_perm {
                o.canon(s);
                for n in sp {
                    s.u8(*n);
                }
            }
        }
        // 702.171b: written only when there are some.
        if !c.saddled.is_empty() {
            s.u8(0x58);
            c.saddled.canon(s);
        }
        // 702.170a: written only when there are some.
        if !c.plotted.is_empty() {
            s.u8(0x5d);
            s.len(c.plotted.len());
            for (o, t) in &c.plotted {
                o.canon(s);
                s.u32(*t);
            }
        }
        // 702.185b: written only when there are some.
        if !c.warped.is_empty() {
            s.u8(0x70);
            s.len(c.warped.len());
            for (o, t) in &c.warped {
                o.canon(s);
                s.u32(*t);
            }
        }
        // 701.37b: written only when there are some.
        if !c.designations.is_empty() {
            s.u8(0x5f);
            s.len(c.designations.len());
            for (o, n, v) in &c.designations {
                o.canon(s);
                s.len(n.len());
                for b in n.bytes() {
                    s.u8(b);
                }
                s.u64(*v as u64);
            }
        }
        // 702.143a: written only when there are some.
        if !c.foretold.is_empty() {
            s.u8(0x5e);
            s.len(c.foretold.len());
            for (o, t) in &c.foretold {
                o.canon(s);
                s.u32(*t);
            }
        }
        // 702.171c: written only when there are some.
        if !c.saddlers.is_empty() {
            s.u8(0x59);
            s.len(c.saddlers.len());
            for (m, x) in &c.saddlers {
                m.canon(s);
                x.canon(s);
            }
        }
        // 118.9: written only when there are some (earlier encodings unchanged).
        if !c.cast_via.is_empty() {
            s.u8(0x56);
            s.len(c.cast_via.len());
            for (o, l) in &c.cast_via {
                o.canon(s);
                l.canon(s);
            }
        }
        if !c.paid_with.is_empty() {
            s.u8(0x72);
            s.len(c.paid_with.len());
            for (o, p) in &c.paid_with {
                o.canon(s);
                p.canon(s);
            }
        }
        // 702.167c: written only when something was crafted (earlier encodings unchanged).
        if !c.crafted_with.is_empty() {
            s.u8(0x73);
            s.len(c.crafted_with.len());
            for (o, m) in &c.crafted_with {
                o.canon(s);
                m.canon(s);
            }
        }
        if !c.crafting.is_empty() {
            s.u8(0x74);
            s.len(c.crafting.len());
            for (o, m) in &c.crafting {
                o.canon(s);
                m.canon(s);
            }
        }
        // 709.5c: written only when some Room has an unlocked half (earlier encodings unchanged).
        if !c.unlocked.is_empty() {
            s.u8(0x55);
            s.len(c.unlocked.len());
            for (o, b) in &c.unlocked {
                o.canon(s);
                s.u8(*b);
            }
        }
        // 702.95: written only when there are pairs (earlier encodings unchanged).
        if !c.pairs.is_empty() {
            s.u8(0x50);
            s.len(c.pairs.len());
            for (a, b, p) in &c.pairs {
                a.canon(s);
                b.canon(s);
                s.u8(p.0);
            }
        }
        s.len(c.successors.len());
        for (a, b) in &c.successors {
            a.canon(s);
            b.canon(s);
        }
        s.len(c.triggered_this_turn.len());
        for (o, a) in &c.triggered_this_turn {
            o.canon(s);
            s.u32(*a);
        }
        s.len(c.ignoring.len());
        for (p, o, a) in &c.ignoring {
            p.canon(s);
            o.canon(s);
            s.u32(*a);
        }
        s.u32(c.turn_number);
        c.active.canon(s);
        s.u8(c.step.map_or(0, |st| st as u8 + 1));
        c.starting.canon(s);
        match &c.combat {
            None => s.u8(0),
            Some(cb) => {
                s.u8(1);
                s.len(cb.attackers.len());
                for (a, d) in &cb.attackers {
                    a.canon(s);
                    d.canon(s);
                }
                s.len(cb.blocks.len());
                for (b, a) in &cb.blocks {
                    b.canon(s);
                    a.canon(s);
                }
                cb.blocked.canon(s);
                cb.first_strike.canon(s);
                s.bool(cb.second_step);
                s.len(cb.at_planeswalker.len());
                if !cb.lost_targets.is_empty() {
                    cb.lost_targets.canon(s);
                }
                for (a, p) in &cb.at_planeswalker {
                    a.canon(s);
                    p.canon(s);
                }
                s.len(cb.removed.len());
                for (a, p) in &cb.removed {
                    a.canon(s);
                    p.canon(s);
                }
            }
        }
        s.u32(c.batches_this_turn);
        // Written only when there are some (earlier encodings unchanged otherwise).
        if !c.entered_as.is_empty() {
            s.u8(0x45);
            s.len(c.entered_as.len());
            for (o, ch) in &c.entered_as {
                o.canon(s);
                alloc::format!("{ch:?}").canon(s);
            }
        }
        if !c.history.is_empty() {
            s.u8(0x46);
            s.len(c.history.len());
            for (e, w) in &c.history {
                s.u64(*e);
                alloc::format!("{w:?}").canon(s);
            }
        }
        c.rng.canon(s);
        s.u64(c.next_timestamp);
        s.u64(c.next_event);
        s.u64(c.next_batch);
        s.u32(c.next_instance);
        s.u8(match c.outcome {
            None => 0,
            Some(Outcome::Win(_)) => 1,
            Some(Outcome::Draw) => 2,
            Some(Outcome::LimitDraw { .. }) => 3,
        });
    }
}

/// 106.3: units of mana spent with their sources.
fn spent_from_canon(from: &[(u8, super::ManaSource)], s: &mut impl Sink) {
    s.len(from.len());
    for (c, src) in from {
        s.u8(*c);
        src.object.canon(s);
        s.u8(u8::from(src.permanent));
        alloc::format!("{:?}{:?}{:?}", src.types, src.supertypes, src.subtypes).canon(s);
    }
}
