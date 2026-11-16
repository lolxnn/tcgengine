use tcg_engine::{Audience, Event, LossReason, MoveCause, Status};
use tcg_harness::*;
fn main() {
    let db = mvp_db();
    let mixed: &[(&str, u32)] = &[
        ("Mountain", 7),
        ("Forest", 6),
        ("Island", 7),
        ("Ember Bolt", 4),
        ("Bramble Bear", 4),
        ("Ashen Pup", 3),
        ("Hard No", 3),
        ("Snuff the Spark", 2),
        ("Hill Ogre", 2),
        ("Brinewatch Sentry", 2),
    ];
    let other: &[(&str, u32)] = &[
        ("Plains", 8),
        ("Swamp", 7),
        ("Forest", 5),
        ("Cliffside Roc", 4),
        ("Grave Verdict", 3),
        ("Soul Siphon", 3),
        ("Dawn Mending", 3),
        ("Bramble Bear", 4),
        ("Mossback Wurm", 1),
        ("Tidal Insight", 2),
    ];
    let mut counts = std::collections::BTreeMap::<String, u64>::new();
    let mut add = |k: &str| *counts.entry(k.to_string()).or_default() += 1;
    let mut turns = 0;
    for seed in 0..200 {
        let g = play_random(db.clone(), setup(&db, mixed, other, seed), seed, 50_000, |_| {});
        turns += g.turn_number();
        if let Status::Over(o) = g.status() {
            for (_, r) in &o.losers {
                add(&format!("loss:{r:?}"));
            }
            if o.winners.is_empty() {
                add("draw");
            }
        } else {
            add("unfinished");
        }
        for (_, e) in g.events(Default::default(), Audience::Omniscient) {
            match e {
                Event::SpellCast { .. } => add("cast"),
                Event::DamageDealt { combat: true, .. } => add("combat dmg"),
                Event::DamageDealt { combat: false, .. } => add("spell dmg"),
                Event::BlockerDeclared { .. } => add("block"),
                Event::ZoneChanged { cause, .. } => add(&format!("move:{cause:?}")),
                Event::Mulliganed { .. } => add("mulligan"),
                _ => {}
            }
        }
    }
    let _ = (LossReason::Life, MoveCause::Cast);
    println!("avg turns {}", turns / 200);
    for (k, v) in counts {
        println!("{k:20} {v}");
    }
}
