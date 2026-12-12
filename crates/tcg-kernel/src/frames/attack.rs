//! Combat (506–511): declaring attackers and blockers with their restrictions and requirements,
//! and combat damage (510).

use super::*;
use crate::setup::AttackOption;

impl Game {
    /// 508.1a: untapped creatures the active player has controlled since the turn began.
    pub(crate) fn attack_candidates(&self, declared: &[(ObjectId, PlayerId)]) -> Vec<ObjectId> {
        let active = self.state.active();
        let defenders = self.defending_players();
        self.creatures()
            .into_iter()
            .filter(|(id, c)| {
                let o = self.state.object(*id).expect("battlefield object");
                c.controller == active
                    && !o.tapped
                    && (!self.state.summoning_sick(*id, active) || c.has("haste"))
                    && !declared.iter().any(|d| d.0 == *id)
                    && !self.cant_attack(*id)
                    && defenders.iter().any(|&d| self.may_attack(*id, d))
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// 508.1a: a "can't attack" rule applies; defender's only unless an effect lets the creature
    /// attack as though it didn't have defender (702.3b).
    pub(super) fn cant_attack(&self, id: ObjectId) -> bool {
        let mods = self.legal_mods(Subject::Object(id));
        let has = |k: &Mod| mods.iter().any(|(m, _)| m == k);
        has(&Mod::CantAttack) || (has(&Mod::CantAttackDefender) && !has(&Mod::AttacksDespiteDefender))
    }

    /// 508.1c: whether the creature's "can't attack unless …" restrictions allow attacking this
    /// defending player (or a planeswalker they control).
    pub(crate) fn may_attack(&self, attacker: ObjectId, defender: PlayerId) -> bool {
        self.legal_mods_env(Subject::Object(attacker)).iter().all(|(m, ctx, env)| match m {
            Mod::CantAttackUnless { bind, cond } => {
                let mut e = env.clone();
                if e.len() <= bind.0 as usize {
                    e.resize(bind.0 as usize + 1, crate::value::Value::None);
                }
                e[bind.0 as usize] = crate::value::Value::Player(defender);
                self.eval(*ctx, &e, cond).truthy()
            }
            _ => true,
        })
    }

    /// 508.1h: the total cost to attack: each attacker's taxes for the player it attacks, each
    /// locked in as read by its own effect (`it` the attacker: "{X}, where X is the number of
    /// counters on that creature"), since the payment is made in none of their contexts. `at`: the attackers
    /// that attack a planeswalker or battle (`declared` has its controller or protector).
    pub(crate) fn attack_cost(
        &self,
        declared: &[(ObjectId, PlayerId)],
        at: &[(ObjectId, ObjectId)],
    ) -> Option<tcg_ir::Cost> {
        let mut total = tcg_ir::Cost::default();
        let mut any = false;
        for &(attacker, defender) in declared {
            let at_permanent = at.iter().any(|a| a.0 == attacker);
            for (m, ctx, env) in self.legal_mods_env(Subject::Object(attacker)) {
                let Mod::AttackTax { player, cost, player_only } = m else { continue };
                if self.eval(ctx, &env, &player) != crate::value::Value::Player(defender)
                    || (player_only && at_permanent)
                {
                    continue;
                }
                any = true;
                let cost = self.lock_cost(ctx, &env, cost);
                if let Some(c) = cost.mana {
                    total.mana.get_or_insert_with(Default::default).add(&c);
                }
                total.parts.extend(cost.parts);
            }
        }
        any.then_some(total)
    }

    /// 508.1g: the optional costs to attack the active player will pay, asked attacker by attacker
    /// ("you may exert this creature as it attacks", 701.43d); then 508.1h–j.
    pub(super) fn attack_options(
        &mut self,
        declared: Vec<(ObjectId, PlayerId)>,
        at: Vec<(ObjectId, ObjectId)>,
        exert: Vec<(ObjectId, bool)>,
    ) -> Next {
        let next = declared.iter().map(|d| d.0).find(|&a| {
            !exert.iter().any(|e| e.0 == a)
                && self.legal_mods(Subject::Object(a)).iter().any(|(m, _)| *m == Mod::MayExertAsAttacks)
        });
        if let Some(attacker) = next {
            let active = self.state.active();
            let kind = DecisionKind::YesNo { reason: Reason::Exert(attacker) };
            return Next::Ask(Frame::AttackOptions { declared, at, exert }, active, kind);
        }
        let exert = exert.into_iter().filter(|e| e.1).map(|e| e.0).collect();
        self.pay_to_attack(declared, at, exert)
    }

    /// 508.1h–j: pay the cost to attack, if any, then declare.
    pub(super) fn pay_to_attack(
        &mut self,
        declared: Vec<(ObjectId, PlayerId)>,
        at: Vec<(ObjectId, ObjectId)>,
        exert: Vec<ObjectId>,
    ) -> Next {
        let Some(cost) = self.attack_cost(&declared, &at) else { return self.finish_attackers(declared, at, exert) };
        let active = self.state.active();
        self.state.open_scope();
        let ctx = crate::interp::Ctx { this: declared[0].0, you: active, it: None };
        let mut pay = PayFrame::new(active, None, ctx, &cost, true, true);
        pay.wild = self.wild_mana(active, None);
        self.last_pay = None;
        Next::Call(Frame::AttackTax { declared, at, exert }, Frame::Pay(Box::new(pay)))
    }

    /// 701.43a: exerting a permanent: it doesn't untap during `player`'s next untap step (the same
    /// effect as "doesn't untap during your next untap step"; exerted again, both end at that step,
    /// 701.43b); "whenever you exert" sees the keyword action. 701.43c: only on the battlefield.
    pub(crate) fn exert_events(&self, object: ObjectId, player: PlayerId) -> Vec<Event> {
        if !self.state.battlefield().contains(&object) {
            return Vec::new();
        }
        let mut untaps = tcg_ir::EventPattern::new(tcg_ir::EventKind::Untap);
        untaps.object = Some(tcg_ir::Bind(0));
        untaps.object_pred = Some(tcg_ir::Pred::Is(Box::new(tcg_ir::Expr::This)));
        untaps.cause = Some(tcg_ir::PatCause::UntapStep);
        // "your next untap step": the exerting player's, whoever controls it then.
        untaps.players = Some(tcg_ir::Expr::You);
        vec![
            Event::CreateEffect {
                source: object,
                card: None,
                controller: player,
                duration: tcg_ir::Duration::ThroughNextUntapOf(tcg_ir::Expr::You),
                rules: vec![tcg_ir::Rule::Forbid(untaps)],
                sets: vec![Vec::new()],
                players: vec![Vec::new()],
                env: vec![crate::value::Value::None],
                x: 0,
                grant_args: Vec::new(),
                follows: None,
                id: None,
                copied: None,
            },
            Event::KeywordAction { player, action: "exert".into(), object: Some(object), with: None },
        ]
    }

    pub(super) fn finish_attackers(
        &mut self,
        declared: Vec<(ObjectId, PlayerId)>,
        at: Vec<(ObjectId, ObjectId)>,
        exert: Vec<ObjectId>,
    ) -> Next {
        if declared.is_empty() {
            return Next::Pop;
        }
        // 508.1g–j: the optional costs chosen are paid (exerting the attackers), then 508.1k.
        let active = self.state.active();
        let mut events: Vec<Event> = exert.iter().flat_map(|&a| self.exert_events(a, active)).collect();
        for &(attacker, defender) in &declared {
            let planeswalker = at.iter().find(|x| x.0 == attacker).map(|x| x.1);
            events.push(Event::AttackerDeclared { attacker, defender, planeswalker });
        }
        // 508.1f: attacking causes the creatures to become tapped (702.20b: not with vigilance).
        events.extend(
            declared
                .iter()
                .filter(|(a, _)| !self.chars(*a).is_some_and(|c| c.has("vigilance")))
                .map(|&(object, _)| Event::Tap { object }),
        );
        Next::Then(propose(Cause::Procedure, events))
    }

    /// 506.2, 802.2, 803.1: the players the active player may attack this combat, in turn order.
    /// With two players, the nonactive player (506.2); otherwise as the game's attack option says.
    pub(crate) fn defending_players(&self) -> Vec<PlayerId> {
        let active = self.state.active();
        let opponents = self.opponents(active);
        match self.setup().options.attack {
            AttackOption::Multiple => opponents,
            // 803.1a: the next player in turn order is seated to the left (807.4c).
            AttackOption::Left => opponents.first().copied().into_iter().collect(),
            AttackOption::Right => opponents.last().copied().into_iter().collect(),
        }
    }

    /// 508.1b, 508.4: what a creature may attack this combat: a defending player or a
    /// planeswalker one controls, players first, in turn order.
    pub(crate) fn attackable(&self) -> Vec<crate::protocol::TargetChoice> {
        use crate::protocol::TargetChoice;
        let defenders = self.defending_players();
        let mut out: Vec<TargetChoice> = defenders.iter().map(|&p| TargetChoice::Player(p)).collect();
        out.extend(
            self.state
                .battlefield()
                .iter()
                .copied()
                .filter(|&o| {
                    self.chars(o).is_some_and(|c| c.is(CardType::Planeswalker) && defenders.contains(&c.controller))
                })
                .map(TargetChoice::Object),
        );
        out
    }

    /// 506.2, 802.2a: the defending player an attacking creature attacks (the controller of the
    /// planeswalker it attacks), or, once removed from combat, the one it was attacking.
    pub(crate) fn defender_of(&self, attacker: ObjectId) -> Option<PlayerId> {
        let c = self.state.combat()?;
        c.attackers.iter().chain(&c.removed).find(|a| a.0 == attacker).map(|a| a.1)
    }

    /// 802.4b: the blocks of one defending player (blocking creatures they control).
    pub(crate) fn own_blocks(
        &self,
        defender: PlayerId,
        declared: &[(ObjectId, ObjectId)],
    ) -> Vec<(ObjectId, ObjectId)> {
        declared.iter().copied().filter(|&(b, _)| self.controller(b) == defender).collect()
    }

    /// 802.4: the defending players who are being attacked, in APNAP order (101.4): each
    /// declares all their blocks in turn.
    pub(crate) fn attacked_players(&self) -> Vec<PlayerId> {
        let Some(c) = self.state.combat() else { return Vec::new() };
        self.state
            .turn_order_from(self.state.active())
            .into_iter()
            .filter(|p| c.attackers.iter().any(|a| a.1 == *p))
            .collect()
    }

    /// 509.1a, 802.4a–b: (blocker, attacker) pairs still possible for one defending player: their
    /// untapped creatures, blocking creatures attacking them or a planeswalker they control.
    /// Blocks declared by other defending players are ignored (802.4b).
    pub(crate) fn block_options(
        &self,
        defender: PlayerId,
        declared: &[(ObjectId, ObjectId)],
    ) -> Vec<(ObjectId, ObjectId)> {
        let Some(combat) = self.state.combat() else { return Vec::new() };
        let mut out = Vec::new();
        for (id, c) in self.creatures() {
            let o = self.state.object(id).expect("battlefield object");
            if c.controller != defender || o.tapped {
                continue;
            }
            let own = self.legal_mods_env(Subject::Object(id));
            if own.iter().any(|(m, ..)| *m == Mod::CantBlock) {
                continue;
            }
            // 509.1a: one attacker each, plus any additional creatures it can block.
            let can_block = self.block_capacity(id);
            if declared.iter().filter(|d| d.0 == id).count() as u32 >= can_block {
                continue;
            }
            for &(attacker, to) in &combat.attackers {
                // 509.1b: restrictions on what can block the attacker (flying 702.9b, protection
                // 702.16, landwalk 702.14, unblockable) and on what the blocker can block.
                let defender_lands = |t: &str| {
                    self.state.battlefield().iter().any(|&l| {
                        self.chars(l).is_some_and(|c| c.controller == defender && c.subtypes.iter().any(|s| s == t))
                    })
                };
                let allowed = self.legal_mods_env(Subject::Object(attacker)).iter().all(|(m, ctx, env)| match m {
                    // `it` is the attacker (The Ring: "creatures with greater power").
                    Mod::BlockRestriction(p) => {
                        self.matches(crate::interp::Ctx { it: Some(attacker), ..*ctx }, env, id, p)
                    }
                    Mod::Protection(p) => !self.matches(*ctx, env, id, p),
                    Mod::Unblockable => false,
                    Mod::Landwalk(t) => !defender_lands(t),
                    _ => true,
                }) && own.iter().all(|(m, ctx, env)| match m {
                    Mod::CanBlockOnly(p) => self.matches(*ctx, env, attacker, p),
                    _ => true,
                });
                let again = declared.contains(&(id, attacker));
                if to == defender && self.state.object(attacker).is_some() && allowed && !again {
                    out.push((id, attacker));
                }
            }
        }
        out
    }

    /// 509.1a: how many attackers a creature can block: one, plus any additional creatures.
    pub(crate) fn block_capacity(&self, id: ObjectId) -> u32 {
        1 + self
            .legal_mods_env(Subject::Object(id))
            .iter()
            .map(|(m, ctx, env)| match m {
                Mod::BlockAdditional(n) => self.eval(*ctx, env, n).int().max(0) as u32,
                _ => 0,
            })
            .sum::<u32>()
    }

    pub(super) fn finish_blockers(&mut self, declared: Vec<(ObjectId, ObjectId)>) -> Next {
        // 509.1h: each attacking creature with no blockers declared is unblocked ("attacks and
        // isn't blocked" triggers now).
        let unblocked: Vec<Event> = self
            .state
            .combat()
            .map(|k| {
                k.attackers.iter().map(|a| a.0).filter(|a| !declared.iter().any(|d| d.1 == *a)).collect::<Vec<_>>()
            })
            .unwrap_or_default()
            .into_iter()
            .map(|attacker| Event::AttackerUnblocked { attacker })
            .collect();
        if declared.is_empty() {
            return if unblocked.is_empty() { Next::Pop } else { Next::Then(propose(Cause::Procedure, unblocked)) };
        }
        let mut events: Vec<Event> =
            declared.iter().map(|&(blocker, attacker)| Event::BlockerDeclared { blocker, attacker }).collect();
        events.extend(unblocked);
        // 509.3c: each blocked attacker "becomes blocked" once, in the same batch.
        let mut blocked: Vec<ObjectId> = declared.iter().map(|d| d.1).collect();
        blocked.sort();
        blocked.dedup();
        events.extend(blocked.into_iter().map(|attacker| Event::AttackerBlocked { attacker }));
        // 509.3a: each blocker "blocks" once, however many attackers it blocks.
        let mut blockers: Vec<ObjectId> = declared.iter().map(|d| d.0).collect();
        blockers.sort();
        blockers.dedup();
        events.extend(blockers.into_iter().map(|blocker| Event::Blocks { blocker }));
        Next::Then(propose(Cause::Procedure, events))
    }

    /// 510.1: assignment, then 510.2: all combat damage in one batch.
    pub(super) fn step_damage(&mut self, mut d: Damage) -> Next {
        // 802.2a: each attacker's damage goes to what it attacks, whichever player that is.
        let defender = |g: &Game, a: ObjectId| g.defender_of(a).unwrap_or(g.state.active());
        if let Some((attacker, blockers, left)) = d.dividing.take() {
            // 702.19b: with trample, lethal damage to every blocker first, the rest may go to the
            // player (lethal ignores deathtouch until K5).
            // (The source is a blocker dividing among attackers when it isn't attacking.)
            let attacking = self.state.combat().is_some_and(|c| c.attackers.iter().any(|a| a.0 == attacker));
            let trample = attacking && self.chars(attacker).is_some_and(|c| c.has("trample"));
            // 702.2c: with deathtouch, any nonzero amount is lethal.
            let deathtouch = self.chars(attacker).is_some_and(|c| c.has("deathtouch"));
            let lethal = |b: ObjectId| {
                let t = self.chars(b).and_then(|c| c.toughness).unwrap_or(0);
                let dmg = self.state.object(b).map_or(0, |o| o.damage as i32);
                let left = (t - dmg).max(0) as u32;
                if deathtouch { left.min(1) } else { left }
            };
            let need: u32 = blockers.iter().map(|&b| lethal(b)).sum();
            let tramples = trample && left >= need;
            if left > 0 && !blockers.is_empty() && (blockers.len() > 1 || tramples) {
                let (min, max) =
                    if tramples { (lethal(blockers[0]), left - (need - lethal(blockers[0]))) } else { (0, left) };
                let kind = DecisionKind::ChooseNumber { reason: Reason::CombatDamageTo(blockers[0]), min, max };
                let controller = self.controller(attacker);
                d.dividing = Some((attacker, blockers, left));
                return Next::Ask(Frame::Damage(d), controller, kind);
            }
            match (blockers.first(), left > 0) {
                (Some(&last), true) => d.assigned.push((attacker, DamageTarget::Object(last), left)),
                (None, true) if trample => {
                    if let Some(t) = self.attack_target(attacker, defender(self, attacker)) {
                        d.assigned.push((attacker, t, left));
                    }
                }
                _ => {}
            }
            return Next::Keep(Frame::Damage(d));
        }
        while let Some(attacker) = (!d.todo.is_empty()).then(|| d.todo.remove(0)) {
            let power = self.combat_damage_of(attacker);
            if d.deals.as_ref().is_some_and(|x| !x.contains(&attacker)) {
                continue;
            }
            if self.state.object(attacker).is_none() || power <= 0 {
                continue; // 510.1a: 0 or less assigns no damage; a removed attacker deals none.
            }
            let combat = self.state.combat().expect("combat during combat damage");
            if !combat.blocked.contains(&attacker) {
                if let Some(t) = self.attack_target(attacker, defender(self, attacker)) {
                    d.assigned.push((attacker, t, power as u32));
                }
                continue;
            }
            // "As though it weren't blocked": its controller chooses (then 510.1b, as unblocked).
            if self.legal_mods(Subject::Object(attacker)).iter().any(|(m, _)| *m == Mod::AssignAsThoughUnblocked) {
                match d.unblocked.iter().find(|u| u.0 == attacker).map(|u| u.1) {
                    None => {
                        d.todo.insert(0, attacker);
                        let controller = self.controller(attacker);
                        let kind = DecisionKind::YesNo { reason: Reason::AsThoughUnblocked(attacker) };
                        return Next::Ask(Frame::Damage(d), controller, kind);
                    }
                    Some(true) => {
                        if let Some(t) = self.attack_target(attacker, defender(self, attacker)) {
                            d.assigned.push((attacker, t, power as u32));
                        }
                        continue;
                    }
                    Some(false) => {}
                }
            }
            // 510.1c: blockers still blocking it.
            let blockers: Vec<ObjectId> = combat
                .blocks
                .iter()
                .filter(|(b, a)| *a == attacker && self.state.object(*b).is_some())
                .map(|(b, _)| *b)
                .collect();
            if !blockers.is_empty() {
                d.dividing = Some((attacker, blockers, power as u32));
                return Next::Keep(Frame::Damage(d));
            }
            // 702.19e: blocked, but no creatures block it: with trample, all to the player.
            if self.chars(attacker).is_some_and(|c| c.has("trample"))
                && let Some(t) = self.attack_target(attacker, defender(self, attacker))
            {
                d.assigned.push((attacker, t, power as u32));
            }
        }
        // Blockers deal their damage to the attacker they block; 510.1d: one blocking several
        // attackers divides its damage among them.
        let blocks = self.state.combat().map(|c| c.blocks.clone()).unwrap_or_default();
        let mut blockers: Vec<ObjectId> = blocks.iter().map(|b| b.0).collect();
        blockers.dedup();
        for blocker in blockers {
            let power = self.combat_damage_of(blocker);
            let deals = d.deals.as_ref().is_none_or(|x| x.contains(&blocker));
            if !deals || self.state.object(blocker).is_none() || power <= 0 || d.divided.contains(&blocker) {
                continue;
            }
            let attackers: Vec<ObjectId> = blocks
                .iter()
                .filter(|(b, a)| *b == blocker && self.state.object(*a).is_some())
                .map(|(_, a)| *a)
                .collect();
            d.divided.push(blocker);
            match attackers[..] {
                [] => {}
                [a] => d.assigned.push((blocker, DamageTarget::Object(a), power as u32)),
                _ => {
                    d.dividing = Some((blocker, attackers, power as u32));
                    return Next::Keep(Frame::Damage(d));
                }
            }
        }
        let events: Vec<Event> = d
            .assigned
            .iter()
            .map(|&(source, to, amount)| Event::Damage {
                source,
                to,
                amount,
                combat: true,
                deathtouch: self.chars(source).is_some_and(|c| c.has("deathtouch")),
                wither: self.chars(source).is_some_and(|c| c.has("wither")),
                infect: self.chars(source).is_some_and(|c| c.has("infect")),
                unpreventable: false,
            })
            .collect();
        if events.is_empty() { Next::Pop } else { Next::Then(propose(Cause::Procedure, events)) }
    }

    /// 510.1a: the combat damage a creature assigns: equal to its power, or to its toughness when an effect says
    /// so. (Its power stays what it is.)
    pub(super) fn combat_damage_of(&self, id: ObjectId) -> i32 {
        let Some(c) = self.chars(id) else { return 0 };
        let by_toughness = self.has_mod(id, &Mod::DamageByToughness);
        if by_toughness { c.toughness } else { c.power }.unwrap_or(0)
    }

    pub(crate) fn controller(&self, id: ObjectId) -> PlayerId {
        self.chars(id).map_or(self.state.active(), |c| c.controller)
    }

    /// 506.4c, 508.1b: what an unblocked attacker deals its damage to: the planeswalker it
    /// attacks (nothing if that has left), else the defending player.
    pub(crate) fn attack_target(&self, attacker: ObjectId, defender: PlayerId) -> Option<DamageTarget> {
        match self.state.combat().and_then(|c| c.at_planeswalker.iter().find(|x| x.0 == attacker).map(|x| x.1)) {
            Some(pw) => (self.state.battlefield().contains(&pw)
                && !self.state.combat().is_some_and(|c| c.lost_targets.contains(&pw)))
            .then_some(DamageTarget::Object(pw)),
            // 800.4e: combat damage isn't assigned to a player who left the game.
            None => self.state.player(defender).lost.is_none().then_some(DamageTarget::Player(defender)),
        }
    }
}
