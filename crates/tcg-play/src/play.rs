//! A game in the session: starting one, answering, and the history tree (undo, redo, jumping to
//! any earlier decision).

use super::*;

impl Session {
    pub(super) fn random_deck(&self, seed: u64) -> String {
        let s = tcg_harness::random_setup(&self.pool.db, seed, Limits::default());
        format!("{{\"deck\":{}}}", esc(&deck_text(&self.pool, &s.players[0].deck)))
    }

    /// A random legal Commander deck: a legendary creature, 99 cards within its color identity (37 of them
    /// basic lands), singleton.
    pub(super) fn random_commander_deck(&self, seed: u64) -> Result<String, String> {
        const BASICS: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
        let db = &self.pool.db;
        let mut rng = Pcg64::new(u128::from(seed), 0xc0d);
        let all = self.pool.playable();
        let basics: Vec<CardId> = BASICS.iter().filter_map(|n| self.pool.find(n)).collect();
        let is = |c: CardId, t| db.get(c).is_some_and(|d| d.has_type(t));
        let leaders: Vec<CardId> = all
            .iter()
            .copied()
            .filter(|&c| is(c, CardType::Creature) && db.can_be_commander(c) && db.color_identity(c) != 0)
            .collect();
        if leaders.is_empty() || basics.len() < 5 {
            return Err("the pool has no commander".into());
        }
        let leader = leaders[rng.below(leaders.len() as u64) as usize];
        let identity = db.color_identity(leader);
        let mut cards: Vec<CardId> = all
            .into_iter()
            .filter(|&c| c != leader && !is(c, CardType::Land) && db.color_identity(c) & !identity == 0)
            .collect();
        let mut deck: Vec<CardId> = Vec::new();
        while deck.len() < 62 && !cards.is_empty() {
            deck.push(cards.swap_remove(rng.below(cards.len() as u64) as usize));
        }
        let colors: Vec<CardId> = (0..5).filter(|k| identity & (1 << k) != 0).map(|k| basics[k]).collect();
        for i in 0..99 - deck.len() {
            deck.push(colors[i % colors.len()]);
        }
        let name = &db.get(leader).expect("card").name;
        let text = format!("Commander: {name}\n{}", deck_text(&self.pool, &deck));
        Ok(format!("{{\"deck\":{}}}", esc(&text)))
    }

    /// `new SEED` then the decks in seat order, a line `---` between two (two to eight seats: the
    /// engine is n-player; multiplayer options are setup data).
    pub(super) fn new_game(&mut self, rest: &str) -> Result<String, String> {
        let (seed, decks) = rest.split_once('\n').ok_or("new SEED\\nDECK0\\n---\\nDECK1[\\n---\\nDECK2…]")?;
        let seed: u64 = seed.trim().parse().map_err(|_| "seed must be a number")?;
        let lists: Vec<&str> = decks.split("\n---\n").collect();
        if !(2..=8).contains(&lists.len()) {
            return Err(format!("two to eight deck lists separated by --- (got {})", lists.len()));
        }
        self.start(seed, &lists)?;
        self.state("")
    }

    pub(super) fn start(&mut self, seed: u64, lists: &[&str]) -> Result<(), String> {
        let decks = lists.iter().map(|d| parse_deck(&self.pool, d)).collect::<Result<Vec<_>, _>>()?;
        // 903: a deck with a commander makes it a Commander game (40 life, deck construction checked).
        let commander = decks.iter().any(|d| !d.commanders.is_empty());
        if let Some(i) = decks.iter().position(|d| commander && d.commanders.is_empty()) {
            return Err(format!("Player {}'s deck has no commander: choose one, or a Commander deck", i + 1));
        }
        let setup = Setup {
            players: decks
                .iter()
                .map(|d| PlayerSetup {
                    commanders: d.commanders.clone(),
                    battlefield: d.battlefield.clone(),
                    ..PlayerSetup::deck(d.deck.clone())
                })
                .collect(),
            seed,
            limits: Limits::default(),
            options: Options { commander: commander.then(tcg_kernel::CommanderOptions::default), ..Options::default() },
        };
        let g = Game::new(self.pool.db.clone(), setup).map_err(|e| match e {
            SetupError::Commander(e) => format!("Not a legal Commander deck: {e}"),
            e => format!("{e:?}"),
        })?;
        self.game = Some(g);
        self.seed = seed;
        self.decks = lists.iter().map(|d| d.to_string()).collect();
        self.answers.clear();
        self.nodes = vec![Node {
            parent: 0,
            answer: 0,
            label: "Start".into(),
            human: true,
            turn: 0,
            decider: 0,
            last_child: None,
            children: Vec::new(),
        }];
        self.path = vec![0];
        self.snapshots.clear();
        self.snapshots.insert(0, g_snapshot(&self.game));
        self.names.clear();
        self.controllers.clear();
        self.agent = Pcg64::new(u128::from(seed), 7);
        self.remember_names();
        Ok(())
    }

    pub(super) fn respond(&mut self, i: u32) -> Result<(), String> {
        let g = self.game.as_ref().ok_or("no game")?;
        let Some(p) = g.pending().cloned() else { return Err("the game is over".into()) };
        let mut legal = Vec::new();
        g.legal(&mut legal);
        let r = legal.get(i as usize).cloned().ok_or("no such response")?;
        let label = self.label(g, &p.kind, &r);
        let turn = g.turn_number();
        self.apply(i)?;
        // The tree: an existing child with the same answer, or a new branch.
        let cur = *self.path.last().expect("root");
        let child = match self.nodes[cur].children.iter().copied().find(|&c| self.nodes[c].answer == i) {
            Some(c) => c,
            None => {
                self.nodes.push(Node {
                    parent: cur,
                    answer: i,
                    label,
                    human: self.human,
                    turn,
                    decider: p.decider.0,
                    last_child: None,
                    children: Vec::new(),
                });
                let c = self.nodes.len() - 1;
                self.nodes[cur].children.push(c);
                c
            }
        };
        self.nodes[child].human |= self.human;
        self.nodes[cur].last_child = Some(child);
        self.path.push(child);
        if self.answers.len().is_multiple_of(SNAPSHOT_EVERY) && !self.snapshots.contains_key(&child) {
            self.snapshots.insert(child, g_snapshot(&self.game));
        }
        Ok(())
    }

    /// Apply one answer to the game (no bookkeeping beyond the replay path and names).
    pub(super) fn apply(&mut self, i: u32) -> Result<(), String> {
        let g = self.game.as_ref().ok_or("no game")?;
        let Some(p) = g.pending().cloned() else { return Err("the game is over".into()) };
        let mut legal = Vec::new();
        g.legal(&mut legal);
        let r = legal.get(i as usize).cloned().ok_or("no such response")?;
        // An activation: the ability it puts on the stack is named after its source (113.7a), read
        // before the answer (a cycled card leaves). Its own name would be its definition's, and a
        // keyword's activated ability is defined on a card of its own ("keyword typecycling": db.rs).
        let source = match &r {
            Response::Activate { source, .. } => Some(self.name_now(g, *source)),
            _ => None,
        };
        let before: std::collections::BTreeSet<_> = g.view(Audience::Omniscient).stack.iter().map(|o| o.id).collect();
        let g = self.game.as_mut().ok_or("no game")?;
        g.respond(p.id, r).map_err(|e| format!("{e:?}"))?;
        self.answers.push(i);
        self.remember_names();
        if let (Some(name), Some(g)) = (source, &self.game) {
            for o in g.view(Audience::Omniscient).stack.iter().filter(|o| o.ability && !before.contains(&o.id)) {
                self.names.insert(o.id, format!("{name} (ability)"));
            }
        }
        Ok(())
    }

    /// Go to any node of the tree: restore the nearest snapshot on its path and replay from there.
    pub(super) fn jump(&mut self, node: usize) -> Result<(), String> {
        if node >= self.nodes.len() {
            return Err("no such node".into());
        }
        let mut path = vec![node];
        while let Some(&n) = path.last() {
            if n == 0 {
                break;
            }
            path.push(self.nodes[n].parent);
        }
        path.reverse();
        let k = (0..path.len()).rev().find(|&k| self.snapshots.contains_key(&path[k])).expect("the root has one");
        self.game = Some(self.snapshots[&path[k]].clone());
        self.answers = path[1..=k].iter().map(|&n| self.nodes[n].answer).collect();
        for &n in &path[k + 1..] {
            self.apply(self.nodes[n].answer)?;
        }
        for w in path.windows(2) {
            self.nodes[w[0]].last_child = Some(w[1]);
        }
        self.path = path;
        Ok(())
    }

    /// Back to just before the last answer the person made.
    pub(super) fn undo(&mut self) -> Result<(), String> {
        let Some(&h) = self.path[1..].iter().rev().find(|&&n| self.nodes[n].human) else {
            return Err("nothing to undo".into());
        };
        self.jump(self.nodes[h].parent)
    }

    /// Forward along the last visited branch: the next answer the person made and what auto-pass
    /// did after it.
    pub(super) fn redo(&mut self) -> Result<(), String> {
        let cur = *self.path.last().expect("root");
        let Some(mut n) = self.nodes[cur].last_child else { return Err("nothing to redo".into()) };
        while let Some(c) = self.nodes[n].last_child {
            if self.nodes[c].human {
                break;
            }
            n = c;
        }
        self.jump(n)
    }

    /// History mode: every answer on the current path (auto-pass included), root first.
    pub(super) fn path_json(&self) -> String {
        let nodes: Vec<String> = self.path[1..]
            .iter()
            .map(|&n| {
                let x = &self.nodes[n];
                format!("[{n},{},{},{},{}]", x.turn, x.decider, x.human, esc(&x.label))
            })
            .collect();
        format!("{{\"path\":[{}],\"current\":{}}}", nodes.join(","), self.path.last().copied().unwrap_or(0))
    }

    /// The person's answers as a tree: id, parent (nearest answer by the person), turn, decider,
    /// label; with the current node and the nodes on the current path.
    pub(super) fn tree_json(&self) -> String {
        let human_parent = |mut n: usize| loop {
            n = self.nodes[n].parent;
            if n == 0 || self.nodes[n].human {
                return n;
            }
        };
        let on_path: std::collections::BTreeSet<usize> = self.path.iter().copied().collect();
        let nodes: Vec<String> = (1..self.nodes.len())
            .filter(|&n| self.nodes[n].human)
            .map(|n| {
                let x = &self.nodes[n];
                format!("[{n},{},{},{},{},{}]", human_parent(n), x.turn, x.decider, on_path.contains(&n), esc(&x.label))
            })
            .collect();
        let cur = self.path.iter().rev().copied().find(|&n| n == 0 || self.nodes[n].human).unwrap_or(0);
        format!("{{\"nodes\":[{}],\"current\":{cur},\"depth\":{}}}", nodes.join(","), self.answers.len())
    }

    pub(super) fn remember_names(&mut self) {
        let Some(g) = &self.game else { return };
        let v = g.view(Audience::Omniscient);
        let all = v
            .battlefield
            .iter()
            .chain(&v.stack)
            .chain(&v.exile)
            .chain(&v.command)
            .chain(v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)));
        for o in all {
            if let Some(n) = self.obj_name(g, o) {
                self.names.insert(o.id, n);
            }
            self.controllers.insert(o.id, o.controller);
        }
    }
}
